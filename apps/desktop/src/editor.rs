use domain::{body_fingerprint, GlossaryKind, GlossaryScope};
use meetingraft_ffi::{FfiGlossaryKind, FfiGlossaryScope, FfiGlossaryTerm, MeetingCore};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    path::Path,
    sync::{Arc, Mutex},
};
use storage::LibrarySnapshot;
use tauri::Manager;
use uuid::Uuid;

const READ: &str = "Не удалось прочитать расшифровку. Обновите библиотеку.";
const STALE: &str = "Версия изменилась. Откройте редактор заново.";
const BUSY: &str = "Завершите запись, подготовку расшифровки или сравнение моделей.";
const AUDIO: &str = "Аудио этой реплики недоступно.";

#[derive(Serialize)]
struct Row {
    index: u32,
    start: u64,
    end: u64,
    channel: String,
    speaker: String,
    text: String,
    original: Option<String>,
    audio: bool,
}
#[derive(Serialize)]
struct Person {
    id: String,
    name: String,
    order: i64,
}
#[derive(Serialize)]
pub(crate) struct Editor {
    version: u32,
    versions: Vec<u32>,
    revision: String,
    rows: Vec<Row>,
    speakers: Vec<Person>,
    prepare: bool,
}

fn snapshot(root: &Path) -> Result<LibrarySnapshot, String> {
    LibrarySnapshot::open(root).map_err(|e| e.to_string())
}

fn load(db: &LibrarySnapshot, id: &str, version: u32) -> Result<Editor, String> {
    let meeting = db
        .meetings()
        .map_err(|_| READ)?
        .into_iter()
        .find(|m| m.id == id && m.ended_at_ms.is_some())
        .ok_or(READ)?;
    let versions: Vec<_> = db
        .transcripts(id)
        .map_err(|_| READ)?
        .into_iter()
        .map(|t| t.version)
        .collect();
    if !versions.contains(&version) {
        return Err(STALE.into());
    }
    let channels = if meeting.audio_deleted_at_ms.is_none() {
        db.audio_channels(id).map_err(|_| READ)?
    } else {
        vec![]
    };
    let speakers = db
        .speakers(id)
        .map_err(|_| READ)?
        .into_iter()
        .map(|s| Person {
            id: s.id,
            name: s.display_name,
            order: s.sort_index,
        })
        .collect();
    let rows: Vec<_> = db
        .segments(id, version)
        .map_err(|_| READ)?
        .into_iter()
        .map(|s| {
            let channel = s.channel.code().to_owned();
            Row {
                index: s.index,
                start: s.start_ms,
                end: s.end_ms,
                audio: channels.contains(&channel)
                    && (1..=300_000).contains(&s.end_ms.saturating_sub(s.start_ms)),
                channel,
                speaker: s.speaker_id,
                text: s.text,
                original: s.text_edited.then_some(s.original_text),
            }
        })
        .collect();
    let prepare = rows.is_empty()
        && !channels.is_empty()
        && versions.first() == Some(&version)
        && db.editable_version(id).map_err(|_| READ)?.is_none();
    let mut editor = Editor {
        version,
        versions,
        rows,
        speakers,
        prepare,
        revision: String::new(),
    };
    editor.revision = body_fingerprint(&serde_json::to_string(&editor).map_err(|_| READ)?);
    Ok(editor)
}

pub(crate) fn lock(root: &Path) -> Result<File, String> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".desktop-recording.lock"))
        .map_err(|_| READ)?;
    file.try_lock().map_err(|_| BUSY)?;
    Ok(file)
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum Change {
    Text {
        text: String,
    },
    Assign {
        speaker: String,
    },
    Create {
        name: String,
    },
    Rename {
        name: String,
    },
    Term {
        surface: String,
        canonical: String,
        language: String,
        global: bool,
        replacement: bool,
    },
}

fn checked(value: &str, limit: usize) -> Result<String, String> {
    let v = value.trim();
    if v.is_empty() || v.chars().count() > limit || v.contains('\0') {
        return Err("Проверьте длину и содержимое поля.".into());
    }
    Ok(v.to_owned())
}

fn apply(
    root: &Path,
    id: &str,
    version: u32,
    index: u32,
    revision: &str,
    change: Change,
) -> Result<Editor, String> {
    let _lock = lock(root)?;
    let db = snapshot(root)?;
    let current = load(&db, id, version)?;
    if current.revision != revision {
        return Err(STALE.into());
    }
    let row = current
        .rows
        .iter()
        .find(|s| s.index == index)
        .ok_or(STALE)?;
    let core = MeetingCore::with_data_root(root.to_string_lossy().into_owned());
    let unique = |name: &str| -> Result<String, String> {
        let name = checked(name, 100)?;
        if name.contains(['\n', '\r'])
            || current
                .speakers
                .iter()
                .any(|p| p.name.to_lowercase() == name.to_lowercase())
        {
            return Err("Укажите уникальное имя спикера.".into());
        }
        Ok(name)
    };
    let result = match change {
        Change::Text { text } => {
            core.edit_segment_text(id.into(), version, index, checked(&text, 20000)?)
        }
        Change::Assign { speaker } => {
            if !speaker.is_empty() && !current.speakers.iter().any(|p| p.id == speaker) {
                return Err(STALE.into());
            }
            core.assign_segment_speaker(id.into(), version, index, speaker)
        }
        Change::Rename { name } => {
            let p = current
                .speakers
                .iter()
                .find(|p| p.id == row.speaker)
                .ok_or(STALE)?;
            core.upsert_speaker(id.into(), p.id.clone(), unique(&name)?, p.order)
        }
        Change::Create { name } => {
            let speaker = Uuid::new_v4().to_string();
            let order = current
                .speakers
                .iter()
                .map(|p| p.order)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            if !core
                .upsert_speaker(id.into(), speaker.clone(), unique(&name)?, order)
                .is_empty()
            {
                return Err("Не удалось создать спикера.".into());
            }
            core.assign_segment_speaker(id.into(), version, index, speaker)
        }
        Change::Term {
            surface,
            canonical,
            language,
            global,
            replacement,
        } => {
            let surface = checked(&surface, 200)?;
            let canonical = checked(&canonical, 200)?;
            if !matches!(language.as_str(), "ru" | "en" | "es")
                || surface.contains(['\n', '\r'])
                || canonical.contains(['\n', '\r'])
            {
                return Err("Проверьте термин и язык.".into());
            }
            let scope = if global {
                GlossaryScope::Global
            } else {
                GlossaryScope::Meeting {
                    meeting_id: id.into(),
                }
            };
            let existing = db.terms().map_err(|_| READ)?.into_iter().find(|t| {
                t.scope == scope
                    && t.language.code() == language
                    && t.surface.to_lowercase() == surface.to_lowercase()
            });
            let term_id = match existing {
                Some(t)
                    if t.kind == GlossaryKind::Hint && replacement && t.canonical == canonical =>
                {
                    t.id
                }
                Some(_) => return Err("Такой термин уже есть в выбранном глоссарии.".into()),
                None => Uuid::new_v4().to_string(),
            };
            core.upsert_glossary_term(FfiGlossaryTerm {
                id: term_id,
                surface,
                canonical,
                language,
                meeting_id: id.into(),
                scope: if global {
                    FfiGlossaryScope::Global
                } else {
                    FfiGlossaryScope::Meeting
                },
                kind: if replacement {
                    FfiGlossaryKind::Replacement
                } else {
                    FfiGlossaryKind::Hint
                },
            })
        }
    };
    if !result.is_empty() {
        return Err(
            "Не удалось сохранить все изменения. Обновите расшифровку и проверьте результат."
                .into(),
        );
    }
    drop(db);
    load(&snapshot(root)?, id, version)
}

#[tauri::command]
pub(crate) async fn editor_load(
    app: tauri::AppHandle,
    id: String,
    version: u32,
) -> Result<Editor, String> {
    let root = super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let db = snapshot(&root)?;
        let version = if version == 0 {
            db.transcripts(&id)
                .map_err(|_| READ)?
                .first()
                .ok_or(READ)?
                .version
        } else {
            version
        };
        load(&db, &id, version)
    })
    .await
    .map_err(|_| READ)?
}

#[tauri::command]
pub(crate) async fn editor_save(
    app: tauri::AppHandle,
    id: String,
    version: u32,
    index: u32,
    revision: String,
    change: Change,
) -> Result<Editor, String> {
    let root = super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        apply(&root, &id, version, index, &revision, change)
    })
    .await
    .map_err(|_| READ)?
}

fn audio(db: &LibrarySnapshot, id: &str, version: u32, index: u32) -> Result<Vec<u8>, String> {
    let clip = db
        .segment_audio(id, version, index)
        .map_err(|_| AUDIO)?
        .filter(|c| c.sample_rate > 0 && !c.pcm.is_empty())
        .ok_or(AUDIO)?;
    Ok(encode_pcm(clip))
}

pub(crate) fn encode_pcm(clip: storage::PcmFragment) -> Vec<u8> {
    // Частота u32 и моно PCM i16, оба little-endian. Пути из UI не принимаем.
    let mut bytes = Vec::with_capacity(4 + clip.pcm.len() * 2);
    bytes.extend(clip.sample_rate.to_le_bytes());
    for sample in clip.pcm {
        bytes.extend(sample.to_le_bytes())
    }
    bytes
}
#[tauri::command]
pub(crate) async fn editor_audio(
    app: tauri::AppHandle,
    id: String,
    version: u32,
    index: u32,
) -> Result<tauri::ipc::Response, String> {
    let root = super::models::root(&app)?;
    let bytes =
        tauri::async_runtime::spawn_blocking(move || audio(&snapshot(&root)?, &id, version, index))
            .await
            .map_err(|_| AUDIO)??;
    Ok(tauri::ipc::Response::new(bytes))
}

struct Job {
    core: Arc<MeetingCore>,
    job: String,
    id: String,
    _lock: File,
}
#[derive(Default)]
pub(crate) struct Preparation(Mutex<Option<Job>>);

#[derive(Serialize)]
pub(crate) struct Progress {
    state: String,
    done: u32,
    total: u32,
}

impl Job {
    fn progress(&self) -> Progress {
        let p = self.core.final_rebuild_progress(self.job.clone());
        Progress {
            state: p.state,
            done: p.done,
            total: p.total,
        }
    }
    fn running(&self) -> bool {
        matches!(self.progress().state.as_str(), "queued" | "running")
    }
}

pub(crate) fn preparing(app: &tauri::AppHandle) -> bool {
    // После перезагрузки WebView последний опрос мог не состояться.
    let preparation = app.state::<Preparation>();
    let mut current = preparation.0.lock().unwrap();
    if current.as_ref().is_some_and(Job::running) {
        return true;
    }
    *current = None;
    false
}

fn prepare(root: &Path, id: String, version: u32) -> Result<Job, String> {
    let guard = lock(root)?;
    if !load(&snapshot(root)?, &id, version)?.prepare {
        return Err(STALE.into());
    }
    let settings = model_settings::Settings::load(root)?.unwrap_or_default();
    let (engine, model) = settings.batch_selection();
    if engine == "gigaam" {
        return Err(
            "Для редактора в этой сборке выберите Whisper в настройках финальной расшифровки."
                .into(),
        );
    }
    let files = model_settings::inventory(root);
    if (model == "auto" && files.automatic.is_none())
        || (model != "auto" && !files.whisper.iter().any(|m| m == model))
    {
        return Err("Не найдена модель Whisper для финальной расшифровки.".into());
    }
    let core = MeetingCore::with_data_root(root.to_string_lossy().into_owned());
    core.set_post_call_whisper_model(model.into());
    core.set_post_call_recognizer("whisper".into());
    let job = core.start_final_rebuild_named(id.clone(), "Вы".into(), "Система".into());
    Ok(Job {
        core,
        job,
        id,
        _lock: guard,
    })
}

#[tauri::command]
pub(crate) fn editor_prepare(
    app: tauri::AppHandle,
    state: tauri::State<'_, Preparation>,
    id: String,
    version: u32,
) -> Result<(), String> {
    let mut current = state.0.lock().unwrap();
    if current.as_ref().is_some_and(Job::running) {
        return Err(BUSY.into());
    }
    *current = None;
    *current = Some(prepare(&super::models::root(&app)?, id, version)?);
    Ok(())
}

#[tauri::command]
pub(crate) fn editor_progress(
    state: tauri::State<'_, Preparation>,
    id: String,
    cancel: bool,
) -> Result<Option<Progress>, String> {
    let mut current = state.0.lock().unwrap();
    let Some(job) = current.as_ref() else {
        return Ok(None);
    };
    if job.id != id {
        if !job.running() {
            *current = None;
            return Ok(None);
        }
        return Err(BUSY.into());
    }
    if cancel {
        job.core.cancel_final_rebuild(job.job.clone())
    }
    let progress = job.progress();
    if !cancel && !matches!(progress.state.as_str(), "queued" | "running") {
        *current = None
    }
    Ok(Some(progress))
}

#[cfg(test)]
pub(crate) fn check_preparation(root: &Path, id: &str) {
    let before = snapshot(root).unwrap().transcripts(id).unwrap();
    let job = prepare(root, id.into(), before[0].version).unwrap();
    let start = std::time::Instant::now();
    while job.running() {
        assert!(start.elapsed().as_secs() < 120);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(job.progress().state, "succeeded");
    let db = snapshot(root).unwrap();
    let after = db.transcripts(id).unwrap();
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(after[1].body_markdown, before[0].body_markdown);
    let editor = load(&db, id, after[0].version).unwrap();
    for channel in ["mic", "system"] {
        let row = editor.rows.iter().find(|r| r.channel == channel).unwrap();
        assert!(audio(&db, id, editor.version, row.index).unwrap().len() > 4);
    }
    println!("Проверены версия с таймкодами и аудио обеих дорожек");
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{AudioChannel, FinalSegment, FinalTranscript, SpeakerSource};
    use storage::AudioManifestStore;
    #[test]
    fn edit_roundtrip() {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let mut db = AudioManifestStore::open(&root).unwrap();
        db.begin_session("a", 1, "test").unwrap();
        for (ch, signal) in [(AudioChannel::Mic, 17i16), (AudioChannel::System, 42i16)] {
            db.append_chunk(ch, &signal.to_le_bytes().repeat(16000), 16000, 0)
                .unwrap();
        }
        db.end_session(1001).unwrap();
        for version in [1, 2] {
            db.upsert_final_transcript(&FinalTranscript {
                meeting_id: "a".into(),
                version,
                created_at_ms: 30,
                body_markdown: "текст".into(),
            })
            .unwrap();
            db.replace_final_segments(
                "a",
                version,
                &[FinalSegment {
                    index: 0,
                    start_ms: 250,
                    end_ms: 750,
                    channel: AudioChannel::System,
                    speaker_id: String::new(),
                    speaker_source: SpeakerSource::None,
                    text: "текст".into(),
                    text_edited: false,
                    original_text: String::new(),
                }],
            )
            .unwrap();
        }
        drop(db);
        let snap = || snapshot(&root).unwrap();
        let clip = audio(&snap(), "a", 1, 0).unwrap();
        assert_eq!(clip.len(), 16004);
        assert_eq!(&clip[4..], 42i16.to_le_bytes().repeat(8000));
        assert!(audio(&snap(), "a", 1, 1).is_err());
        let view = load(&snap(), "a", 1).unwrap();
        assert!(view.rows[0].audio);
        let save = |e: &Editor, change| apply(&root, "a", 1, 0, &e.revision, change);
        let edit = save(
            &view,
            Change::Text {
                text: "новый текст".into(),
            },
        )
        .unwrap();
        assert_eq!(edit.rows[0].original.as_deref(), Some("текст"));
        assert!(save(
            &view,
            Change::Text {
                text: "устарело".into()
            }
        )
        .is_err());
        assert_eq!(load(&snap(), "a", 2).unwrap().rows[0].text, "текст");
        let undo = save(
            &edit,
            Change::Text {
                text: "текст".into(),
            },
        )
        .unwrap();
        assert_eq!(undo.rows[0].original, None);
        assert!(save(
            &undo,
            Change::Assign {
                speaker: "other".into()
            }
        )
        .is_err());
        let created = save(
            &undo,
            Change::Create {
                name: "Спикер".into(),
            },
        )
        .unwrap();
        assert_eq!(created.rows[0].speaker, created.speakers[0].id);
        let renamed = save(
            &created,
            Change::Rename {
                name: "Автор".into(),
            },
        )
        .unwrap();
        assert_eq!(renamed.speakers[0].name, "Автор");
        assert!(snap().transcripts("a").unwrap()[1]
            .body_markdown
            .contains("Автор"));
        let term = || Change::Term {
            surface: "эл эл эм".into(),
            canonical: "LLM".into(),
            language: "ru".into(),
            global: false,
            replacement: false,
        };
        save(&renamed, term()).unwrap();
        assert!(save(&renamed, term()).is_err());
        assert!(snap().terms().unwrap().iter().any(|t| t.canonical == "LLM"
            && t.kind == GlossaryKind::Hint
            && matches!(&t.scope,GlossaryScope::Meeting{meeting_id} if meeting_id=="a")));
        let guard = lock(&root).unwrap();
        assert!(save(
            &renamed,
            Change::Assign {
                speaker: String::new()
            }
        )
        .is_err());
        drop(guard);
        let mut db = AudioManifestStore::open(&root).unwrap();
        db.delete_meeting_audio("a", 5000).unwrap();
        drop(db);
        assert!(!load(&snap(), "a", 1).unwrap().rows[0].audio);
        assert!(audio(&snap(), "a", 1, 0).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
