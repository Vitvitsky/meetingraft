//! Сопоставление сохранённых итогов и поиск реплик только в их исходной версии.
use super::{load, snapshot, Editor, READ};
use domain::{body_fingerprint, Artifact, ArtifactKind};
use serde::Serialize;
use std::collections::BTreeSet;
use storage::LibrarySnapshot;

const INVALID: &str = "Выберите итоги разных версий этой встречи.";
const STALE: &str = "Исходная расшифровка изменилась или удалена. Ссылки на реплики недоступны.";

fn brief<'a>(items: &'a [Artifact], key: &str) -> Result<(&'a Artifact, u32), String> {
    let a = items
        .iter()
        .find(|a| {
            a.id == key && a.kind == ArtifactKind::Brief && !a.body_markdown.trim().is_empty()
        })
        .ok_or(INVALID)?;
    Ok((a, a.source_version.ok_or(INVALID)?))
}

fn words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(|w| w.to_lowercase().replace('ё', "е"))
        .filter(|w| {
            !matches!(
                w.as_str(),
                "что"
                    | "как"
                    | "для"
                    | "это"
                    | "или"
                    | "при"
                    | "его"
                    | "она"
                    | "они"
                    | "уже"
                    | "нет"
                    | "так"
                    | "нужно"
                    | "был"
                    | "была"
                    | "есть"
                    | "после"
                    | "еще"
                    | "там"
                    | "вот"
                    | "сегодня"
            )
        })
        .collect()
}

struct Line<'a> {
    number: usize,
    text: &'a str,
    heading: bool,
    section: std::rc::Rc<str>,
    tokens: BTreeSet<String>,
}

fn lines(body: &str) -> Vec<Line<'_>> {
    let mut section = std::rc::Rc::<str>::from("");
    body.lines()
        .enumerate()
        .filter_map(|(number, s)| {
            let text = s.trim();
            if text.is_empty() {
                return None;
            }
            let heading = text.starts_with('#') || text.starts_with("**") && text.ends_with("**");
            if heading {
                section = text
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
                    .into()
            }
            Some(Line {
                number,
                text,
                heading,
                section: section.clone(),
                tokens: words(text),
            })
        })
        .collect()
}

#[derive(Serialize)]
pub(crate) struct Cell {
    line: usize,
    text: String,
    heading: bool,
    highlights: Vec<usize>,
}
#[derive(Serialize)]
pub(crate) struct Pair {
    before: Option<Cell>,
    after: Option<Cell>,
    changed: bool,
}

fn pair(left: Option<&Line>, right: Option<&Line>) -> Pair {
    let a = left.map_or("", |l| l.text);
    let b = right.map_or("", |l| l.text);
    let mut marks = [vec![], vec![]];

    let tokens = [
        a.split_whitespace().collect::<Vec<_>>(),
        b.split_whitespace().collect(),
    ];
    if tokens[0] != tokens[1] {
        // Общие маркеры списка и заголовки не считаем удалением и вставкой.
        let prefix = tokens[0]
            .iter()
            .zip(&tokens[1])
            .take_while(|(x, y)| x == y)
            .count();
        let mut pos = [prefix, prefix];
        for span in postcall::diff_words(
            &tokens[0][prefix..].join(" "),
            &tokens[1][prefix..].join(" "),
        ) {
            use postcall::DiffOp::*;
            for _ in span.text.split_whitespace() {
                // Сохраняем исходную пунктуацию и регистр обеих сторон.
                let differs = span.op != Equal || tokens[0].get(pos[0]) != tokens[1].get(pos[1]);
                for i in 0..2 {
                    if matches!((i, span.op), (0, Added) | (1, Removed)) {
                        continue;
                    }
                    if differs {
                        marks[i].push(pos[i])
                    }
                    pos[i] += 1;
                }
            }
        }
    }
    let cell = |l: &Line, highlights| Cell {
        line: l.number,
        text: l.text.to_string(),
        heading: l.heading,
        highlights,
    };
    let [old, new] = marks;
    Pair {
        changed: tokens[0] != tokens[1],
        before: left.map(|l| cell(l, old)),
        after: right.map(|l| cell(l, new)),
    }
}

// Максимальная суммарная близость без перестановки строк. Вставки не сдвигают соседние пункты.
fn align(a: &str, b: &str) -> Result<Vec<Pair>, String> {
    let (a, b) = (lines(a), lines(b));
    let n = a.len();
    let m = b.len();
    if n.saturating_mul(m) > 1_000_000 {
        return Err("Слишком много пунктов для сравнения.".into());
    }
    let mut scores = vec![0u32; (n + 1) * (m + 1)];
    let mut steps = vec![0u8; n * m];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let (x, y) = (&a[i], &b[j]);
            let k = i * (m + 1) + j;
            let skip = scores[k + m + 1];
            let insert = scores[k + 1];
            let weight = if x.heading != y.heading || x.section != y.section {
                0
            } else if x.text == y.text {
                200
            } else if x.heading {
                150
            } else {
                200 * x.tokens.intersection(&y.tokens).count()
                    / (x.tokens.len() + y.tokens.len()).max(1)
            };
            let together = weight as u32 + scores[k + m + 2];
            if weight >= 20 && together >= skip.max(insert) {
                scores[k] = together;
                steps[i * m + j] = 3;
            } else {
                scores[k] = skip.max(insert);
                steps[i * m + j] = if skip >= insert { 1 } else { 2 };
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut output = vec![];
    while i < n || j < m {
        let step = if i == n {
            2
        } else if j == m {
            1
        } else {
            steps[i * m + j]
        };
        output.push(pair(
            if step != 2 { a.get(i) } else { None },
            if step != 1 { b.get(j) } else { None },
        ));
        i += usize::from(step != 2);
        j += usize::from(step != 1);
    }
    Ok(output)
}

fn compare(db: &LibrarySnapshot, id: &str, before: &str, after: &str) -> Result<Vec<Pair>, String> {
    let items = db.artifacts(id).map_err(|_| READ)?;
    let (a, v) = brief(&items, before)?;
    let (b, w) = brief(&items, after)?;
    if v >= w {
        return Err(INVALID.into());
    }
    align(&a.body_markdown, &b.body_markdown)
}

#[tauri::command]
pub(crate) async fn summary_compare(
    app: tauri::AppHandle,
    id: String,
    before: String,
    after: String,
) -> Result<Vec<Pair>, String> {
    let root = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || compare(&snapshot(&root)?, &id, &before, &after))
        .await
        .map_err(|_| READ)?
}

#[derive(Serialize)]
pub(crate) struct Sources {
    editor: Editor,
    references: Vec<u32>,
    matches: Vec<u32>,
}

fn sources(db: &LibrarySnapshot, id: &str, key: &str, line: usize) -> Result<Sources, String> {
    let items = db.artifacts(id).map_err(|_| READ)?;
    let (a, v) = brief(&items, key)?;
    let text = a.body_markdown.lines().nth(line).ok_or(INVALID)?.trim();
    let editor = load(db, id, v)?;
    if a.source_fingerprint.as_deref() != Some(&body_fingerprint(&editor.body)) {
        return Err(STALE.into());
    }
    let starts = editor.rows.iter().map(|r| (r.index, r.start)).collect();
    let (references, _) = crate::summaries::evidence::references(text, &starts)?;
    if !references.is_empty() {
        return Ok(Sources {
            editor,
            references,
            matches: vec![],
        });
    }
    let query = words(text);
    let mut ranked: Vec<_> = editor
        .rows
        .iter()
        .filter_map(|r| {
            let tokens = words(&r.text);
            let score = query
                .intersection(&tokens)
                .map(|w| if w.is_ascii() { 3 } else { 1 })
                .sum::<usize>();
            (score > 0).then_some((std::cmp::Reverse(score), r.index))
        })
        .collect();
    ranked.sort();
    Ok(Sources {
        editor,
        references,
        matches: ranked.into_iter().map(|(_, i)| i).collect(),
    })
}

#[tauri::command]
pub(crate) async fn summary_sources(
    app: tauri::AppHandle,
    id: String,
    artifact: String,
    line: usize,
) -> Result<Sources, String> {
    let root = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || sources(&snapshot(&root)?, &id, &artifact, line))
        .await
        .map_err(|_| READ)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{AudioChannel, FinalSegment, FinalTranscript, SpeakerSource};
    use storage::AudioManifestStore;

    #[test]
    fn inserted_points_preserve_alignment_and_spelling() {
        let result = align(
            "## План\n- Проверить запуск.\n- Итог\n- Итог",
            "## План\n- Добавить данные\n- Проверить запуск Airflow.\n- Итог",
        )
        .unwrap();
        assert_eq!(result.len(), 5);
        assert!(!result[0].changed);
        assert!(result[1].before.is_none());
        assert_eq!(result[2].before.as_ref().unwrap().highlights, [2]);
        assert_eq!(result[2].after.as_ref().unwrap().highlights, [2, 3]);
        assert!(result[4].after.is_none());
        let moved = align("## Планы\nТест\n## Решения", "## Планы\n## Решения\nТест").unwrap();
        assert_eq!(moved.iter().filter(|p| p.changed).count(), 2);
        assert!(!align("раз   два", "раз два").unwrap()[0].changed);
        assert!(align(&"a\n".repeat(1001), &"b\n".repeat(1001)).is_err());
    }

    #[test]
    fn references_require_matching_version_time_and_fingerprint() {
        let root = tempfile::tempdir().unwrap();
        let mut store = AudioManifestStore::open(root.path()).unwrap();
        store.begin_session("a", 1, "тест").unwrap();
        store.end_session(2000).unwrap();
        for version in [1, 2] {
            let text = format!("Airflow {version}");
            store
                .upsert_final_transcript(&FinalTranscript {
                    meeting_id: "a".into(),
                    version,
                    created_at_ms: 30,
                    body_markdown: text.clone(),
                })
                .unwrap();
            store
                .replace_final_segments(
                    "a",
                    version,
                    &[FinalSegment {
                        index: 0,
                        start_ms: 0,
                        end_ms: 900,
                        channel: AudioChannel::System,
                        speaker_id: String::new(),
                        speaker_source: SpeakerSource::None,
                        text: text.clone(),
                        text_edited: false,
                        original_text: String::new(),
                    }],
                )
                .unwrap();
            let mut a=Artifact{id:version.to_string(),meeting_id:"a".into(),kind:ArtifactKind::Brief,template_id:"builtin.daily".into(),body_markdown:"- [00:00 · #0] Планы — сверить\n- [00:01 · #0] Планы — сверить\nПроверить Airflow\nИное".into(),source_version:Some(version),source_fingerprint:Some(body_fingerprint(&text)),created_at_ms:40};
            store.insert_artifact(&a).unwrap();
            a.id = format!("old{version}");
            a.source_fingerprint = Some(body_fingerprint("старое"));
            store.insert_artifact(&a).unwrap();
            a.id = format!("letter{version}");
            a.kind = ArtifactKind::FollowUp;
            store.insert_artifact(&a).unwrap();
        }
        drop(store);
        let db = snapshot(root.path()).unwrap();
        assert!(compare(&db, "a", "1", "2")
            .unwrap()
            .iter()
            .all(|p| !p.changed));
        for (a, b) in [("1", "old1"), ("2", "1"), ("letter1", "2")] {
            assert!(compare(&db, "a", a, b).is_err())
        }
        assert!(sources(&db, "a", "old1", 0).is_err());
        assert!(sources(&db, "other", "1", 0).is_err());
        let result = sources(&db, "a", "1", 0).unwrap();
        assert_eq!(result.references, [0]);
        assert!(result.matches.is_empty());
        assert_eq!(result.editor.rows[0].text, "Airflow 1");
        assert!(!result.editor.rows[0].audio);
        assert!(sources(&db, "a", "2", 1).is_err());
        assert_eq!(sources(&db, "a", "2", 2).unwrap().matches, [0]);
        assert!(sources(&db, "a", "2", 3).unwrap().matches.is_empty());
    }

    #[test]
    #[ignore = "Явно выбранная пара локальных итогов. Только чтение, выводим счётчики и время."]
    fn saved_pair_audio() {
        let env = |name| std::env::var(name).unwrap();
        let db = snapshot(std::path::Path::new(&env("MEETINGRAFT_CHECK_ROOT"))).unwrap();
        let id = db
            .meetings()
            .unwrap()
            .into_iter()
            .find(|m| m.started_at_ms == env("CHECK_STARTED").parse::<u64>().unwrap())
            .unwrap()
            .id;
        let items = db.artifacts(&id).unwrap();
        let find = |k| {
            items
                .iter()
                .rev()
                .find(|a| {
                    a.kind == ArtifactKind::Brief
                        && a.source_version == Some(env(k).parse().unwrap())
                })
                .unwrap()
        };
        let a = find("CHECK_BEFORE");
        let b = find("CHECK_AFTER");
        let pairs = compare(&db, &id, &a.id, &b.id).unwrap();
        println!(
            "pairs {} changes {}",
            pairs.len(),
            pairs.iter().filter(|p| p.changed).count()
        );
        assert!(pairs.iter().any(|p| p.changed));
        for doc in [a, b] {
            let mut seen = BTreeSet::new();
            for term in env("CHECK_TERMS").split(',') {
                let line = doc
                    .body_markdown
                    .lines()
                    .position(|l| l.contains(term))
                    .unwrap();
                let src = sources(&db, &id, &doc.id, line).unwrap();
                let v = src.editor.version;
                assert_eq!(Some(v), doc.source_version);
                let mut found = 0;
                for r in src.editor.rows.iter().filter(|r| {
                    r.text.contains(term)
                        && (src.references.is_empty() || src.references.contains(&r.index))
                }) {
                    assert!(src.matches.contains(&r.index) || src.references.contains(&r.index));
                    assert!(r.audio);
                    let bytes = super::super::audio(&db, &id, v, r.index).unwrap();
                    assert!(bytes.len() > 4);
                    found += 1;
                    seen.insert(r.start);
                }
                assert!(found > 0);
            }
            println!("v{:?} verified {:?}", doc.source_version, seen);
        }
    }

    #[test]
    #[ignore = "Явно выбранная запись и итоги со ссылками. Без вывода текста."]
    fn checked_summary_audio() {
        let env = |name| std::env::var(name).unwrap();
        let db = snapshot(std::path::Path::new(&env("MEETINGRAFT_CHECK_ROOT"))).unwrap();
        let id = db
            .meetings()
            .unwrap()
            .into_iter()
            .find(|m| m.started_at_ms == env("CHECK_STARTED").parse::<u64>().unwrap())
            .unwrap()
            .id;
        let items = db.artifacts(&id).unwrap();
        let doc = items
            .iter()
            .rev()
            .find(|a| {
                a.kind == ArtifactKind::Brief
                    && a.source_version == Some(env("CHECK_VERSION").parse().unwrap())
            })
            .unwrap();
        let mut points = 0;
        let mut checked = BTreeSet::new();
        let mut mentions = BTreeSet::new();
        let terms = env("CHECK_TERMS").to_lowercase();
        for (line, text) in doc.body_markdown.lines().enumerate() {
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            let src = sources(&db, &id, &doc.id, line).unwrap();
            assert!(src.matches.is_empty() && !src.references.is_empty());
            points += 1;
            for index in &src.references {
                let r = src.editor.rows.iter().find(|r| r.index == *index).unwrap();
                assert!(r.audio);
                let bytes = super::super::audio(&db, &id, src.editor.version, *index).unwrap();
                assert!(bytes.len() > 4 && bytes[4..].iter().any(|b| *b != 0));
                checked.insert(*index);
                for term in terms.split(',') {
                    if text.to_lowercase().contains(term) && r.text.to_lowercase().contains(term) {
                        mentions.insert((term, r.start));
                    }
                }
            }
        }
        println!(
            "points {points} audio {} times {:?}",
            checked.len(),
            mentions.iter().map(|(_, ms)| ms).collect::<Vec<_>>()
        );
        assert!(points > 0);
        for term in terms.split(',') {
            assert!(mentions.iter().any(|(t, _)| *t == term))
        }
    }
}
