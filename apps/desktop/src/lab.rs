pub(crate) mod batch;
mod external;
pub(crate) mod hybrid;
pub(crate) mod reference;
mod windows;
use domain::{AudioChannel, LanguagePolicy, SpeechLanguage};
use meetingraft_bench::segmentation::{from_speech_padded, samples, Piece};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use storage::LibrarySnapshot;
use stt::{BatchTranscriber, NoiseGate, WhisperBatchTranscriber};
use tauri::Manager;
use uuid::Uuid;

const AUDIO: &str = "Не удалось прочитать аудиозапись встречи.";
const FILE: &str = "Не удалось прочитать результат сравнения.";
const SAVE: &str = "Не удалось сохранить результат сравнения.";
const CANCEL: &str = "Сравнение отменено";
const BUSY: &str = "Уже идёт сравнение моделей.";
const RATE: u32 = 16000;

#[derive(Clone, Default, Serialize)]
pub(crate) struct Progress {
    meeting: String,
    running: bool,
    cancel: bool,
    model: String,
    done: usize,
    total: usize,
    run: String,
    error: String,
}
#[derive(Clone, Default)]
pub(crate) struct Lab(Arc<Mutex<Progress>>);

pub(crate) fn active(app: &tauri::AppHandle) -> bool {
    app.state::<Arc<reference::dataset::training::Job>>()
        .running()
        || app.state::<Lab>().0.lock().unwrap().running
        || app
            .state::<Arc<reference::dataset::Export>>()
            .running
            .load(std::sync::atomic::Ordering::SeqCst)
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    All,
}

// Числа и null остаются совместимы со старыми прогонами.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Choice {
    Model(usize),
    Shared(Verdict),
}
impl Choice {
    fn valid(self, texts: &[String]) -> bool {
        match self {
            Self::Model(i) => i < texts.len(),
            Self::Shared(_) => texts
                .iter()
                .all(|t| !meetingraft_bench::wer::normalize(t).is_empty()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Row {
    channel: String,
    start: u64,
    end: u64,
    texts: Vec<String>,
    choice: Option<Choice>,
}

#[derive(Serialize, Deserialize, Default)]
struct Timing {
    load_ms: u64,
    #[serde(default)]
    window_audio_ms: u64,
    #[serde(default)]
    outside: usize,
    clip_us: Vec<u64>,
    first_ms: Vec<Option<u64>>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Run {
    #[serde(default)]
    block_reader: bool,
    id: String,
    meeting: String,
    created: u64,
    language: String,
    models: Vec<String>,
    elapsed: Vec<u64>,
    #[serde(default)]
    timings: Vec<Timing>,
    preview: bool,
    rows: Vec<Row>,
}

#[derive(Serialize)]
struct Summary {
    id: String,
    created: u64,
    models: Vec<String>,
    count: usize,
    chosen: usize,
    preview: bool,
}
#[derive(Serialize)]
pub(crate) struct Catalog {
    references: Vec<reference::Reference>,
    invalid: usize,
    models: Vec<String>,
    history: Vec<Summary>,
}

fn models(root: &Path) -> Vec<String> {
    let files = model_settings::inventory(root);
    let mut ids = files.whisper;
    if cfg!(feature = "gigaam") && files.gigaam {
        ids.push("gigaam".into())
    }
    if let Ok(extra) = reference::dataset::training::trained(root) {
        ids.extend(extra);
    }
    ids.extend(external::available(root));
    if [hybrid::BASE, hybrid::SECOND]
        .iter()
        .all(|m| ids.iter().any(|id| id == m))
    {
        ids.push(hybrid::ID.into());
    }
    ids
}

// Результаты живут рядом с аудио и удаляются штатным удалением записи.
// Идентификаторы не могут задавать произвольный путь из WebView.
fn directory(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || id.len() > 160
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(AUDIO.into());
    }
    let dir = root.join("sessions").join(id);
    let lab = dir.join("lab-v1");
    if !dir.is_dir() || dir.is_symlink() || lab.is_symlink() {
        return Err(AUDIO.into());
    }
    Ok(lab)
}
fn path(root: &Path, id: &str, run: &str) -> Result<PathBuf, String> {
    let key = Uuid::parse_str(run).map_err(|_| FILE)?;
    Ok(directory(root, id)?.join(format!("{key}.json")))
}
fn read(root: &Path, id: &str, run: &str) -> Result<Run, String> {
    let file = path(root, id, run)?;
    if file.is_symlink() {
        return Err(FILE.into());
    }
    let data: Run = serde_json::from_slice(&fs::read(file).map_err(|_| FILE)?).map_err(|_| FILE)?;
    if data.id != run
        || data.meeting != id
        || data.rows.is_empty()
        || data.models.len() < 2
        || data.elapsed.len() != data.models.len()
        || (!data.timings.is_empty()
            && (data.timings.len() != data.models.len()
                || data.timings.iter().zip(&data.models).any(|(t, m)| {
                    if windows::width(m).is_some() {
                        t.window_audio_ms == 0 || t.clip_us.is_empty() || !t.first_ms.is_empty()
                    } else {
                        t.window_audio_ms != 0
                            || t.clip_us.len() != data.rows.len()
                            || t.first_ms.len() != data.rows.len()
                    }
                })))
        || data.rows.iter().any(|r| {
            r.texts.len() != data.models.len()
                || r.choice.is_some_and(|c| !c.valid(&r.texts))
                || !matches!(r.channel.as_str(), "mic" | "system")
                || !(1..=30000).contains(&r.end.saturating_sub(r.start))
        })
    {
        return Err(FILE.into());
    }
    Ok(data)
}
fn write(root: &Path, run: &Run) -> Result<(), String> {
    let dir = directory(root, &run.meeting)?;
    if !dir.exists() {
        fs::create_dir(&dir).map_err(|_| SAVE)?
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| SAVE)?;
    serde_json::to_writer(&mut tmp, run).map_err(|_| SAVE)?;
    tmp.as_file().sync_all().map_err(|_| SAVE)?;
    tmp.persist(path(root, &run.meeting, &run.id)?)
        .map_err(|_| SAVE)?;
    Ok(())
}
fn catalog(root: &Path, id: &str) -> Result<Catalog, String> {
    let dir = directory(root, id)?;
    let mut history = vec![];
    let mut invalid = 0;
    if dir.exists() {
        for item in fs::read_dir(dir).map_err(|_| FILE)? {
            let file = item.map_err(|_| FILE)?.path();
            if file.extension().and_then(|v| v.to_str()) != Some("json") {
                continue;
            }
            let Ok(r) = read(
                root,
                id,
                file.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default(),
            ) else {
                invalid += 1;
                continue;
            };
            history.push(Summary {
                id: r.id,
                created: r.created,
                models: r.models,
                count: r.rows.len(),
                chosen: r.rows.iter().filter(|row| row.choice.is_some()).count(),
                preview: r.preview,
            });
        }
    }
    history.sort_by_key(|r| std::cmp::Reverse(r.created));
    Ok(Catalog {
        references: reference::load(root, id)?,
        invalid,
        models: models(root),
        history,
    })
}

// Общее разбиение до запуска движков. Фон оценивается отдельно для каждой
// дорожки. Небольшие паузы и поля объединяет тот же код, что и в стенде.
fn pieces(pcm: &[i16]) -> Vec<Piece> {
    let mut gate = NoiseGate::new();
    let mut levels: Vec<_> = pcm.chunks(800).map(stt::frame_rms).collect();
    let mut initial = levels.iter().copied().take(100).collect::<Vec<_>>();
    initial.sort_by(f32::total_cmp);
    if !initial.is_empty() {
        gate.accepts(initial[initial.len() / 10]);
    }
    let total = pcm.len() as u64 / 16;
    let speech: Vec<_> = levels
        .drain(..)
        .enumerate()
        .filter_map(|(i, level)| {
            let start = i as u64 * 50;
            (gate.accepts(level) && start < total).then_some((start, (start + 50).min(total)))
        })
        .collect();
    from_speech_padded(&speech, 350, total)
}

struct Clip {
    channel: AudioChannel,
    start: u64,
    end: u64,
    pcm: Vec<i16>,
}
fn clips(db: &LibrarySnapshot, id: &str, lab: &Lab, preview: bool) -> Result<Vec<Clip>, String> {
    let mut out: Vec<Clip> = vec![];
    for (channel, offset, end) in db.track_ranges(id).map_err(|_| AUDIO)? {
        if preview && out.len() == 5 && offset >= out[4].start {
            continue;
        }
        // Шестая реплика гарантирует, что пятую не обрежет граница чтения.
        let mut until = if preview {
            end.min(offset.saturating_add(60000))
        } else {
            end
        };
        // Плеер отдаёт до 30 секунд за запрос. Сначала соединяем блоки,
        // чтобы не вносить искусственную границу реплики каждые 30 секунд.
        let mut cursor = offset;
        let mut pcm = Vec::new();
        loop {
            while cursor < until {
                lab.check()?;
                let next = until.min(cursor.saturating_add(30000));
                let clip = db
                    .audio_range(id, channel, cursor, next)
                    .map_err(|_| AUDIO)?;
                if clip.sample_rate != RATE || clip.pcm.is_empty() {
                    return Err(AUDIO.into());
                }
                pcm.extend(clip.pcm);
                cursor = next;
            }
            let parts = pieces(&pcm);
            if until < end && parts.len() < 6 {
                until = end.min(until.saturating_add(until - offset));
                continue;
            }
            for p in parts.into_iter().take(if preview { 5 } else { usize::MAX }) {
                out.push(Clip {
                    channel,
                    start: offset + p.start_ms,
                    end: offset + p.end_ms,
                    pcm: samples(&pcm, RATE, &p).to_vec(),
                });
            }
            break;
        }
        if preview {
            out.sort_by_key(|c| c.start);
            out.truncate(5);
        }
    }
    out.sort_by_key(|c| c.start);
    if out.is_empty() {
        return Err("На дорожках не найдено речи для сравнения.".into());
    }
    Ok(out)
}

fn engine(
    root: &Path,
    model: &str,
    language: SpeechLanguage,
) -> Result<Box<dyn BatchTranscriber>, String> {
    #[cfg(feature = "gigaam")]
    if model == "gigaam" {
        return Ok(Box::new(
            stt::GigaamBatchTranscriber::open(root).map_err(|_| "Не удалось загрузить GigaAM.")?,
        ));
    }
    let checkpoint;
    let (root, model) = if let Some((base, key)) = model.split_once('@') {
        checkpoint = reference::dataset::training::checkpoint(root, key)?;
        (checkpoint.as_path(), base)
    } else {
        (root, model)
    };
    Ok(Box::new(
        WhisperBatchTranscriber::open(root, model, LanguagePolicy::with_primary(language))
            .map_err(|_| "Не удалось загрузить Whisper.")?,
    ))
}

#[derive(Deserialize)]
pub(crate) struct Request {
    id: String,
    models: Vec<String>,
    language: String,
    preview: bool,
}

impl Lab {
    fn check(&self) -> Result<(), String> {
        if self.0.lock().unwrap().cancel {
            Err(CANCEL.into())
        } else {
            Ok(())
        }
    }

    fn compare(&self, root: &Path, request: Request) -> Result<String, String> {
        let Request {
            id,
            models: ids,
            language,
            preview,
        } = request;
        let policy = SpeechLanguage::from_code(&language).ok_or("Неизвестный язык")?;
        let available = models(root);
        if ids.len() < 2
            || ids.iter().enumerate().any(|(i, m)| {
                !available.contains(m)
                    || ids[..i].contains(m)
                    || m == "gigaam" && language != "ru"
                    || external::MODELS.contains(&m.as_str())
                        && !matches!(language.as_str(), "ru" | "en")
            })
        {
            return Err(
                "Выберите как минимум две разные установленные модели для этого языка.".into(),
            );
        }
        let use_hybrid = ids.iter().any(|m| m == hybrid::ID);
        let mut ids = ids;
        if use_hybrid {
            if language != "ru" {
                return Err("Для гибрида выберите русский язык.".into());
            }
            ids.retain(|m| m != hybrid::ID);
            for name in [hybrid::BASE, hybrid::SECOND] {
                if !ids.iter().any(|m| m == name) {
                    ids.push(name.into());
                }
            }
        }
        let _guard = super::editor::lock(root)?;
        let db = LibrarySnapshot::open(root).map_err(|e| e.to_string())?;
        if !db
            .meetings()
            .map_err(|_| AUDIO)?
            .iter()
            .any(|m| m.id == id && m.ended_at_ms.is_some() && m.audio_deleted_at_ms.is_none())
        {
            return Err(AUDIO.into());
        }
        directory(root, &id)?;
        let clips = clips(&db, &id, self, preview)?;
        let mut plans = vec![];
        for model in &ids {
            plans.push(match windows::width(model) {
                Some(width) => windows::plan(&db, &id, &clips, width, preview)?,
                None => vec![],
            });
        }

        let mut rows: Vec<_> = clips
            .iter()
            .map(|c| Row {
                start: c.start,
                end: c.end,
                channel: c.channel.code().into(),
                texts: vec![],
                choice: None,
            })
            .collect();
        let mut elapsed = vec![];
        let mut timings = vec![];
        self.0.lock().unwrap().total = plans
            .iter()
            .map(|plan| {
                if plan.is_empty() {
                    clips.len()
                } else {
                    plan.len()
                }
            })
            .sum();
        for (model, plan) in ids.iter().zip(plans) {
            self.check()?;
            self.0.lock().unwrap().model = model.clone();
            let start = Instant::now();
            if !plan.is_empty() {
                let worker = external::Worker::open(root, model, &language, self)?;
                let mut timing = Timing {
                    load_ms: start.elapsed().as_millis() as u64,
                    ..Default::default()
                };
                for row in &mut rows {
                    row.texts.push(String::new());
                }
                for window in plan {
                    self.check()?;
                    window.decode(&worker, self, &db, &id, &mut rows, &mut timing)?;
                    self.0.lock().unwrap().done += 1;
                }
                timings.push(timing);
                elapsed.push(start.elapsed().as_millis() as u64);
                continue;
            }
            enum Decoder {
                Native(Box<dyn BatchTranscriber>),
                Process(external::Worker),
            }
            let mut decoder = if external::MODELS.contains(&model.as_str()) {
                Decoder::Process(external::Worker::open(root, model, &language, self)?)
            } else {
                Decoder::Native(engine(root, model, policy)?)
            };
            let mut timing = Timing {
                load_ms: start.elapsed().as_millis() as u64,
                ..Default::default()
            };
            for (clip, row) in clips.iter().zip(&mut rows) {
                self.check()?;
                let began = Instant::now();
                let (text, first) = match &mut decoder {
                    Decoder::Process(worker) => worker.transcribe(self, &clip.pcm)?,
                    Decoder::Native(local) => {
                        let segments = local
                            .transcribe_all(&clip.pcm, RATE, &mut |_| self.check().is_ok())
                            .map_err(|_| {
                                self.check().err().unwrap_or_else(|| {
                                    format!("Сбой распознавания модели {model}.")
                                })
                            })?;
                        (
                            segments
                                .into_iter()
                                .map(|s| s.text)
                                .collect::<Vec<_>>()
                                .join(" "),
                            None,
                        )
                    }
                };
                timing.clip_us.push(began.elapsed().as_micros() as u64);
                timing.first_ms.push(first);
                row.texts.push(text);
                self.0.lock().unwrap().done += 1;
            }
            timings.push(timing);
            elapsed.push(start.elapsed().as_millis() as u64);
        }
        self.check()?;
        let mut run = Run {
            block_reader: true,
            id: Uuid::new_v4().to_string(),
            meeting: id,
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            language,
            preview,
            rows,
            models: ids,
            elapsed,
            timings,
        };
        if use_hybrid {
            let terms = db.terms().map_err(|_| FILE)?;
            let dictionary = glossary::GlossaryEngine::from_terms(glossary::active_terms(
                &terms,
                Some(&run.meeting),
            ));
            hybrid::derive(&mut run, &dictionary)?;
            self.check()?;
        }
        write(root, &run)?;
        Ok(run.id)
    }
}

#[tauri::command]
pub(crate) async fn lab_catalog(app: tauri::AppHandle, id: String) -> Result<Catalog, String> {
    let root = super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || catalog(&root, &id))
        .await
        .map_err(|_| FILE)?
}
#[tauri::command]
pub(crate) fn lab_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, Lab>,
    request: Request,
) -> Result<(), String> {
    let root = super::models::root(&app)?;
    let lab = state.inner().clone();
    let mut p = state.0.lock().unwrap();
    if p.running {
        return Err(BUSY.into());
    }
    *p = Progress {
        running: true,
        meeting: request.id.clone(),
        ..Default::default()
    };
    tauri::async_runtime::spawn(async move {
        let worker = lab.clone();
        let result = tauri::async_runtime::spawn_blocking(move || worker.compare(&root, request))
            .await
            .unwrap_or_else(|_| Err("Сбой сравнения моделей.".into()));
        let mut p = lab.0.lock().unwrap();
        p.running = false;
        match result {
            Ok(id) => p.run = id,
            Err(e) => p.error = e,
        }
    });
    Ok(())
}
#[tauri::command]
pub(crate) fn lab_status(state: tauri::State<'_, Lab>, cancel: bool) -> Progress {
    let mut p = state.0.lock().unwrap();
    if cancel && p.running {
        p.cancel = true
    }
    p.clone()
}
fn choose(
    root: &Path,
    id: &str,
    run: &str,
    index: usize,
    choice: Option<Choice>,
) -> Result<(), String> {
    let _guard = super::editor::lock(root)?;
    let mut data = read(root, id, run)?;
    let row = data.rows.get_mut(index).ok_or(FILE)?;
    if choice.is_some_and(|c| !c.valid(&row.texts)) {
        return Err(FILE.into());
    }
    row.choice = choice;
    write(root, &data)
}
#[tauri::command]
pub(crate) fn lab_choose(
    app: tauri::AppHandle,
    id: String,
    run: String,
    index: usize,
    choice: Option<Choice>,
) -> Result<(), String> {
    choose(&super::models::root(&app)?, &id, &run, index, choice)
}
#[tauri::command]
pub(crate) fn lab_delete(app: tauri::AppHandle, id: String, run: String) -> Result<(), String> {
    let root = super::models::root(&app)?;
    let _guard = super::editor::lock(&root)?;
    fs::remove_file(path(&root, &id, &run)?).map_err(|_| SAVE.into())
}
#[tauri::command]
pub(crate) async fn lab_audio(
    app: tauri::AppHandle,
    id: String,
    run: String,
    index: usize,
) -> Result<tauri::ipc::Response, String> {
    let root = super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let data = read(&root, &id, &run)?;
        let row = data.rows.get(index).ok_or(AUDIO)?;
        let db = LibrarySnapshot::open(&root).map_err(|_| AUDIO)?;
        let clip = db
            .audio_range(
                &id,
                AudioChannel::from_code(&row.channel),
                row.start,
                row.end,
            )
            .map_err(|_| AUDIO)?;
        if clip.pcm.is_empty() || clip.sample_rate != RATE {
            return Err(AUDIO.into());
        }
        Ok(tauri::ipc::Response::new(super::editor::encode_pcm(clip)))
    })
    .await
    .map_err(|_| AUDIO)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage::AudioManifestStore;
    #[test]
    fn same_ranges_and_silence() {
        let mut pcm = vec![0; RATE as usize * 4];
        assert!(pieces(&pcm).is_empty());
        pcm[16000..24000].fill(2000);
        pcm[48000..56000].fill(1000);
        let parts = pieces(&pcm);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].start_ms, parts[0].end_ms), (650, 1850));
        assert_eq!(samples(&pcm, RATE, &parts[1])[8000], 1000);
    }
    #[test]
    fn preview_matches_first_five_across_channels_and_gaps() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = AudioManifestStore::open(tmp.path()).unwrap();
        db.begin_session("demo", 100, "Тест").unwrap();
        let mut pcm = vec![0_i16; 32000];
        pcm[8000..16000].fill(2000);
        let bytes = pcm
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect::<Vec<_>>();
        for i in 0..4 {
            db.append_chunk(AudioChannel::Mic, &bytes, RATE, i * 4000)
                .unwrap();
            db.append_chunk(AudioChannel::System, &bytes, RATE, i * 4000 + 2000)
                .unwrap();
        }
        db.end_session(16100).unwrap();
        drop(db);
        let db = LibrarySnapshot::open(tmp.path()).unwrap();
        let lab = Lab::default();
        let all = clips(&db, "demo", &lab, false).unwrap();
        let first = clips(&db, "demo", &lab, true).unwrap();
        assert_eq!(all.len(), 8);
        assert_eq!(first.len(), 5);
        for (i, (a, b)) in first.iter().zip(&all).enumerate() {
            assert_eq!(a.start, 150 + 2000 * i as u64);
            assert_eq!((a.channel, a.start, a.end), (b.channel, b.start, b.end));
            assert!(a.pcm == b.pcm);
        }
    }

    #[test]
    fn speech_after_player_limit_is_scored_and_not_split() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = AudioManifestStore::open(tmp.path()).unwrap();
        db.begin_session("demo", 100, "Тест").unwrap();
        for second in 0..66 {
            let value = if matches!(second, 29 | 30 | 63) { 1 } else { 0 };
            db.append_chunk(AudioChannel::Mic, &vec![value; 32000], RATE, second * 1000)
                .unwrap();
        }
        db.end_session(66100).unwrap();
        drop(db);
        let db = LibrarySnapshot::open(tmp.path()).unwrap();
        for preview in [false, true] {
            let parts = clips(&db, "demo", &Lab::default(), preview).unwrap();
            assert_eq!(parts.len(), 2);
            assert_eq!((parts[0].start, parts[0].end), (28650, 31350));
            assert_eq!(parts[1].start, 62650);
            for (width, count) in [(15000, 5), (30000, 3)] {
                let plan = windows::plan(&db, "demo", &parts, width, preview).unwrap();
                assert_eq!(plan.len(), count);
                assert_eq!(plan.first().unwrap().start, 0);
                assert_eq!(
                    plan.last().unwrap().end,
                    if preview { parts[1].end } else { 66000 }
                );
                for pair in plan.windows(2) {
                    assert_eq!(pair[0].end - pair[0].start, width);
                    assert_eq!(pair[0].end, pair[1].start);
                }
            }
        }
    }

    #[test]
    fn choices_are_local_and_reversible() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("sessions/a")).unwrap();
        let run = Run {
            block_reader: true,
            id: Uuid::new_v4().to_string(),
            meeting: "a".into(),
            created: 5,
            models: vec!["base".into(), "small".into()],
            elapsed: vec![10, 11],
            timings: vec![],
            language: "ru".into(),
            preview: false,
            rows: vec![Row {
                channel: "mic".into(),
                start: 20,
                end: 530,
                texts: vec!["one".into(), "two".into()],
                choice: None,
            }],
        };
        write(root, &run).unwrap();
        let path = root
            .join("sessions/a/lab-v1")
            .join(format!("{}.json", run.id));
        let mut json = serde_json::to_value(&run).unwrap();
        json["timings"] = serde_json::json!([{"load_ms":5,"clip_us":[],"first_ms":[]}]);
        fs::write(&path, json.to_string()).unwrap();
        assert!(read(root, "a", &run.id).is_err());
        json.as_object_mut().unwrap().remove("timings");
        fs::write(&path, json.to_string()).unwrap();
        assert!(read(root, "a", &run.id).unwrap().timings.is_empty());
        let set = |choice: Option<usize>| choose(root, "a", &run.id, 0, choice.map(Choice::Model));
        let shared = Some(Choice::Shared(Verdict::All));
        choose(root, "a", &run.id, 0, shared).unwrap();
        assert_eq!(read(root, "a", &run.id).unwrap().rows[0].choice, shared);
        assert_eq!(serde_json::to_string(&shared).unwrap(), r#""all""#);
        assert!(!Choice::Shared(Verdict::All).valid(&["ok".into(), "...".into()]));
        set(None).unwrap();
        assert!(set(Some(3)).is_err());
        assert!(read(root, "../a", &run.id).is_err());
        assert!(read(root, "a", "../file").is_err());
        fs::write(root.join("sessions/a/lab-v1/broken.json"), b"{").unwrap();
        assert_eq!(catalog(root, "a").unwrap().invalid, 1);
        set(Some(1)).unwrap();
        assert_eq!(catalog(root, "a").unwrap().history[0].chosen, 1);
        set(Some(0)).unwrap();
        assert_eq!(
            read(root, "a", &run.id).unwrap().rows[0].choice,
            Some(Choice::Model(0))
        );
        set(None).unwrap();
        assert_eq!(read(root, "a", &run.id).unwrap().rows[0].choice, None);
    }

    #[test]
    #[ignore = "bash check-lab.sh создаёт временную запись и подключает установленные модели"]
    fn lab_fixture() {
        let root = PathBuf::from(std::env::var_os("MEETINGRAFT_LAB_FIXTURE").unwrap());
        let mut db = AudioManifestStore::open(&root).unwrap();
        db.begin_session("demo", 100, "Тест").unwrap();
        let mut speech = vec![0; 16000];
        speech.extend(fs::read(root.join("speech.raw")).unwrap());
        speech.extend(vec![0; 16000]);
        for (channel, offset) in [(AudioChannel::Mic, 0), (AudioChannel::System, 8000)] {
            for (i, buf) in speech.chunks(3200).enumerate() {
                db.append_chunk(channel, buf, 16000, offset + i as u64 * 100)
                    .unwrap();
            }
        }
        db.end_session(16000).unwrap();
        drop(db);
        let ids = models(&root);
        assert!(ids.len() >= 2);
        let before = fs::read(root.join("meetingraft.sqlite3")).unwrap();
        let request = || Request {
            id: "demo".into(),
            models: ids.clone(),
            language: "ru".into(),
            preview: false,
        };
        let lab = Lab::default();
        lab.0.lock().unwrap().cancel = true;
        assert_eq!(lab.compare(&root, request()).unwrap_err(), CANCEL);
        assert!(catalog(&root, "demo").unwrap().history.is_empty());
        lab.0.lock().unwrap().cancel = false;
        let key = lab.compare(&root, request()).unwrap();
        let run = read(&root, "demo", &key).unwrap();
        println!(
            "Движки {:?}, мс {:?}, фрагментов {}",
            ids,
            run.elapsed,
            run.rows.len()
        );
        for channel in ["mic", "system"] {
            for i in 0..ids.len() {
                assert!(
                    run.rows
                        .iter()
                        .any(|r| r.channel == channel && !r.texts[i].is_empty()),
                    "нет распознавания {} {}",
                    channel,
                    ids[i]
                );
            }
        }
        assert_eq!(ids.len(), run.timings.len());
        for (model, timing) in ids.iter().zip(&run.timings) {
            assert!(timing.clip_us.iter().all(|&us| us > 0));
            println!(
                "{model} load {} ms, clips {:?} us, first {:?} ms",
                timing.load_ms, timing.clip_us, timing.first_ms
            );
            if model.ends_with("-live") {
                assert!(timing.first_ms.iter().any(Option::is_some));
            }
            if external::MODELS.contains(&model.as_str()) {
                let worker = external::Worker::open(&root, model, "ru", &lab).unwrap();
                if windows::width(model).is_some() {
                    assert_eq!(worker.request(&lab, &vec![0; 80000]).unwrap(), "WORDS");
                    continue;
                }
                assert_eq!(
                    worker.transcribe(&lab, &vec![0; 80000]).unwrap(),
                    (String::new(), None),
                    "{model}"
                );
            }
        }
        reference::check_fixture(&root, &run);
        choose(&root, "demo", &key, 0, Some(Choice::Model(1))).unwrap();
        assert_eq!(
            read(&root, "demo", &key).unwrap().rows[0].choice,
            Some(Choice::Model(1))
        );
        assert!(before == fs::read(root.join("meetingraft.sqlite3")).unwrap());
    }
}

#[test]
#[ignore = "Только копия с маркером и установленными локальными движками"]
fn hybrid_copy() {
    let root = PathBuf::from(std::env::var_os("RAFT_REVISION_COPY").unwrap());
    assert!(root.join(".allow-editor-replay").is_file());
    let db = LibrarySnapshot::open(&root).unwrap();
    let id = db.meetings().unwrap()[0].id.clone();
    let lab = Lab::default();
    let key = lab
        .compare(
            &root,
            Request {
                id: id.clone(),
                language: "ru".into(),
                preview: false,
                models: [
                    hybrid::BASE,
                    "gigaam-v4-15s",
                    "gigaam-v4-30s",
                    hybrid::SECOND,
                    hybrid::ID,
                ]
                .map(String::from)
                .to_vec(),
            },
        )
        .unwrap();
    let run = read(&root, &id, &key).unwrap();
    assert_eq!(run.models.len(), 5);
    assert_eq!(run.models[4], hybrid::ID);
    for i in 0..5 {
        assert!(run.rows.iter().any(|r| !r.texts[i].is_empty()));
    }
    println!("{} {:?}", run.rows.len(), run.elapsed);
}
