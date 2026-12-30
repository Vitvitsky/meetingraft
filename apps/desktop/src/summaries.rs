mod daily;
pub(crate) mod evidence;
use crate::models::root;
use domain::{body_fingerprint, Artifact, ArtifactKind};
use model_settings::Settings;
use postcall::{document_prompts, LlmClient, LlmError, OllamaNativeClient, OpenAiCompatLlmClient};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use storage::AudioManifestStore;
use uuid::Uuid;

const FILE: &str = "meeting-templates-v1.json";
const READ: &str = "Не удалось прочитать шаблоны";
const WRITE: &str = "Не удалось сохранить шаблоны";
const CHANGED: &str = "Расшифровка изменилась. Обновите встречу и создайте документ заново.";
const MODEL: &str = "Добавьте локальную модель в разделе «Модели».";
const DB: &str = "Не удалось открыть расшифровку";
static TEMPLATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Template {
    id: String,
    name: String,
    letter: bool,
    instructions: String,
}

fn builtin() -> Vec<Template> {
    [
        ("brief","Обычная встреча","До 200 слов. Разделы «Кратко», «Обсудили», «Решения», «Следующие шаги». В начале дай суть в двух предложениях."),
        ("daily","Daily","Два прохода по репликам каждого участника. Сохрани цитаты, планы, сделанное и блокеры с таймкодами."),
        ("one","1:1","Выдели темы разговора, обратную связь, договорённости и вопросы к следующей встрече."),
        ("project","Проектная встреча","Опиши статус, решения, риски, зависимости и задачи со сроками и ответственными, если они названы."),
        ("interview","Интервью","Сгруппируй вопросы и краткие ответы по темам. Отдельно укажи открытые вопросы и дальнейшие шаги. Избегай оценочных суждений."),
        ("lesson","Урок английского","Выдели темы урока, английские выражения с переводом, явные исправления преподавателя и домашнее задание. Не считай сбои распознавания ошибками ученика."),
        ("follow_up","Follow-up","До 150 слов. Поблагодари за встречу. Кратко перечисли подтверждённые решения, следующие шаги и открытые вопросы. Предложи уточнить договорённости."),
    ].into_iter().map(|(key,name,instructions)| Template{id:format!("builtin.{key}"),name:name.into(),letter:key=="follow_up",instructions:instructions.into()}).collect()
}

fn catalog(dir: &Path) -> Result<Vec<Template>, String> {
    let mut list = builtin();
    match fs::read(dir.join(FILE)) {
        Ok(data) => {
            let custom: Vec<Template> = serde_json::from_slice(&data).map_err(|_| READ)?;
            if custom.iter().any(|t| Uuid::parse_str(&t.id).is_err()) {
                return Err(READ.into());
            }
            list.extend(custom);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => return Err(READ.into()),
    }
    Ok(list)
}

fn change(dir: &Path, mut item: Template, remove: bool) -> Result<Vec<Template>, String> {
    let _guard = TEMPLATE_LOCK.lock().map_err(|_| WRITE)?;
    let mut list = catalog(dir)?;
    let offset = builtin().len();
    if item.id.starts_with("builtin.") {
        return Err("Встроенный шаблон можно только скопировать".into());
    }
    if item.id.is_empty() && !remove {
        item.id = Uuid::new_v4().to_string()
    } else if !list.iter().any(|t| t.id == item.id) {
        return Err("Шаблон уже удалён".into());
    }
    list.retain(|t| t.id != item.id);
    if !remove {
        item.name = item.name.trim().into();
        item.instructions = item.instructions.trim().into();
        if item.name.is_empty()
            || item.name.chars().count() > 80
            || item.name.chars().any(char::is_control)
            || item.instructions.is_empty()
            || item.instructions.chars().count() > 4000
        {
            return Err("Введите название до 80 символов и инструкции до 4000 символов".into());
        }
        if list
            .iter()
            .any(|t| t.name.to_lowercase() == item.name.to_lowercase())
        {
            return Err("Шаблон с таким названием уже есть".into());
        }
        list.push(item);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| WRITE)?;
    serde_json::to_writer(&mut tmp, &list[offset..]).map_err(|_| WRITE)?;
    tmp.persist(dir.join(FILE)).map_err(|_| WRITE)?;
    Ok(list)
}

#[tauri::command]
pub(crate) fn summary_templates(app: tauri::AppHandle) -> Result<Vec<Template>, String> {
    catalog(&root(&app)?)
}
#[tauri::command]
pub(crate) fn summary_template_change(
    app: tauri::AppHandle,
    item: Template,
    remove: bool,
) -> Result<Vec<Template>, String> {
    change(&root(&app)?, item, remove)
}

#[derive(Clone, Deserialize)]
pub(crate) struct Source {
    id: String,
    version: u32,
    fingerprint: String,
    template: String,
    #[serde(default)]
    selection: daily::Selection,
    #[serde(default)]
    request: String,
}

fn input(dir: &Path, s: &Source) -> Result<(Template, String), String> {
    let tpl = catalog(dir)?
        .into_iter()
        .find(|t| t.id == s.template)
        .ok_or("Выберите шаблон")?;
    let text = AudioManifestStore::open(dir)
        .map_err(|_| DB)?
        .get_final_transcript_version(&s.id, s.version)
        .map_err(|_| DB)?
        .ok_or(CHANGED)?
        .body_markdown;
    if text.trim().is_empty() || body_fingerprint(&text) != s.fingerprint {
        return Err(CHANGED.into());
    }
    Ok((tpl, text))
}

#[derive(Default)]
struct Job {
    calls: std::sync::atomic::AtomicUsize,
    cancelled: std::sync::atomic::AtomicBool,
}

type Jobs = std::collections::BTreeMap<String, std::sync::Weak<Job>>;
static JOBS: std::sync::Mutex<Jobs> = std::sync::Mutex::new(Jobs::new());

fn register(id: &str) -> Result<std::sync::Arc<Job>, String> {
    let mut jobs = JOBS.lock().map_err(|_| DB)?;
    jobs.retain(|_, job| job.strong_count() > 0);
    if jobs.contains_key(id) {
        return Err("Документ уже создаётся".into());
    }
    let job = std::sync::Arc::new(Job::default());
    jobs.insert(id.into(), std::sync::Arc::downgrade(&job));
    Ok(job)
}

#[tauri::command]
pub(crate) fn summary_status(request: String, cancel: bool) -> Option<usize> {
    use std::sync::atomic::Ordering;
    let job = JOBS.lock().ok()?.get(&request)?.upgrade()?;
    if cancel {
        job.cancelled.store(true, Ordering::Release);
    }
    Some(job.calls.load(Ordering::Acquire))
}

pub(crate) fn draft(
    dir: &Path,
    s: &Source,
    mut complete: impl FnMut(&str, &str) -> Result<String, String>,
) -> Result<String, String> {
    let (tpl, text) = input(dir, s)?;
    if !tpl.letter {
        use std::sync::atomic::Ordering;
        let job = register(&s.request)?;
        let run = |system: &str, user: &str| {
            if job.cancelled.load(Ordering::Acquire) {
                return Err("Подготовка остановлена".into());
            }
            job.calls.fetch_add(1, Ordering::Release);
            complete(system, user)
        };
        return if tpl.id == "builtin.daily" || s.selection.tasks {
            daily::generate(dir, s, &tpl, run)
        } else {
            evidence::generate(dir, s, &tpl, run)
        };
    }
    let (system, user) = document_prompts(&text, &tpl.instructions, tpl.letter);
    complete(&system, &user)
}

fn generate(dir: &Path, s: &Source, profile: &str) -> Result<String, String> {
    let settings = Settings::load(dir)?.ok_or(MODEL)?;
    let p = settings
        .profiles
        .iter()
        .find(|p| p.id == profile)
        .ok_or(MODEL)?;

    let client: Box<dyn LlmClient> = if p.engine() == "ollama" {
        Box::new(OllamaNativeClient::new(&p.url, &p.model))
    } else {
        let client = OpenAiCompatLlmClient::new(&p.url, &p.model);
        Box::new(if p.provider == "lmstudio" {
            if p.model.to_ascii_lowercase().contains("inkling-2") {
                client.low_reasoning()
            } else {
                client.without_reasoning()
            }
        } else {
            client
        })
    };

    draft(dir, s, |system, user| {
        let mut response = client.complete(system, user);
        // Старые версии сервера могут отклонить параметр быстрого режима.
        if p.provider == "lmstudio"
            && matches!(&response, Err(LlmError::Http{status:400|422,body}) if body.to_ascii_lowercase().contains("reasoning"))
        {
            response = OpenAiCompatLlmClient::new(&p.url, &p.model).complete(system, user);
        }
        response.map_err(|e| match e {
            LlmError::Http { status, .. } => {
                format!("Ошибка сервера HTTP {status}. Проверьте модель и размер контекста.")
            }
            LlmError::Timeout { seconds } => format!(
                "Модель не ответила за {seconds} с. Проверьте размер контекста и загрузку модели."
            ),
            LlmError::EmptyResponse => "Модель вернула пустой ответ".into(),
            _ => "Проверьте, что локальный сервер запущен и модель доступна".into(),
        })
    })
}

#[tauri::command]
pub(crate) async fn summary_generate(
    app: tauri::AppHandle,
    source: Source,
    profile: String,
) -> Result<String, String> {
    let dir = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || generate(&dir, &source, &profile))
        .await
        .map_err(|_| "Не удалось создать черновик")?
}

fn save(dir: &Path, s: Source, body: String) -> Result<String, String> {
    let (tpl, _) = input(dir, &s)?;
    if body.trim().is_empty() {
        return Err("Пустой документ".into());
    }
    if !tpl.letter {
        let rows = AudioManifestStore::open(dir)
            .map_err(|_| DB)?
            .list_final_segments(&s.id, s.version)
            .map_err(|_| DB)?;
        if !rows.is_empty() || body.contains(" · #") {
            evidence::validate(&body, &rows, &s)?;
        }
    }
    let id = Uuid::new_v4().to_string();
    let artifact = Artifact {
        id: id.clone(),
        meeting_id: s.id,
        kind: if tpl.letter {
            ArtifactKind::FollowUp
        } else {
            ArtifactKind::Brief
        },
        template_id: tpl.id,
        body_markdown: body.trim().into(),
        created_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        source_version: Some(s.version),
        source_fingerprint: Some(s.fingerprint),
    };
    AudioManifestStore::open(dir)
        .map_err(|_| DB)?
        .insert_artifact(&artifact)
        .map_err(|_| "Не удалось сохранить документ")?;
    Ok(id)
}

fn publish(
    dir: &Path,
    library: &crate::Library,
    source: Source,
    body: String,
) -> Result<Option<String>, String> {
    let id = save(dir, source, body)?;
    // Запись уже зафиксирована. Если снимок занят, повторно сохранять нельзя.
    let Ok(mut guard) = library.0.lock() else {
        return Ok(None);
    };
    let Ok(snapshot) = storage::LibrarySnapshot::open(dir) else {
        return Ok(None);
    };
    *guard = Some(snapshot);
    Ok(Some(id))
}

#[tauri::command]
pub(crate) fn summary_save(
    app: tauri::AppHandle,
    library: tauri::State<'_, crate::Library>,
    source: Source,
    body: String,
) -> Result<Option<String>, String> {
    publish(&root(&app)?, &library, source, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::FinalTranscript;
    fn fixture(dir: &Path, text: &str) -> Source {
        let mut writer = AudioManifestStore::open(dir).unwrap();
        writer.begin_session("a", 10, "Тест").unwrap();
        writer.end_session(20).unwrap();
        writer
            .upsert_final_transcript(&FinalTranscript {
                meeting_id: "a".into(),
                version: 2,
                created_at_ms: 30,
                body_markdown: text.into(),
            })
            .unwrap();
        Source {
            id: "a".into(),
            version: 2,
            request: String::new(),
            selection: Default::default(),
            template: "builtin.brief".into(),
            fingerprint: body_fingerprint(text),
        }
    }
    #[test]
    fn cancellation_belongs_to_one_generation() {
        let job = register("one").unwrap();
        let other = register("two").unwrap();
        assert!(register("one").is_err());
        assert_eq!(summary_status("one".into(), true), Some(0));
        assert!(job.cancelled.load(std::sync::atomic::Ordering::Acquire));
        assert!(!other.cancelled.load(std::sync::atomic::Ordering::Acquire));
        drop(job);
        assert!(summary_status("one".into(), false).is_none());
    }

    #[test]
    fn cited_draft_roundtrip_protects_edited_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut s = fixture(root, "Сверить метрики");
        s.request = "links-test".into();
        assert!(draft(root, &s, |_, _| panic!("нет сегментов")).is_err());
        let rows = postcall::merge_channels(
            vec![],
            vec![
                domain::TranscriptSegment::new(0, 1000, "Тестовый запуск"),
                domain::TranscriptSegment::new(60000, 62000, "Проверить метрики"),
            ],
        );
        AudioManifestStore::open(root)
            .unwrap()
            .replace_final_segments("a", 2, &rows)
            .unwrap();
        let out=draft(root,&s,|_,_|Ok(r#"[{"section":"Планы","text":"Сверить метрики","sources":[[0,"тестовый запуск"],[1,"проверить метрики"]]}]"#.into())).unwrap();
        assert!(save(root, s.clone(), out.replace("#1", "#9")).is_err());
        assert!(save(root, s.clone(), out.replace("01:00", "00:00")).is_err());
        let key = save(root, s.clone(), out).unwrap();
        let snap = storage::LibrarySnapshot::open(root).unwrap();
        let detail = crate::read_detail(&snap, "a").unwrap();
        assert!(detail
            .documents
            .iter()
            .any(|d| d.artifact.as_ref() == Some(&key) && d.playback == Some(2)));
        s.template = "builtin.follow_up".into();
        assert_eq!(
            draft(root, &s, |_, _| Ok("Письмо".into())).unwrap(),
            "Письмо"
        );
    }

    #[test]
    fn protected_and_custom_templates() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let mut item = builtin().pop().unwrap();
        assert!(change(dir, item.clone(), true).is_err());
        item.id.clear();
        assert!(change(dir, item.clone(), false).is_err());
        item.name = "Моё письмо".into();
        let mut copy = change(dir, item, false).unwrap().pop().unwrap();
        assert!(copy.letter);
        copy.instructions = "Уточни сроки".into();
        change(dir, copy.clone(), false).unwrap();
        assert_eq!(
            catalog(dir).unwrap().last().unwrap().instructions,
            "Уточни сроки"
        );
        assert_eq!(change(dir, copy, true).unwrap().len(), 7);
    }

    #[test]
    fn save_checks_version_and_keeps_history() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let s = fixture(dir, "Текст");
        let library = crate::Library(std::sync::Mutex::new(Some(
            storage::LibrarySnapshot::open(dir).unwrap(),
        )));
        assert!(generate(dir, &s, "missing").is_err());
        save(dir, s, "Первый".into()).unwrap();
        let mut s = Source {
            id: "a".into(),
            version: 2,
            request: String::new(),
            selection: Default::default(),
            template: "builtin.follow_up".into(),
            fingerprint: body_fingerprint("Текст"),
        };
        assert!(save(
            dir,
            Source {
                fingerprint: "old".into(),
                ..s.clone()
            },
            "Письмо".into()
        )
        .is_err());
        assert!(save(dir, s.clone(), " ".into()).is_err());
        s.version = 3;
        assert!(input(dir, &s).is_err());
        s.version = 2;
        let id = publish(dir, &library, s, "Второй".into()).unwrap().unwrap();
        let rows = AudioManifestStore::open(dir)
            .unwrap()
            .list_artifacts("a")
            .unwrap();
        assert_eq!(rows.len(), 2);
        let guard = library.0.lock().unwrap();
        let detail = crate::read_detail(guard.as_ref().unwrap(), "a").unwrap();
        assert!(detail
            .documents
            .iter()
            .any(|d| d.artifact.as_ref() == Some(&id)));
        assert_eq!(detail.documents.len(), 3);
        assert!(detail.documents.iter().all(|d| !d.stale));
        assert!(detail
            .documents
            .iter()
            .any(|d| d.artifact.as_ref() == Some(&rows[0].id)));
        assert!(rows
            .iter()
            .any(|a| a.kind == ArtifactKind::FollowUp && a.source_version == Some(2)));
    }

    #[test]
    #[ignore = "Явно переданный обезличенный текст и локальная LM Studio"]
    fn local_sample() {
        let dir = tempfile::tempdir().unwrap();
        let sample = std::env::var("RAFT_SAMPLE").unwrap();
        let body = fs::read_to_string(&sample).unwrap();
        let mut s = fixture(dir.path(), &body);
        let rows = postcall::merge_channels(
            vec![],
            body.lines()
                .enumerate()
                .map(|(i, line)| {
                    let start = i as u64 * 1000;
                    domain::TranscriptSegment::new(start, start + 1000, line)
                })
                .collect(),
        );
        AudioManifestStore::open(dir.path())
            .unwrap()
            .replace_final_segments("a", 2, &rows)
            .unwrap();
        Settings {
            profiles: vec![model_settings::Profile {
                id: "local".into(),
                name: "Локальная".into(),
                url: "http://127.0.0.1:1234".into(),
                model: "raft13".into(),
                provider: "lmstudio".into(),
            }],
            post: Some("local".into()),
            ..Settings::default()
        }
        .save(dir.path())
        .unwrap();
        let mut item = builtin().remove(0);
        item.id.clear();
        item.name = "Проверка".into();
        item.instructions = "Дай два раздела «Главное» и «Вопросы».".into();
        let custom = change(dir.path(), item, false).unwrap().pop().unwrap();
        for (i, key) in ["builtin.brief", "builtin.follow_up", &custom.id]
            .iter()
            .enumerate()
        {
            s.template = key.to_string();
            let result = generate(dir.path(), &s, "local").unwrap();
            assert!(result.chars().count() > 40);
            fs::write(format!("{sample}.{i}"), &result).unwrap();
            save(dir.path(), s.clone(), result).unwrap();
        }
        let rows = AudioManifestStore::open(dir.path())
            .unwrap()
            .list_artifacts("a")
            .unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|a| a.template_id == custom.id));
    }
}
