mod dictionary;
mod editor;
mod lab;
mod lan;
mod summaries;
use lab::reference::dataset::training;
mod recording;
pub use recording::stop_before_exit;
mod models;
use domain::{body_fingerprint, ArtifactKind};
use serde::Serialize;
use std::sync::Mutex;
use storage::LibrarySnapshot;
use tauri::Manager;

#[derive(Default)]
struct Library(Mutex<Option<LibrarySnapshot>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Meeting {
    id: String,
    title: String,
    started_at: u64,
    duration: Option<u64>,
    has_final: bool,
    editable_version: Option<u32>,
    artifact_count: u64,
    audio_deleted: bool,
    has_audio: bool,
}

#[derive(Serialize)]
struct Document {
    artifact: Option<String>,
    fingerprint: Option<String>,
    created: Option<u64>,
    version: Option<u32>,
    title: String,
    body: String,
    stale: bool,
    playback: Option<u32>,
    brief_version: Option<u32>,
    template: Option<String>,
}

#[derive(Serialize)]
struct Detail {
    channels: Vec<String>,
    documents: Vec<Document>,
}

const READ_ERROR: &str = "Не удалось прочитать данные встречи";

#[tauri::command]
fn library_list(
    app: tauri::AppHandle,
    library: tauri::State<'_, Library>,
) -> Result<Vec<Meeting>, String> {
    // Путь не зависит от параметров WebView. Совпадает с корнем SwiftUI на Mac.
    let root = app
        .path()
        .data_dir()
        .map_err(|_| READ_ERROR)?
        .join("meetingraft");
    let snapshot = LibrarySnapshot::open(&root).map_err(|error| error.to_string())?;
    let meetings = snapshot
        .meetings()
        .map_err(|_| READ_ERROR)?
        .into_iter()
        .map(|m| {
            Ok(Meeting {
                editable_version: if m.ended_at_ms.is_some() {
                    snapshot.editable_version(&m.id).map_err(|_| READ_ERROR)?
                } else {
                    None
                },
                has_audio: m.ended_at_ms.is_some()
                    && m.audio_deleted_at_ms.is_none()
                    && !snapshot
                        .audio_channels(&m.id)
                        .map_err(|_| READ_ERROR)?
                        .is_empty(),
                duration: m.duration_ms(),
                id: m.id,
                title: m.title,
                started_at: m.started_at_ms,
                has_final: m.has_final,
                artifact_count: m.artifact_count,
                audio_deleted: m.audio_deleted_at_ms.is_some(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    *library.0.lock().map_err(|_| READ_ERROR)? = Some(snapshot);
    Ok(meetings)
}

#[tauri::command]
fn library_detail(id: String, library: tauri::State<'_, Library>) -> Result<Detail, String> {
    let guard = library.0.lock().map_err(|_| READ_ERROR)?;
    let snapshot = guard.as_ref().ok_or("Обновите список встреч")?;
    read_detail(snapshot, &id).map_err(|_| READ_ERROR.into())
}

fn read_detail(
    snapshot: &LibrarySnapshot,
    id: &str,
) -> Result<Detail, storage::AudioManifestError> {
    let finals = snapshot.transcripts(id)?;
    let latest = finals
        .first()
        .map(|t| (t.version, body_fingerprint(&t.body_markdown)));
    let mut documents: Vec<_> = finals
        .into_iter()
        .map(|t| Document {
            artifact: None,
            fingerprint: Some(body_fingerprint(&t.body_markdown)),
            created: None,
            version: Some(t.version),
            title: format!("Расшифровка · v{}", t.version),
            body: t.body_markdown,
            stale: false,
            playback: None,
            brief_version: None,
            template: None,
        })
        .collect();
    for a in snapshot.artifacts(id)?.into_iter().rev() {
        let kind = match a.kind {
            ArtifactKind::Brief => "Итоги",
            ArtifactKind::FollowUp => "Письмо",
        };
        let source = a.source_version.zip(a.source_fingerprint);
        let stale = source.is_some() && latest.is_some() && source != latest;
        let playback = source.as_ref().and_then(|(v, fp)| {
            documents
                .iter()
                .find(|d| d.version == Some(*v) && d.fingerprint.as_ref() == Some(fp))
                .and_then(|d| d.version)
        });
        documents.push(Document {
            brief_version: a.source_version.filter(|_| a.kind == ArtifactKind::Brief),
            playback: playback
                .filter(|_| a.kind == ArtifactKind::Brief && a.body_markdown.contains(" · #")),
            template: Some(a.template_id),
            artifact: Some(a.id),
            fingerprint: None,
            created: Some(a.created_at_ms),
            version: None,
            title: format!(
                "{kind} · {}",
                a.source_version
                    .map_or_else(|| "без версии".into(), |v| format!("v{v}"))
            ),
            body: a.body_markdown,
            stale,
        });
    }
    let captions = snapshot.captions(id)?;
    if !captions.is_empty() {
        let body = captions
            .into_iter()
            .map(|event| {
                let label = match event.channel {
                    domain::AudioChannel::Mic => "Микрофон",
                    domain::AudioChannel::System => "Система",
                };
                format!("{label} · {}", event.text)
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        documents.push(Document {
            artifact: None,
            fingerprint: None,
            created: None,
            version: None,
            title: "Живые субтитры".into(),
            body,
            stale: false,
            playback: None,
            brief_version: None,
            template: None,
        });
    }
    Ok(Detail {
        channels: snapshot.audio_channels(id)?,
        documents,
    })
}

pub fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        .manage(recording::Recorder::default())
        .manage(Library::default())
        .manage(editor::Preparation::default())
        .manage(lab::Lab::default())
        .manage(std::sync::Arc::new(training::Job::default()))
        .manage(std::sync::Arc::new(
            lab::reference::dataset::Export::default(),
        ))
        .invoke_handler(tauri::generate_handler![
            lan::lan_configure,
            lan::lan_generate,
            summaries::summary_templates,
            summaries::summary_template_change,
            summaries::summary_generate,
            summaries::summary_status,
            summaries::summary_save,
            editor::summary_compare::summary_compare,
            editor::summary_compare::summary_sources,
            training::training_catalog,
            training::training_start,
            training::training_progress,
            training::training_delete,
            training::training_reveal,
            library_list,
            library_detail,
            lab::reference::dataset::dataset_list,
            lab::reference::dataset::dataset_update,
            lab::reference::dataset::dataset_audio,
            lab::reference::dataset::dataset_export,
            lab::reference::dataset::dataset_progress,
            lab::reference::dataset::dataset_reveal,
            lab::lab_catalog,
            lab::lab_start,
            lab::lab_status,
            lab::reference::lab_run,
            lab::reference::lab_reference,
            lab::reference::lab_forget,
            lab::lab_choose,
            lab::lab_audio,
            lab::lab_delete,
            editor::editor_load,
            editor::editor_save,
            editor::editor_audio,
            dictionary::dictionary,
            dictionary::dictionary_export,
            editor::editor_glossary,
            editor::editor_prepare,
            editor::editor_progress,
            models::model_settings_load,
            models::model_settings_save,
            models::local_models,
            recording::recording_start,
            recording::recording_status,
            recording::recording_stop,
            recording::recording_dismiss
        ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{Artifact, FinalTranscript};
    use storage::AudioManifestStore;

    #[test]
    fn details_keep_versions_and_flag_outdated_summary() {
        let root = std::env::temp_dir().join(format!("mr-desktop-test-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut writer = AudioManifestStore::open(&root).unwrap();
        writer.begin_session("a", 10, "Пример").unwrap();
        writer.end_session(20).unwrap();
        for version in [1, 2] {
            writer
                .upsert_final_transcript(&FinalTranscript {
                    meeting_id: "a".into(),
                    version,
                    created_at_ms: 30,
                    body_markdown: format!("Текст {version}"),
                })
                .unwrap();
        }
        writer
            .insert_artifact(&Artifact {
                id: "test".into(),
                meeting_id: "a".into(),
                kind: ArtifactKind::Brief,
                template_id: "test".into(),
                body_markdown: "Итоги".into(),
                created_at_ms: 50,
                source_version: Some(2),
                source_fingerprint: Some(body_fingerprint("До правки")),
            })
            .unwrap();
        drop(writer);
        let library = LibrarySnapshot::open(&root).unwrap();
        let detail = read_detail(&library, "a").unwrap();
        assert_eq!(detail.documents.len(), 3);
        assert_eq!(detail.documents[0].body, "Текст 2");
        assert!(detail.documents[2].stale);
        assert!(read_detail(&library, "b").unwrap().documents.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Явный запуск с путём к локальной библиотеке. Печатаются только счётчики"]
    fn check_local_library() {
        let root = std::env::var_os("MEETINGRAFT_CHECK_ROOT").unwrap();
        let snapshot = LibrarySnapshot::open(std::path::Path::new(&root)).unwrap();
        let rows = snapshot.meetings().unwrap();
        let mut materials = 0;
        let mut editable = 0;
        let mut can_prepare = 0;
        for row in &rows {
            let Ok(detail) = read_detail(&snapshot, &row.id) else {
                panic!("Ошибка чтения карточки")
            };
            materials += detail.documents.len();
            if row.ended_at_ms.is_some() {
                let mut ready = false;
                for version in detail.documents.iter().filter_map(|d| d.version) {
                    if !snapshot.segments(&row.id, version).unwrap().is_empty() {
                        ready = true;
                        break;
                    }
                }
                assert_eq!(ready, snapshot.editable_version(&row.id).unwrap().is_some());
                if ready {
                    editable += 1
                } else if row.has_final
                    && row.audio_deleted_at_ms.is_none()
                    && !detail.channels.is_empty()
                {
                    can_prepare += 1
                }
            }
        }
        println!("С репликами: {editable}, с аудио для подготовки: {can_prepare}");
        println!(
            "Прочитано встреч: {}, материалов вместе с субтитрами: {materials}",
            rows.len()
        );
    }
}
