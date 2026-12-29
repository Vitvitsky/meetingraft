pub(crate) mod dataset;
use super::*;
use meetingraft_bench::wer::{normalize, wer, WerReport};

const INVALID: &str = "Не удалось прочитать эталоны встречи. Файл оставлен без изменений.";
const CONFLICT: &str = "Эталон изменился. Откройте сравнение заново.";

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(crate) struct Reference {
    channel: String,
    start: u64,
    end: u64,
    text: String,
    training: bool,
}

impl Reference {
    fn matches(&self, row: &Row) -> bool {
        self.channel == row.channel && self.start == row.start && self.end == row.end
    }
}

fn valid(text: &str) -> bool {
    text.len() <= 8192 && !normalize(text).is_empty()
}

// Один набор на встречу. Ключ не зависит от модели, порядка строк и номера прогона.
fn file(root: &Path, id: &str) -> Result<PathBuf, String> {
    Ok(directory(root, id)?.join("references-v1.data"))
}

pub(super) fn load(root: &Path, id: &str) -> Result<Vec<Reference>, String> {
    let path = file(root, id)?;
    if path.is_symlink() {
        return Err(INVALID.into());
    }
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(INVALID.into()),
    };
    let refs: Vec<Reference> = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    let mut keys = std::collections::HashSet::new();
    for r in &refs {
        if !matches!(r.channel.as_str(), "mic" | "system")
            || !(1..=30000).contains(&r.end.saturating_sub(r.start))
            || !valid(&r.text)
            || !keys.insert((&r.channel, r.start, r.end))
        {
            return Err(INVALID.into());
        }
    }
    Ok(refs)
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Score {
    words: usize,
    substitutions: usize,
    insertions: usize,
    deletions: usize,
    rate: f32,
}

impl Score {
    fn add(&mut self, r: &WerReport) {
        self.words += r.reference_words;
        self.substitutions += r.substitutions;
        self.insertions += r.insertions;
        self.deletions += r.deletions;
        self.rate =
            (self.substitutions + self.insertions + self.deletions) as f32 / self.words as f32;
    }
}

#[derive(Serialize)]
struct Checked {
    reference: Reference,
    scores: Vec<Score>,
}

#[derive(Serialize)]
pub(crate) struct Review {
    #[serde(flatten)]
    run: Run,
    checked: Vec<Option<Checked>>,
    totals: Option<Vec<Score>>,
}

fn review(run: Run, refs: &[Reference]) -> Review {
    let by_range: std::collections::HashMap<_, _> = refs
        .iter()
        .map(|r| ((r.channel.as_str(), r.start, r.end), r))
        .collect();
    let mut totals = vec![Score::default(); run.models.len()];
    let checked = run
        .rows
        .iter()
        .map(|row| {
            let reference = *by_range.get(&(row.channel.as_str(), row.start, row.end))?;
            let scores = row
                .texts
                .iter()
                .zip(&mut totals)
                .map(|(text, total)| {
                    let report = wer(&reference.text, text);
                    total.add(&report);
                    let mut score = Score::default();
                    score.add(&report);
                    score
                })
                .collect();
            Some(Checked {
                reference: reference.clone(),
                scores,
            })
        })
        .collect();
    let totals = (totals[0].words > 0).then_some(totals);
    Review {
        run,
        checked,
        totals,
    }
}

#[tauri::command]
pub(crate) async fn lab_run(
    app: tauri::AppHandle,
    id: String,
    run: String,
) -> Result<Review, String> {
    let root = super::super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(review(read(&root, &id, &run)?, &load(&root, &id)?))
    })
    .await
    .map_err(|_| FILE)?
}

#[derive(Deserialize)]
pub(crate) struct Edit {
    run: String,
    index: usize,
    previous: Option<Reference>,
    text: Option<String>,
    training: bool,
}

fn store(root: &Path, id: &str, refs: &[Reference]) -> Result<(), String> {
    let path = file(root, id)?;
    let mut tmp = tempfile::NamedTempFile::new_in(directory(root, id)?).map_err(|_| SAVE)?;
    serde_json::to_writer(&mut tmp, refs).map_err(|_| SAVE)?;
    tmp.as_file().sync_all().map_err(|_| SAVE)?;
    tmp.persist(path).map_err(|_| SAVE)?;
    Ok(())
}

fn edit(root: &Path, id: &str, edit: Edit) -> Result<Review, String> {
    let guard = super::super::editor::lock(root)?;
    let run = read(root, id, &edit.run)?;
    let row = run.rows.get(edit.index).ok_or(FILE)?;
    let mut refs = load(root, id)?;
    if refs.iter().find(|r| r.matches(row)) != edit.previous.as_ref() {
        return Err(CONFLICT.into());
    }
    refs.retain(|r| !r.matches(row));
    if let Some(text) = edit.text {
        let text = text.trim();
        if !valid(text) {
            return Err("Введите слова эталона (до 8192 байт).".into());
        }
        let audio = LibrarySnapshot::open(root)
            .map_err(|_| AUDIO)?
            .audio_range(
                id,
                AudioChannel::from_code(&row.channel),
                row.start,
                row.end,
            )
            .map_err(|_| AUDIO)?;
        if audio.sample_rate != RATE || audio.pcm.is_empty() {
            return Err(AUDIO.into());
        }
        refs.push(Reference {
            channel: row.channel.clone(),
            start: row.start,
            end: row.end,
            text: text.into(),
            training: edit.training,
        });
        refs.sort_by_key(|r| r.start);
    }
    store(root, id, &refs)?;
    drop(guard);
    Ok(review(run, &refs))
}

#[tauri::command]
pub(crate) async fn lab_reference(
    app: tauri::AppHandle,
    id: String,
    change: Edit,
) -> Result<Review, String> {
    let root = super::super::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || edit(&root, &id, change))
        .await
        .map_err(|_| SAVE)?
}

// Очистка доступна даже после удаления всех прогонов.
#[tauri::command]
pub(crate) fn lab_forget(
    app: tauri::AppHandle,
    id: String,
    reference: Reference,
) -> Result<(), String> {
    let root = super::super::models::root(&app)?;
    let _guard = super::super::editor::lock(&root)?;
    let mut refs = load(&root, &id)?;
    let index = refs.iter().position(|r| *r == reference).ok_or(CONFLICT)?;
    refs.remove(index);
    store(&root, &id, &refs)
}

#[cfg(test)]
pub(super) fn check_fixture(root: &Path, run: &Run) {
    assert_eq!(run.rows.len(), 2);
    let text = "Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.";
    for index in 0..2 {
        let data = edit(
            root,
            &run.meeting,
            Edit {
                run: run.id.clone(),
                index,
                previous: None,
                text: Some(text.into()),
                training: index == 0,
            },
        )
        .unwrap();
        let json = serde_json::to_value(&data).unwrap();
        assert_eq!(json["checked"][index]["reference"]["training"], index == 0);
        assert_eq!(json["id"], run.id);
        let totals = data.totals.unwrap();
        assert_eq!(totals.len(), run.models.len());
        for (i, s) in totals.iter().enumerate() {
            assert_eq!(s.words, normalize(text).len() * (index + 1));
            if index == 1 {
                println!(
                    "{} · WER {:.2}% · {} слов",
                    run.models[i],
                    s.rate * 100.0,
                    s.words
                );
            }
        }
    }
    assert_eq!(
        load(root, &run.meeting)
            .unwrap()
            .iter()
            .filter(|r| r.training)
            .count(),
        1
    );
    dataset::check_fixture(root, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage::AudioManifestStore;

    fn fixture(root: &Path) -> Run {
        let mut db = AudioManifestStore::open(root).unwrap();
        db.begin_session("demo", 100, "Тест").unwrap();
        for ch in [AudioChannel::Mic, AudioChannel::System] {
            db.append_chunk(ch, &vec![1; 32000], RATE, 0).unwrap();
        }
        db.end_session(1100).unwrap();
        let run = Run {
            block_reader: true,
            id: Uuid::new_v4().to_string(),
            meeting: "demo".into(),
            created: 1,
            language: "ru".into(),
            models: vec!["base".into(), "small".into()],
            elapsed: vec![1, 2],
            timings: vec![],
            preview: true,
            rows: vec![
                Row {
                    channel: "mic".into(),
                    start: 0,
                    end: 1000,
                    texts: vec!["ЕЖ!".into(), "ёж и кот".into()],
                    choice: Some(1),
                },
                Row {
                    channel: "system".into(),
                    start: 0,
                    end: 1000,
                    texts: vec!["мы проверили код".into(), "мы".into()],
                    choice: None,
                },
            ],
        };
        write(root, &run).unwrap();
        run
    }
    #[test]
    fn weighted_by_words_normalized_and_reused_only_for_exact_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut run = fixture(root);
        let change = |index, text: &str| Edit {
            run: run.id.clone(),
            index,
            previous: None,
            text: Some(text.into()),
            training: index == 0,
        };
        assert!(review(read(root, "demo", &run.id).unwrap(), &[])
            .totals
            .is_none());
        assert!(edit(root, "demo", change(0, " ... ")).is_err());
        let first = edit(root, "demo", change(0, "Ёж")).unwrap();
        assert!(first.checked[1].is_none());
        let scores = first.totals.unwrap();
        assert_eq!(scores[0].rate, 0.0);
        assert_eq!(scores[1].rate, 2.0);
        assert_eq!(scores[1].insertions, 2);
        let both = edit(root, "demo", change(1, "Мы проверили API")).unwrap();
        let totals = both.totals.unwrap();
        assert_eq!(totals[0].rate, 0.25);
        assert_eq!(totals[0].substitutions, 1);
        assert_eq!(totals[1].deletions, 2);
        assert_eq!(totals[1].rate, 1.0);
        let refs = load(root, "demo").unwrap();
        assert_eq!(refs.iter().filter(|r| r.training).count(), 1);
        run.id = Uuid::new_v4().to_string();
        run.rows.reverse();
        run.rows[0].end = 999;
        let next = review(run, &refs);
        assert!(next.checked[0].is_none());
        assert_eq!(next.checked[1].as_ref().unwrap().reference.text, "Ёж");
    }

    #[test]
    fn revision_conflicts_removal_and_corruption() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let run = fixture(root);
        let change = |previous, text: Option<&str>, training| Edit {
            run: run.id.clone(),
            index: 0,
            previous,
            text: text.map(str::to_owned),
            training,
        };
        edit(root, "demo", change(None, Some("Тест"), true)).unwrap();
        assert!(edit(root, "demo", change(None, Some("Потеря"), false)).is_err());
        let prev = || load(root, "demo").unwrap().pop();
        edit(root, "demo", change(prev(), Some("Другой"), false)).unwrap();
        assert_eq!(load(root, "demo").unwrap().len(), 1);
        assert!(!prev().unwrap().training);
        assert!(edit(root, "demo", change(prev(), None, false))
            .unwrap()
            .totals
            .is_none());
        assert!(load(root, "demo").unwrap().is_empty());
        assert_eq!(read(root, "demo", &run.id).unwrap().rows[0].choice, Some(1));
        fs::write(file(root, "demo").unwrap(), b"{").unwrap();
        assert!(edit(root, "demo", change(None, Some("Потеря"), true)).is_err());
        assert_eq!(fs::read(file(root, "demo").unwrap()).unwrap(), b"{");
    }
}
