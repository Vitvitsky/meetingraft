//! Сам проход пересбора Final (Phase 10, T6).
//!
//! Оркестрация живёт здесь, потому что собирает три крейта: хранилище,
//! распознавание и post-call сборку. Работа выполняется в потоке и
//! **не держит мьютекс ядра**: проход идёт минутами, и блокировать на это
//! время весь UI недопустимо. Своё соединение с SQLite поток открывает
//! сам — WAL и busy_timeout это выдерживают.

use std::path::PathBuf;

use domain::{
    AudioChannel, FinalSegment, FinalTranscript, LanguagePolicy, PostCallRecognizer, Speaker,
    TranscriptSegment,
};
use glossary::{GlossaryEngine, active_terms};
use postcall::{
    DEFAULT_BATCH_SIZE, JobHandle, LlmClient, NullLlmClient, OllamaNativeClient,
    OpenAiCompatLlmClient, PolishReport, merge_channels, polish_segments, reattach_edits,
    render_segments,
};
use storage::AudioManifestStore;
#[cfg(not(feature = "whisper"))]
use stt::MockBatchTranscriber;
use stt::{BatchTranscribeError, BatchTranscriber};

/// Всё, что проходу нужно знать. Снимается с ядра **до** старта потока.
#[derive(Debug, Clone)]
pub struct RebuildParams {
    pub editor_version: Option<u32>,
    pub data_root: PathBuf,
    pub meeting_id: String,
    pub policy: LanguagePolicy,
    pub post_call_model: String,
    /// Чем распознавать: настройка человека, `Auto` — правило по языку
    /// сессии (`stt::decide_batch_engine`).
    pub recognizer: PostCallRecognizer,
    pub llm_engine: String,
    pub llm_base_url: String,
    pub llm_model_id: String,
    /// Имена спикеров по умолчанию; приходят из презентационного слоя,
    /// как и название встречи, — формулировка локале-зависима.
    pub mic_speaker_name: String,
    pub system_speaker_name: String,
}

// list_chunks возвращает манифест по каналу и порядковому номеру.
fn tracks_continuous(chunks: &[storage::ManifestChunk]) -> bool {
    chunks.iter().all(|c| c.sample_rate == 16_000)
        && chunks.windows(2).all(|w| {
            w[0].channel != w[1].channel
                || w[1]
                    .timestamp_ms
                    .checked_sub(w[0].timestamp_ms)
                    .and_then(|ms| ms.checked_mul(16))
                    == Some(u64::from(w[0].frame_count))
        })
}

/// Начало дорожки в общем времени записи; нет чанков — ноль.
fn track_start(
    store: &AudioManifestStore,
    meeting_id: &str,
    channel: AudioChannel,
) -> Result<u64, String> {
    store
        .channel_start_ms(meeting_id, channel)
        .map(|start| start.unwrap_or(0))
        .map_err(|error| error.to_string())
}

/// Перевести времена сегментов из времени дорожки во время записи.
fn shift(segments: Vec<TranscriptSegment>, by_ms: u64) -> Vec<TranscriptSegment> {
    if by_ms == 0 {
        return segments;
    }
    segments
        .into_iter()
        .map(|segment| TranscriptSegment {
            start_ms: segment.start_ms + by_ms,
            end_ms: segment.end_ms + by_ms,
            ..segment
        })
        .collect()
}

/// Доли прогресса: распознавание — основная стоимость прохода.
const TRANSCRIBE_SHARE: f32 = 0.8;
const PROGRESS_STEPS: u32 = 100;

pub type Engine = (Box<dyn BatchTranscriber>, String);

pub fn run_rebuild(
    params: RebuildParams,
    handle: &JobHandle,
    external: Option<Engine>,
) -> Result<(), String> {
    let mut store = AudioManifestStore::open(&params.data_root).map_err(|e| e.to_string())?;

    let source = params
        .editor_version
        .map(|version| store.list_final_segments(&params.meeting_id, version))
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut mic = store
        .read_session_pcm(&params.meeting_id, AudioChannel::Mic)
        .map_err(|e| e.to_string())?;
    let system = store
        .read_session_pcm(&params.meeting_id, AudioChannel::System)
        .map_err(|e| e.to_string())?;
    if mic.is_empty() && system.is_empty() {
        return Err("нет сохранённого аудио встречи".to_string());
    }

    let terms = store.list_glossary_terms().map_err(|e| e.to_string())?;
    let glossary = GlossaryEngine::from_terms(active_terms(&terms, Some(&params.meeting_id)));
    let prompt = glossary.build_whisper_prompt(800);

    let (mut transcriber, engine_note) = match external {
        Some(engine) => engine,
        None => open_transcriber(&params, &prompt)?,
    };

    // Дорожки распознаются раздельно — только так канал сегмента известен
    // точно, без эвристики доминирования из live (ADR-009).
    //
    // Времена, которые отдаёт движок, отсчитаны от **первого сэмпла своей
    // дорожки**, а метки чанков — от начала записи (Epic 25). Между этими
    // нулями секунда с лишним у системного канала, и без поправки
    // получается ровно то, на что жалуется человек: нажимаешь «играть» —
    // звучит предыдущая реплика. До Epic 25 обе шкалы шли от нуля канала
    // и совпадали; сведение меток эту согласованность сломало, и здесь
    // она восстанавливается.
    //
    // Заодно чинится хронология: `merge_channels` раскладывает реплики
    // двух дорожек по времени, и до поправки одна из них была смещена на
    // секунду относительно другой.
    let mic_start = track_start(&store, &params.meeting_id, AudioChannel::Mic)?;
    let system_start = track_start(&store, &params.meeting_id, AudioChannel::System)?;
    // read_session_pcm склеивает чанки. При разрывах это уже не общая шкала.
    let mut filtered = false;
    if !mic.is_empty()
        && !system.is_empty()
        && store
            .channel_clock_unified(&params.meeting_id)
            .map_err(|e| e.to_string())?
            == Some(true)
    {
        let chunks = store
            .list_chunks(&params.meeting_id)
            .map_err(|e| e.to_string())?;
        filtered = tracks_continuous(&chunks);
        if filtered
            && !session::suppress_echo(&mut mic, mic_start, &system, system_start, || {
                handle.is_cancelled()
            })
        {
            return Err("cancelled".into());
        }
    }
    if source.is_some() && !filtered {
        return Err("Нужны две непрерывные дорожки с общими часами".into());
    }
    let mic_segments = shift(
        transcribe_track(&mut *transcriber, &mic, handle, 0.0)?,
        mic_start,
    );
    transcriber.set_system_track(true);
    let system_segments = shift(
        transcribe_track(&mut *transcriber, &system, handle, TRANSCRIBE_SHARE / 2.0)?,
        system_start,
    );

    if handle.is_cancelled() {
        return Err("cancelled".to_string());
    }
    report(handle, TRANSCRIBE_SHARE);

    let mut merged = merge_channels(mic_segments, system_segments);
    apply_glossary(&mut merged, &glossary);
    if merged.is_empty() {
        return Err("распознавание не дало ни одного сегмента".to_string());
    }

    if let (Some(version), Some(old)) = (params.editor_version, source) {
        if old.is_empty() || handle.is_cancelled() {
            return Err("cancelled".into());
        }
        let mut fresh = merged;
        let people = store
            .list_speakers(&params.meeting_id)
            .map_err(|e| e.to_string())?;
        for row in &mut fresh {
            let id = Speaker::default_id(&params.meeting_id, row.channel);
            if people.iter().any(|p| p.id == id) {
                row.speaker_id = id;
                row.speaker_source = domain::SpeakerSource::Channel;
            }
        }
        let rows = postcall::revisions::preserve_manual(&old, fresh);
        let doc = FinalTranscript {
            meeting_id: params.meeting_id.clone(),
            version: version.checked_add(1).ok_or("version")?,
            body_markdown: render_segments(&rows, &people),
            created_at_ms: crate::now_ms(),
        };
        if handle.is_cancelled() {
            return Err("cancelled".into());
        }
        store
            .append_editor_version(version, &old, &doc, &rows)
            .map_err(|e| e.to_string())?;
        handle.set_note(engine_note);
        report(handle, 1.0);
        return Ok(());
    }

    let (segments, polish) = polish_segments(
        merged,
        params.policy.primary,
        DEFAULT_BATCH_SIZE,
        &*llm_client(&params),
    );
    report(handle, 0.95);

    let version = store
        .next_final_version(&params.meeting_id)
        .map_err(|e| e.to_string())?;
    store
        .replace_final_segments(&params.meeting_id, version, &segments)
        .map_err(|e| e.to_string())?;

    // Журнал правок переезжает на новую нарезку здесь и только здесь:
    // сегменты пересбор создаёт заново, а ручная работа живёт отдельно и
    // сама на них не переберётся. Без этого шага правки остались бы с
    // `applied_version` старой версии — в новой их не видно, и в списке
    // неприменившихся тоже, потому что `NULL` никто не выставляет.
    // «Ничего не пропадает молча» — главное требование механики.
    reattach_meeting_edits(&mut store, &params.meeting_id, version, &segments)?;

    // Спикеры назначаются до рендера: markdown производен от сегментов,
    // и собранный раньше он остался бы без имён (Phase 11, T6).
    let speakers = assign_default_speakers(&mut store, &params, version, &segments)?;
    let attributed = store
        .list_final_segments(&params.meeting_id, version)
        .map_err(|e| e.to_string())?;
    store
        .upsert_final_transcript(&FinalTranscript {
            meeting_id: params.meeting_id.clone(),
            version,
            body_markdown: render_segments(&attributed, &speakers),
            created_at_ms: crate::now_ms(),
        })
        .map_err(|e| e.to_string())?;

    handle.set_note(provenance(&engine_note, &polish));
    report(handle, 1.0);
    Ok(())
}

/// Пересадить ручные правки встречи на сегменты новой версии.
///
/// Берётся весь журнал, а не только правки предыдущей версии: правка,
/// не нашедшая места в прошлый раз, получает новый шанс — модель могла
/// распознать это место так же, как в тот раз, когда её вводили.
fn reattach_meeting_edits(
    store: &mut AudioManifestStore,
    meeting_id: &str,
    version: u32,
    segments: &[FinalSegment],
) -> Result<(), String> {
    let edits = store
        .list_segment_edits(meeting_id)
        .map_err(|e| e.to_string())?;
    for edit in reattach_edits(&edits, segments, version) {
        store
            .upsert_segment_edit(&edit)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Завести спикеров по умолчанию и раздать их по каналам.
///
/// Для звонка один на один это и есть вся атрибуция: канал `mic` —
/// владелец машины, `system` — собеседник. Дальше человеку остаётся
/// только заменить имя.
/// Возвращает участников встречи после назначения — их имена нужны
/// рендеру, а `ensure_speaker` мог оставить прежнее имя, данное человеком.
fn assign_default_speakers(
    store: &mut AudioManifestStore,
    params: &RebuildParams,
    version: u32,
    segments: &[FinalSegment],
) -> Result<Vec<Speaker>, String> {
    for (channel, name) in [
        (AudioChannel::Mic, &params.mic_speaker_name),
        (AudioChannel::System, &params.system_speaker_name),
    ] {
        // Канала не было — спикера не заводим: пустой «Собеседник» в
        // списке участников это мусор, а не информация.
        if !segments.iter().any(|segment| segment.channel == channel) {
            continue;
        }
        let speaker = Speaker::default_for(&params.meeting_id, channel, name);
        store.ensure_speaker(&speaker).map_err(|e| e.to_string())?;
        store
            .set_channel_speaker(&params.meeting_id, version, channel, &speaker.id)
            .map_err(|e| e.to_string())?;
    }
    store
        .list_speakers(&params.meeting_id)
        .map_err(|e| e.to_string())
}

/// Что фактически отработало. Полировка попадает сюда только если прошла
/// целиком: наполовину причёсанный текст не «отполирован».
fn provenance(engine_note: &str, polish: &PolishReport) -> String {
    if polish.is_complete() {
        format!("{engine_note} + LLM polish")
    } else if let Some(reason) = polish.error.as_deref() {
        format!("{engine_note} (без полировки: {reason})")
    } else {
        engine_note.to_string()
    }
}

/// Открыть тот движок, который выбрало правило.
///
/// Выбор считается **до** открытия модели и целиком в `stt`: здесь
/// только исполнение. Причина выбора едет в note и оттуда в provenance
/// — человек видит, чем распознана встреча, не заходя в настройки.
fn open_transcriber(
    params: &RebuildParams,
    prompt: &str,
) -> Result<(Box<dyn BatchTranscriber>, String), String> {
    let decision = stt::decide_batch_engine(
        params.recognizer,
        params.policy.primary,
        stt::gigaam_ready(&params.data_root),
    )?;
    match decision.engine {
        stt::BatchEngine::Gigaam => open_gigaam(params, &decision.reason),
        stt::BatchEngine::Whisper => open_whisper(params, prompt, &decision.reason),
    }
}

/// Выбираем только из установленных файлов, без сетевой загрузки.
#[cfg(feature = "whisper")]
fn open_whisper(
    params: &RebuildParams,
    prompt: &str,
    reason: &str,
) -> Result<(Box<dyn BatchTranscriber>, String), String> {
    use stt::WhisperBatchTranscriber;

    let mut transcriber = WhisperBatchTranscriber::open(
        &params.data_root,
        &params.post_call_model,
        params.policy.clone(),
    )
    .map_err(|error| match error {
        BatchTranscribeError::ModelMissing { model_id } if model_id == "auto" => {
            "Установите модель Whisper в настройках".to_string()
        }
        BatchTranscribeError::ModelMissing { model_id } => format!("модель {model_id} не скачана"),
        other => other.to_string(),
    })?;
    transcriber.set_initial_prompt(prompt);
    let note = format!("re-ASR {} ({reason})", transcriber.model_file());
    Ok((Box::new(transcriber), note))
}

/// Без Whisper проход всё равно проходим целиком — иначе весь путь
/// post-call был бы непроверяемым вне Mac. В note честно сказано, что
/// распознавания не было.
#[cfg(not(feature = "whisper"))]
fn open_whisper(
    params: &RebuildParams,
    _prompt: &str,
    reason: &str,
) -> Result<(Box<dyn BatchTranscriber>, String), String> {
    Ok((
        Box::new(MockBatchTranscriber::new()),
        format!("mock re-ASR (вместо {}, {reason})", params.post_call_model),
    ))
}

/// Русский движок. Подсказку глоссарием он не принимает: у transducer
/// нет `initial_prompt`, вместо него hotwords — другой механизм, и
/// заводить его вслепую, без замера, здесь нечего.
#[cfg(feature = "gigaam")]
fn open_gigaam(
    params: &RebuildParams,
    reason: &str,
) -> Result<(Box<dyn BatchTranscriber>, String), String> {
    let transcriber =
        stt::GigaamBatchTranscriber::open(&params.data_root).map_err(|error| match error {
            BatchTranscribeError::ModelMissing { model_id } => {
                format!("модель {model_id} не скачана")
            }
            other => other.to_string(),
        })?;
    Ok((
        Box::new(transcriber),
        format!("re-ASR {} ({reason})", stt::GIGAAM_MODEL_ID),
    ))
}

/// Сюда попасть нельзя: без фичи `gigaam_ready` отдаёт `false`, а явный
/// выбор GigaAM правило отвергает раньше. Ветка существует, чтобы это
/// свойство держал компилятор, а не память.
#[cfg(not(feature = "gigaam"))]
fn open_gigaam(
    _params: &RebuildParams,
    _reason: &str,
) -> Result<(Box<dyn BatchTranscriber>, String), String> {
    Err("сборка без --features gigaam: русского движка в ней нет".to_string())
}

fn transcribe_track(
    transcriber: &mut dyn BatchTranscriber,
    pcm: &[i16],
    handle: &JobHandle,
    progress_from: f32,
) -> Result<Vec<TranscriptSegment>, String> {
    if pcm.is_empty() {
        return Ok(Vec::new());
    }
    let span = TRANSCRIBE_SHARE / 2.0;
    let mut on_progress = |value: f32| {
        if handle.is_cancelled() {
            return false;
        }
        // Пока идёт запись, живое распознавание важнее фонового прохода.
        while handle.should_yield() && !handle.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        report(handle, progress_from + value * span);
        true
    };
    match transcriber.transcribe_all(pcm, 16_000, &mut on_progress) {
        Ok(segments) => Ok(segments),
        Err(BatchTranscribeError::Cancelled) => Err("cancelled".to_string()),
        Err(error) => Err(error.to_string()),
    }
}

fn report(handle: &JobHandle, fraction: f32) {
    let done = (fraction.clamp(0.0, 1.0) * PROGRESS_STEPS as f32) as u32;
    handle.report(done, PROGRESS_STEPS);
}

fn llm_client(params: &RebuildParams) -> Box<dyn LlmClient> {
    match params.llm_engine.as_str() {
        "ollama" => Box::new(OllamaNativeClient::new(
            params.llm_base_url.clone(),
            params.llm_model_id.clone(),
        )),
        "openai_compat" => Box::new(OpenAiCompatLlmClient::new(
            params.llm_base_url.clone(),
            params.llm_model_id.clone(),
        )),
        // Шаблоны и backend-джобы полировать сегменты не умеют; молча
        // подменять их чем-то другим нельзя, поэтому просто не полируем.
        _ => Box::new(NullLlmClient),
    }
}

// Один проход по свежему распознаванию до восстановления ручных правок.
fn apply_glossary(rows: &mut [FinalSegment], glossary: &GlossaryEngine) {
    for row in rows {
        if !row.text_edited {
            row.text = glossary.normalize_caption(&row.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shift;

    #[test]
    fn glossary_applies_to_fresh_words_before_restoring_edits() {
        use domain::{GlossaryKind, GlossaryScope, GlossaryTerm, SpeechLanguage};
        let term = |surface: &str, kind| GlossaryTerm {
            id: surface.into(),
            surface: surface.into(),
            canonical: "Airflow".into(),
            scope: GlossaryScope::Global,
            language: SpeechLanguage::Ru,
            kind,
        };
        let engine = super::GlossaryEngine::from_terms(vec![
            term("эйрфлоу", GlossaryKind::Replacement),
            term("flow", GlossaryKind::Hint),
        ]);
        let mut rows = super::merge_channels(
            vec![TranscriptSegment::new(0, 100, "эйрфлоу")],
            vec![TranscriptSegment::new(
                200,
                300,
                "Эйрфлоу, flow и кубефлоу.",
            )],
        );
        rows[0].text_edited = true;
        super::apply_glossary(&mut rows, &engine);
        assert_eq!(rows[0].text, "эйрфлоу");
        assert_eq!(rows[1].text, "Airflow, flow и кубефлоу.");
    }
    use domain::TranscriptSegment;

    /// Времена движка отсчитаны от первого сэмпла дорожки, метки чанков —
    /// от начала записи. Поправка переводит первое во второе.
    ///
    /// Без неё `segment_audio` ищет по манифесту чужой момент встречи, и
    /// человек слышит предыдущую реплику — так этот дефект и нашёлся.
    #[test]
    fn segment_times_move_into_recording_time() {
        let shifted = shift(
            vec![
                TranscriptSegment::new(0, 500, "первая"),
                TranscriptSegment::new(2_000, 2_400, "вторая"),
            ],
            1_044,
        );

        assert_eq!(
            shifted
                .iter()
                .map(|segment| (segment.start_ms, segment.end_ms))
                .collect::<Vec<_>>(),
            vec![(1_044, 1_544), (3_044, 3_444)]
        );
    }

    /// У дорожки, начавшейся вместе с записью, поправки нет — и у всех
    /// записей до Epic 25 тоже: их метки идут от нуля канала, начало
    /// читается нулём, и времена остаются прежними.
    #[test]
    fn a_track_that_starts_with_the_recording_is_left_alone() {
        let original = vec![TranscriptSegment::new(10, 20, "реплика")];

        assert_eq!(shift(original.clone(), 0), original);
    }

    #[test]
    fn echo_requires_continuous_pcm_on_each_track() {
        use domain::AudioChannel::{Mic, System};
        let chunk = |channel, timestamp_ms| storage::ManifestChunk {
            session_id: String::new(),
            channel,
            seq: 0,
            path: Default::default(),
            sample_rate: 16_000,
            frame_count: 1600,
            timestamp_ms,
        };
        let mut chunks = [
            chunk(Mic, 60),
            chunk(Mic, 160),
            chunk(System, 1807),
            chunk(System, 1907),
        ];
        assert!(super::tracks_continuous(&chunks));
        chunks[3].timestamp_ms += 1;
        assert!(!super::tracks_continuous(&chunks));
        chunks[3].timestamp_ms -= 1;
        chunks[0].sample_rate = 48_000;
        assert!(!super::tracks_continuous(&chunks));
    }
}
