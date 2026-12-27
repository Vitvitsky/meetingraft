//! Снимок для второго клиента. SQLite не получает путь к рабочей базе.
use super::{AudioManifestError, AudioManifestStore};
use domain::{Artifact, CaptionEvent, CaptionPhase, FinalTranscript, MeetingSummary};
use rusqlite::Connection;
use std::{fs, io, path::Path};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("Библиотека ещё не создана")]
    Missing,
    #[error("Библиотека меняется. Завершите запись и повторите обновление")]
    Busy,
    #[error("Версия библиотеки не совпадает с версией приложения")]
    Version,
    #[error("Не удалось прочитать локальную библиотеку")]
    Read,
}

pub struct LibrarySnapshot(AudioManifestStore);

fn check_journals(root: &Path) -> Result<(), LibraryError> {
    for name in ["meetingraft.sqlite3-wal", "meetingraft.sqlite3-journal"] {
        match fs::metadata(root.join(name)) {
            Ok(meta) if meta.len() > 0 => return Err(LibraryError::Busy),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(LibraryError::Read),
            _ => {}
        }
    }
    Ok(())
}

impl LibrarySnapshot {
    pub fn open(root: &Path) -> Result<Self, LibraryError> {
        let path = root.join("meetingraft.sqlite3");
        check_journals(root)?;
        let before = fs::metadata(&path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => LibraryError::Missing,
            _ => LibraryError::Read,
        })?;
        // deserialize_read_exact использует sqlite3_malloc с длиной i32.
        if !before.is_file() || !(100..=i32::MAX as u64).contains(&before.len()) {
            return Err(LibraryError::Read);
        }
        let mut bytes = fs::read(&path).map_err(|_| LibraryError::Read)?;
        let after = fs::metadata(&path).map_err(|_| LibraryError::Read)?;
        check_journals(root)?;
        if before.modified().map_err(|_| LibraryError::Read)?
            != after.modified().map_err(|_| LibraryError::Read)?
            || before.len() != after.len()
            || before.len() != bytes.len() as u64
        {
            return Err(LibraryError::Busy);
        }
        // sqlite3_deserialize требует rollback-формат. Меняем только копию
        // без незавершённых журналов (sqlite.org/c3ref/deserialize.html).
        if bytes[18..20] == [2, 2] {
            bytes[18..20].copy_from_slice(&[1, 1]);
        }
        let mut conn = Connection::open_in_memory().map_err(|_| LibraryError::Read)?;
        conn.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), true)
            .map_err(|_| LibraryError::Read)?;
        conn.execute_batch(
            "PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;",
        )
        .map_err(|_| LibraryError::Read)?;
        let version: u32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|_| LibraryError::Read)?;
        if version != crate::schema_version() {
            return Err(LibraryError::Version);
        }
        Ok(Self(AudioManifestStore {
            root: root.into(),
            conn,
            active_session: None,
            next_seq: [0, 0],
            pending: [None, None],
        }))
    }

    pub fn meetings(&self) -> Result<Vec<MeetingSummary>, AudioManifestError> {
        self.0.list_meeting_summaries()
    }

    pub fn transcripts(&self, id: &str) -> Result<Vec<FinalTranscript>, AudioManifestError> {
        self.0.list_final_transcripts(id)
    }

    pub fn captions(&self, id: &str) -> Result<Vec<CaptionEvent>, AudioManifestError> {
        Ok(self
            .0
            .list_captions(id)?
            .into_iter()
            .filter(|event| event.phase == CaptionPhase::Final)
            .collect())
    }

    pub fn artifacts(&self, id: &str) -> Result<Vec<Artifact>, AudioManifestError> {
        self.0.list_artifacts(id)
    }

    pub fn audio_channels(&self, id: &str) -> Result<Vec<String>, AudioManifestError> {
        let mut stmt = self.0.conn.prepare(
            "SELECT DISTINCT channel FROM audio_manifest WHERE session_id = ?1 ORDER BY channel",
        )?;
        Ok(stmt
            .query_map([id], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn snapshot_never_creates_migrates_or_writes() {
        let root = std::env::temp_dir().join(format!(
            "mr-read-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(matches!(
            LibrarySnapshot::open(&root),
            Err(LibraryError::Missing)
        ));
        assert!(!root.exists());
        let mut writer = AudioManifestStore::open(&root).unwrap();
        writer.begin_session("a", 10, "Пример").unwrap();
        for (i, phase) in [CaptionPhase::Partial, CaptionPhase::Final]
            .into_iter()
            .enumerate()
        {
            writer
                .append_caption(
                    "a",
                    &CaptionEvent::new(i.to_string(), "Тест".into(), phase),
                    11 + i as u64,
                )
                .unwrap();
        }
        writer.end_session(30).unwrap();
        assert!(matches!(
            LibrarySnapshot::open(&root),
            Err(LibraryError::Busy)
        ));
        drop(writer);
        let path = root.join("meetingraft.sqlite3");
        let files = || {
            fs::read_dir(&root)
                .unwrap()
                .map(|file| file.unwrap().file_name())
                .collect::<std::collections::BTreeSet<_>>()
        };
        let names = files();
        let before = fs::read(&path).unwrap();
        let snapshot = LibrarySnapshot::open(&root).unwrap();
        assert_eq!(snapshot.meetings().unwrap()[0].duration_ms(), Some(20));
        assert!(snapshot.0.conn.execute("DELETE FROM sessions", []).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(files(), names);
        assert_eq!(snapshot.captions("a").unwrap().len(), 1);
        assert_eq!(
            snapshot.captions("a").unwrap()[0].phase,
            CaptionPhase::Final
        );
        assert!(snapshot.captions("b").unwrap().is_empty());
        let old = Connection::open(&path).unwrap();
        old.execute_batch("PRAGMA user_version=1").unwrap();
        drop(old);
        assert!(matches!(
            LibrarySnapshot::open(&root),
            Err(LibraryError::Version)
        ));
        assert_eq!(snapshot.meetings().unwrap().len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
