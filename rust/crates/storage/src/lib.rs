//! Локальное хранилище MeetingRaft (ADR-006).

mod audio_manifest;
mod diagnostics_log;
mod migrations;
mod segment_edits;

pub use audio_manifest::{
    AudioManifestError, AudioManifestStore, LibraryError, LibrarySnapshot, ManifestChunk,
    PcmFragment,
};
pub use diagnostics_log::DiagnosticsLog;
pub use migrations::schema_version;

#[cfg(test)]
mod notes_tests {
    use super::*;
    use domain::Note;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_root() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "meetingraft-notes-test-{nanos}-{:?}",
            std::thread::current().id()
        ))
    }

    #[test]
    fn notes_roundtrip_and_update_keeps_created_at() {
        let root = tmp_root();
        let mut store = AudioManifestStore::open(&root).expect("store");
        assert!(store.list_notes().expect("list").is_empty());

        let note = Note {
            id: "n1".into(),
            title: "Первая".into(),
            body_markdown: "Текст".into(),
            created_at_ms: 100,
            updated_at_ms: 100,
        };
        store.save_note(&note).expect("save");
        let loaded = store.get_note("n1").expect("get").expect("note");
        assert_eq!(loaded, note);

        let mut updated = note.clone();
        updated.title = "Вторая".into();
        updated.updated_at_ms = 200;
        store.save_note(&updated).expect("update");
        let loaded = store.get_note("n1").expect("get").expect("note");
        assert_eq!(loaded.title, "Вторая");
        assert_eq!(loaded.created_at_ms, 100);
        assert_eq!(loaded.updated_at_ms, 200);

        assert!(store.delete_note("n1").expect("delete"));
        assert!(!store.delete_note("n1").expect("delete missing"));
        assert!(store.get_note("n1").expect("get").is_none());
    }
}
