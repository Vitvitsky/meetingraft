pub(crate) mod training;
use super::*;
use meetingraft_bench::{dataset, wav};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

const STALE: &str = "Выборка изменилась. Обновите список и повторите выбор.";
const OUTPUT: &str =
    "Не удалось записать датасет. Проверьте свободное место и доступ к папке экспорта.";
const INCOMPLETE: &str = "Не удалось прочитать фрагмент целиком. Проверьте исходную запись.";
const STOP: &str = "Экспорт отменён.";

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Item {
    id: String,
    reference: Reference,
}
#[derive(Serialize)]
pub(crate) struct Collection {
    items: Vec<Item>,
    unavailable: usize,
    folder: String,
    has_exports: bool,
}

fn library(root: &Path) -> Result<(LibrarySnapshot, Vec<String>), String> {
    let db = LibrarySnapshot::open(root).map_err(|_| AUDIO)?;
    let ids = db
        .meetings()
        .map_err(|_| AUDIO)?
        .into_iter()
        .filter(|m| m.ended_at_ms.is_some() && m.audio_deleted_at_ms.is_none())
        .map(|m| m.id)
        .collect();
    Ok((db, ids))
}

fn list(root: &Path) -> Result<Collection, String> {
    let (db, ids) = library(root)?;
    let mut items = Vec::new();
    let mut unavailable = 0;
    for id in ids {
        if db.audio_channels(&id).map_err(|_| AUDIO)?.is_empty() {
            continue;
        }
        match load(root, &id) {
            Ok(refs) => items.extend(refs.into_iter().filter(|r| r.mark.is_none()).map(
                |reference| Item {
                    id: id.clone(),
                    reference,
                },
            )),
            Err(_) => unavailable += 1,
        }
    }
    Ok(Collection {
        items,
        unavailable,
        has_exports: root.join("exports").is_dir() && !root.join("exports").is_symlink(),
        folder: root.join("exports").display().to_string(),
    })
}

#[tauri::command]
pub(crate) async fn dataset_list(app: tauri::AppHandle) -> Result<Collection, String> {
    let root = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || list(&root))
        .await
        .map_err(|_| AUDIO)?
}

fn replace(root: &Path, item: Item, text: String, training: bool) -> Result<Reference, String> {
    let _guard = crate::editor::lock(root)?;
    let text = text.trim();
    if !valid(text) {
        return Err("Введите слова эталона (до 8192 байт).".into());
    }
    let mut refs = load(root, &item.id)?;
    let r = refs
        .iter_mut()
        .find(|r| r.mark.is_none() && **r == item.reference)
        .ok_or(STALE)?;
    r.text = text.into();
    r.training = training;
    let result = r.clone();
    store(root, &item.id, &refs)?;
    Ok(result)
}

#[tauri::command]
pub(crate) fn dataset_update(
    app: tauri::AppHandle,
    item: Item,
    text: String,
    training: bool,
) -> Result<Reference, String> {
    replace(&crate::models::root(&app)?, item, text, training)
}

fn audio(db: &LibrarySnapshot, item: &Item) -> Result<storage::PcmFragment, String> {
    let r = &item.reference;
    let pcm = db
        .audio_range(
            &item.id,
            AudioChannel::from_code(&r.channel),
            r.start,
            r.end,
        )
        .map_err(|_| INCOMPLETE)?;
    if pcm.sample_rate != RATE || pcm.pcm.len() as u64 != (r.end - r.start) * u64::from(RATE) / 1000
    {
        return Err(INCOMPLETE.into());
    }
    Ok(pcm)
}

#[tauri::command]
pub(crate) async fn dataset_audio(
    app: tauri::AppHandle,
    item: Item,
) -> Result<tauri::ipc::Response, String> {
    let root = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        if !load(&root, &item.id)?.contains(&item.reference) {
            return Err(STALE.into());
        }
        let db = LibrarySnapshot::open(&root).map_err(|_| AUDIO)?;
        Ok(tauri::ipc::Response::new(crate::editor::encode_pcm(audio(
            &db, &item,
        )?)))
    })
    .await
    .map_err(|_| AUDIO)?
}

#[derive(Default)]
pub(crate) struct Export {
    pub(crate) running: AtomicBool,
    cancel: AtomicBool,
    done: AtomicUsize,
}
struct Reset<'a>(&'a Export);
impl Drop for Reset<'_> {
    fn drop(&mut self) {
        self.0.running.store(false, SeqCst);
    }
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    key: String,
    count: usize,
    duration_ms: u64,
}

fn check(job: &Export) -> Result<(), String> {
    if job.cancel.load(SeqCst) {
        return Err(STOP.into());
    }
    Ok(())
}

fn validate(
    root: &Path,
    items: &[Item],
    check: impl Fn() -> Result<(), String>,
) -> Result<LibrarySnapshot, String> {
    let (db, ids) = library(root)?;
    let available: HashSet<_> = ids.into_iter().collect();
    let mut groups = HashMap::new();
    let mut seen = HashSet::new();
    // Не доверяем снимку из окна: после просмотра отметку могли снять.
    for item in items {
        check()?;
        let r = &item.reference;
        if !r.training
            || !available.contains(&item.id)
            || !seen.insert((&item.id, &r.channel, r.start, r.end))
        {
            return Err(STALE.into());
        }
        let refs = match groups.entry(&item.id) {
            std::collections::hash_map::Entry::Vacant(e) => e.insert(load(root, &item.id)?),
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        };
        if !refs.contains(r) {
            return Err(STALE.into());
        }
    }
    Ok(db)
}
fn export(root: &Path, items: &[Item], job: &Export) -> Result<Receipt, String> {
    let _guard = crate::editor::lock(root)?;
    if items.is_empty() {
        return Err("Выберите хотя бы одну реплику.".into());
    }
    let db = validate(root, items, || check(job))?;
    let folder = root.join("exports");
    if folder.is_symlink() {
        return Err(OUTPUT.into());
    }
    fs::create_dir_all(&folder).map_err(|_| OUTPUT)?;
    let tmp = tempfile::Builder::new()
        .prefix(".partial-")
        .tempdir_in(&folder)
        .map_err(|_| OUTPUT)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700)).map_err(|_| OUTPUT)?;
    }
    fs::create_dir(tmp.path().join("clips")).map_err(|_| OUTPUT)?;
    let mut report = dataset::Report {
        clips: vec![],
        left_skipped: 0,
        left_unchecked: 0,
        total_ms: 0,
    };
    for (i, item) in items.iter().enumerate() {
        check(job)?;
        let pcm = audio(&db, item)?;
        let audio_filepath = format!("clips/{:06}.wav", i + 1);
        wav::write(&tmp.path().join(&audio_filepath), &pcm.pcm, RATE).map_err(|_| OUTPUT)?;
        report.total_ms += item.reference.end - item.reference.start;
        report.clips.push(dataset::Clip {
            audio_filepath,
            text: item.reference.text.clone(),
            duration: pcm.pcm.len() as f64 / f64::from(RATE),
        });
        job.done.store(i + 1, SeqCst);
    }
    fs::write(
        tmp.path().join(dataset::MANIFEST),
        dataset::manifest_text(&report),
    )
    .map_err(|_| OUTPUT)?;
    check(job)?;
    let key = Uuid::new_v4().to_string();
    fs::rename(tmp.path(), folder.join(&key)).map_err(|_| OUTPUT)?;
    Ok(Receipt {
        key,
        count: items.len(),
        duration_ms: report.total_ms,
    })
}

#[tauri::command]
pub(crate) async fn dataset_export(
    app: tauri::AppHandle,
    items: Vec<Item>,
) -> Result<Receipt, String> {
    let root = crate::models::root(&app)?;
    let job = app.state::<Arc<Export>>().inner().clone();
    if job.running.swap(true, SeqCst) {
        return Err("Уже идёт экспорт.".into());
    }
    job.done.store(0, SeqCst);
    job.cancel.store(false, SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let _reset = Reset(&job);
        export(&root, &items, &job)
    })
    .await
    .map_err(|_| OUTPUT)?
}

#[tauri::command]
pub(crate) fn dataset_progress(job: tauri::State<'_, Arc<Export>>, cancel: bool) -> usize {
    if cancel {
        job.cancel.store(true, SeqCst);
    }
    job.done.load(SeqCst)
}

#[tauri::command]
pub(crate) fn dataset_reveal(app: tauri::AppHandle, key: Option<String>) -> Result<(), String> {
    let folder = crate::models::root(&app)?.join("exports");
    if folder.is_symlink() || !folder.is_dir() {
        return Err("Папка экспорта недоступна.".into());
    }
    let dir = if let Some(key) = key {
        let dir = folder.join(Uuid::parse_str(&key).map_err(|_| OUTPUT)?.to_string());
        if dir.is_symlink() || !dir.join(dataset::MANIFEST).is_file() {
            return Err("Папка экспорта недоступна.".into());
        }
        dir
    } else {
        folder
    };
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map_err(|_| "Не удалось открыть папку.")?;
    Ok(())
}

#[cfg(test)]
pub(super) fn check_fixture(root: &Path, text: &str) {
    let chosen = list(root)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| i.reference.training)
        .collect::<Vec<_>>();
    assert_eq!(chosen.len(), 1);
    let receipt = export(root, &chosen, &Export::default()).unwrap();
    let dir = root.join("exports").join(receipt.key);
    let manifest = fs::read_to_string(dir.join(dataset::MANIFEST)).unwrap();
    let line: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(line["text"], text);
    let wave = wav::read(&dir.join(line["audio_filepath"].as_str().unwrap())).unwrap();
    let db = LibrarySnapshot::open(root).unwrap();
    assert!(wave.pcm == audio(&db, &chosen[0]).unwrap().pcm);
    assert_eq!(wave.sample_rate, RATE);
    println!(
        "Проверен экспорт WAV и эталона, длительность {} мс",
        receipt.duration_ms
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage::AudioManifestStore;
    fn fixture(root: &Path) -> Vec<Item> {
        let mut db = AudioManifestStore::open(root).unwrap();
        let mut items = vec![];
        for (id, n) in [("alpha", 0), ("beta", 1)] {
            db.begin_session(id, 100 + n, "Закрытая встреча").unwrap();
            let mut refs = vec![];
            for (ch, base) in [(AudioChannel::Mic, 0), (AudioChannel::System, 2000)] {
                let bytes = (0..16000)
                    .flat_map(|x| (x + base + n as i16 * 5000).to_le_bytes())
                    .collect::<Vec<_>>();
                db.append_chunk(ch, &bytes, RATE, 0).unwrap();
                let reference = Reference {
                    mark: None,
                    channel: ch.code().into(),
                    start: 100,
                    end: 550,
                    text: format!("Тест «LLM»\n{}", items.len()),
                    training: items.len() != 1,
                };
                refs.push(reference.clone());
                items.push(Item {
                    id: id.into(),
                    reference,
                });
            }
            db.end_session(1200 + n).unwrap();
            fs::create_dir_all(directory(root, id).unwrap()).unwrap();
            store(root, id, &refs).unwrap();
        }
        items
    }
    #[test]
    fn marks_never_enter_dataset_or_revive_stale_training_items() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let rows = fixture(root);
        let id = &rows[0].id;
        let mut refs = load(root, id).unwrap();
        refs[0].mark = Some(Mark::Noise);
        refs[0].text.clear();
        refs[0].training = false;
        store(root, id, &refs).unwrap();
        let listed = list(root).unwrap();
        assert_eq!(listed.items.len(), rows.len() - 1);
        assert!(listed.items.iter().all(|i| i.reference.mark.is_none()));
        assert!(export(root, &rows[..1], &Export::default()).is_err());
        let mark = Item {
            id: id.clone(),
            reference: refs[0].clone(),
        };
        assert!(replace(root, mark, "тест".into(), true).is_err());
        assert!(!root.join("exports").exists());
    }
    #[test]
    fn exact_audio_and_minimal_manifest_across_meetings() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let rows = fixture(root);
        assert_eq!(list(root).unwrap().items.len(), 4);
        let batch = [rows[3].clone(), rows[0].clone()];
        let save = || export(root, &batch, &Export::default()).unwrap();
        let first = save();
        let second = save();
        assert_ne!(first.key, second.key);
        assert_eq!(first.duration_ms, 900);
        let dir = root.join("exports").join(first.key);
        let raw = fs::read_to_string(dir.join(dataset::MANIFEST)).unwrap();
        assert_eq!(raw.lines().count(), 2);
        assert_eq!(fs::read_dir(dir.join("clips")).unwrap().count(), 2);
        for (i, line) in raw.lines().enumerate() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(row.as_object().unwrap().len(), 3);
            assert_eq!(row["text"], batch[i].reference.text);
            assert_eq!(row["duration"], 0.45);
            assert_eq!(row["audio_filepath"], format!("clips/{:06}.wav", i + 1));
            let wave = wav::read(&dir.join(row["audio_filepath"].as_str().unwrap())).unwrap();
            assert_eq!(wave.sample_rate, 16000);
            let start = if i == 0 { 8600 } else { 1600 };
            assert!(wave.pcm.into_iter().eq(start..start + 7200));
        }
    }

    #[test]
    fn reject_empty_duplicate_stale_unmarked_and_cancelled() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let rows = fixture(root);
        let job = Export::default();
        let reject = |batch: &[Item]| assert!(export(root, batch, &job).is_err());
        reject(&[]);
        reject(&[rows[0].clone(), rows[0].clone()]);
        reject(&rows[1..2]);
        let mut fake = rows[1].clone();
        fake.reference.training = true;
        reject(&[fake]);
        let old = rows[0].clone();
        let updated = replace(root, old.clone(), "Правка".into(), false).unwrap();
        assert!(!updated.training);
        assert_eq!(
            list(root)
                .unwrap()
                .items
                .iter()
                .filter(|i| i.reference.training)
                .count(),
            2
        );
        assert!(replace(root, old.clone(), "Конфликт".into(), true).is_err());
        reject(&[old]);
        job.cancel.store(true, SeqCst);
        reject(&rows[2..]);
        assert!(!root.join("exports").exists());
    }
    #[test]
    fn partial_audio_rolls_back_whole_batch() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut rows = fixture(root);
        rows[3].reference.end = 1100;
        store(root, "beta", &[rows[3].reference.clone()]).unwrap();
        let job = Export::default();
        assert_eq!(
            export(root, &[rows[0].clone(), rows[3].clone()], &job)
                .err()
                .unwrap(),
            INCOMPLETE
        );
        assert_eq!(job.done.load(SeqCst), 1);
        assert_eq!(fs::read_dir(root.join("exports")).unwrap().count(), 0);
    }
}
