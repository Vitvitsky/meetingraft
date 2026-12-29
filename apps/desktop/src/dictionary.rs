use domain::{GlossaryKind, GlossaryScope, GlossaryTerm, SpeechLanguage};
use serde::{Deserialize, Serialize};
use std::path::Path;
use storage::AudioManifestStore;
use uuid::Uuid;

const DB: &str = "Не удалось открыть глоссарий";
const STALE: &str = "Словарь изменился. Обновите список.";
const DUP: &str = "Такой вариант уже есть для выбранного языка и встречи.";

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Entry {
    id: String,
    surface: String,
    canonical: String,
    language: String,
    meeting: String,
    replacement: bool,
}
impl From<GlossaryTerm> for Entry {
    fn from(t: GlossaryTerm) -> Self {
        Self {
            id: t.id,
            surface: t.surface,
            canonical: t.canonical,
            language: t.language.code().into(),
            meeting: match t.scope {
                GlossaryScope::Global => String::new(),
                GlossaryScope::Meeting { meeting_id } => meeting_id,
            },
            replacement: t.kind == GlossaryKind::Replacement,
        }
    }
}
impl Entry {
    fn term(self) -> Result<GlossaryTerm, String> {
        let surface = self.surface.trim();
        let canonical = self.canonical.trim();
        for field in [surface, canonical] {
            if field.is_empty()
                || field.chars().count() > 200
                || field.chars().any(char::is_control)
            {
                return Err("Введите слово и написание до 200 символов.".into());
            }
        }
        Ok(GlossaryTerm {
            id: if self.id.is_empty() {
                Uuid::new_v4().to_string()
            } else {
                self.id
            },
            surface: surface.into(),
            canonical: canonical.into(),
            language: SpeechLanguage::from_code(&self.language).ok_or("Проверьте язык")?,
            scope: if self.meeting.is_empty() {
                GlossaryScope::Global
            } else {
                GlossaryScope::Meeting {
                    meeting_id: self.meeting,
                }
            },
            kind: if self.replacement {
                GlossaryKind::Replacement
            } else {
                GlossaryKind::Hint
            },
        })
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub(crate) enum Action {
    List,
    Save { entry: Entry },
    Delete { id: String },
    Import { csv: String },
}
#[derive(Serialize)]
pub(crate) struct Page {
    entries: Vec<Entry>,
    revision: String,
    added: usize,
    skipped: usize,
}
fn list(db: &AudioManifestStore) -> Result<Page, String> {
    let entries: Vec<Entry> = db
        .list_glossary_terms()
        .map_err(|_| DB)?
        .into_iter()
        .map(Entry::from)
        .collect();
    let revision = domain::body_fingerprint(&serde_json::to_string(&entries).map_err(|_| DB)?);
    Ok(Page {
        entries,
        revision,
        added: 0,
        skipped: 0,
    })
}
fn run(root: &Path, action: Action, revision: &str) -> Result<Page, String> {
    std::fs::create_dir_all(root).map_err(|_| DB)?;
    let _lock = crate::editor::lock(root)?;
    let mut db = AudioManifestStore::open(root).map_err(|_| DB)?;
    let current = list(&db)?;
    if matches!(action, Action::List) {
        return Ok(current);
    }
    if revision != current.revision {
        return Err(STALE.into());
    }
    let mut skipped = 0;
    let import = matches!(action, Action::Import { .. });
    let incoming = match action {
        Action::List => unreachable!(),
        Action::Delete { id } => {
            if !current.entries.iter().any(|e| e.id == id) {
                return Err(STALE.into());
            }
            db.delete_glossary_term(&id).map_err(|_| DB)?;
            return list(&db);
        }
        Action::Save { entry } => {
            if !entry.id.is_empty() && !current.entries.iter().any(|e| e.id == entry.id) {
                return Err(STALE.into());
            }
            vec![entry]
        }
        Action::Import { csv } => {
            if csv.len() > 2_000_000 {
                return Err("CSV должен быть до 2 МБ.".into());
            }
            let (terms, invalid) = glossary::parse_csv(csv.trim_start_matches('\u{feff}'))?;
            skipped = invalid as usize;
            terms.into_iter().map(Entry::from).collect()
        }
    };
    let meetings = db.list_meeting_summaries().map_err(|_| DB)?;
    let mut keys: std::collections::HashMap<_, _> = current
        .entries
        .into_iter()
        .map(|e| ((e.surface.to_lowercase(), e.language, e.meeting), e.id))
        .collect();
    let mut terms = Vec::new();
    for entry in incoming {
        let key = (
            entry.surface.trim().to_lowercase(),
            entry.language.clone(),
            entry.meeting.clone(),
        );
        let result = if !entry.meeting.is_empty() && !meetings.iter().any(|m| m.id == entry.meeting)
        {
            Err("Встреча не найдена".into())
        } else if keys.get(&key).is_some_and(|id| *id != entry.id) {
            Err(DUP.into())
        } else {
            entry.term()
        };
        match result {
            Ok(term) => {
                keys.insert(key, term.id.clone());
                terms.push(term);
            }
            Err(_) if import => skipped += 1,
            Err(e) => return Err(e),
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| DB)?
        .as_millis() as u64;
    db.replace_glossary_from_import(&terms, now)
        .map_err(|_| DB)?;
    Ok(Page {
        added: terms.len(),
        skipped,
        ..list(&db)?
    })
}
#[tauri::command]
pub(crate) async fn dictionary(
    app: tauri::AppHandle,
    request: Action,
    revision: String,
) -> Result<Page, String> {
    let root = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || run(&root, request, &revision))
        .await
        .map_err(|_| DB)?
}

fn export_csv(
    root: &Path,
    folder: &Path,
    ids: &[String],
    revision: &str,
) -> Result<String, String> {
    use std::io::Write;
    const WRITE: &str = "Не удалось сохранить CSV в папку загрузок.";
    let _lock = crate::editor::lock(root)?;
    let db = AudioManifestStore::open(root).map_err(|_| DB)?;
    let page = list(&db)?;
    if page.revision != revision || ids.is_empty() {
        return Err(STALE.into());
    }
    let entries: std::collections::HashMap<_, _> =
        page.entries.iter().map(|t| (&t.id, t)).collect();
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|_| WRITE)?;
    writeln!(file, "surface,canonical,language,scope,meeting_id,kind").map_err(|_| WRITE)?;
    for id in ids {
        let t = entries.get(id).ok_or(STALE)?;
        let fields = [
            t.surface.as_str(),
            &t.canonical,
            &t.language,
            if t.meeting.is_empty() {
                "global"
            } else {
                "meeting"
            },
            &t.meeting,
            if t.replacement { "replacement" } else { "hint" },
        ];
        if fields
            .iter()
            .any(|s| s.trim_start().starts_with(['=', '+', '-', '@']) || s.contains(['\n', '\r']))
        {
            return Err("Исключите из экспорта строки с переносами или с формулами таблиц.".into());
        }
        let line = fields
            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
            .join(",");
        writeln!(file, "{line}").map_err(|_| WRITE)?;
    }
    let name = format!("MeetingRaft-{}.csv", Uuid::new_v4().simple());
    file.persist_noclobber(folder.join(&name))
        .map_err(|_| WRITE)?;
    Ok(name)
}
#[tauri::command]
pub(crate) async fn dictionary_export(
    app: tauri::AppHandle,
    ids: Vec<String>,
    revision: String,
) -> Result<String, String> {
    use tauri::Manager;
    let root = crate::models::root(&app)?;
    let folder = app
        .path()
        .download_dir()
        .map_err(|_| "Папка загрузок недоступна")?;
    tauri::async_runtime::spawn_blocking(move || export_csv(&root, &folder, &ids, &revision))
        .await
        .map_err(|_| DB)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_and_change_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let action = |a, rev: &str| run(dir.path(), a, rev);
        let start = action(Action::List, "").unwrap();
        let csv="surface,canonical,language,scope,meeting_id,kind\nGrafana,Grafana,ru,global,,hint\nграфану,Grafana,ru,global,,replacement\nГрафану,Other,ru,global,,replacement\nword,x,ru,meeting,missing,hint".into();
        let page = action(Action::Import { csv }, &start.revision).unwrap();
        assert_eq!((page.added, page.skipped), (2, 2));
        let ids: Vec<_> = page.entries.iter().map(|t| t.id.clone()).collect();
        let file = export_csv(dir.path(), dir.path(), &ids, &page.revision).unwrap();
        let (terms, skipped) =
            glossary::parse_csv(&std::fs::read_to_string(dir.path().join(file)).unwrap()).unwrap();
        assert_eq!((terms.len(), skipped), (2, 0));
        assert_eq!(
            terms
                .iter()
                .filter(|t| t.kind == GlossaryKind::Hint)
                .count(),
            1
        );
        let mut entry = page
            .entries
            .iter()
            .find(|e| !e.replacement)
            .unwrap()
            .clone();
        let id = entry.id.clone();
        assert!(action(Action::Delete { id: id.clone() }, &start.revision).is_err());
        entry.surface = "графану".into();
        assert!(action(
            Action::Save {
                entry: entry.clone()
            },
            &page.revision
        )
        .is_err());
        entry.surface = "графане".into();
        let next = action(Action::Save { entry }, &page.revision).unwrap();
        assert_eq!(next.entries.len(), 2);
        assert_eq!(
            action(Action::Delete { id }, &next.revision)
                .unwrap()
                .entries
                .len(),
            1
        );
    }
}
