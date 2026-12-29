use super::*;
mod whisper;
const SAVE_MODEL: &str = "Не удалось сохранить копию Whisper. Проверьте свободное место.";
const CANCEL_TRAIN: &str = "Обучение отменено. Копия модели не сохранена.";
const SPLIT: &str = "Выберите реплики как минимум двух встреч и укажите контрольную встречу.";

#[derive(Default, Clone, Serialize)]
pub(crate) struct Status {
    running: bool,
    cancel: bool,
    stage: String,
    done: usize,
    total: usize,
}
#[derive(Default)]
pub(crate) struct Job(Mutex<Status>);
impl Job {
    pub(crate) fn running(&self) -> bool {
        self.0.lock().unwrap().running
    }
    fn check(&self) -> Result<(), String> {
        if self.0.lock().unwrap().cancel {
            Err(CANCEL_TRAIN.into())
        } else {
            Ok(())
        }
    }
    fn stage(&self, name: &str) {
        self.0.lock().unwrap().stage = name.into();
    }
    fn advance(&self) {
        self.0.lock().unwrap().done += 1;
    }
}
#[derive(Deserialize)]
pub(crate) struct Request {
    items: Vec<Item>,
    holdout: String,
    model: String,
    language: String,
    epochs: usize,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Report {
    key: String,
    created: u64,
    model: String,
    language: String,
    epochs: usize,
    train: usize,
    test: usize,
    holdout: String,
    loss: Vec<f64>,
    before: Score,
    after: Score,
}
#[derive(Serialize)]
pub(crate) struct Catalog {
    models: Vec<String>,
    reports: Vec<Report>,
    invalid: usize,
}

fn folder(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("training-v1");
    if dir.is_symlink() {
        return Err(SAVE_MODEL.into());
    }
    Ok(dir)
}
fn path(root: &Path, key: &str) -> Result<PathBuf, String> {
    let p = folder(root)?.join(Uuid::parse_str(key).map_err(|_| SAVE_MODEL)?.to_string());
    if p.is_symlink() || !p.is_dir() {
        return Err(SAVE_MODEL.into());
    }
    Ok(p)
}
fn available(root: &Path) -> Vec<String> {
    model_settings::inventory(root)
        .whisper
        .into_iter()
        .filter(|m| {
            stt::whisper_filename_for_id(m)
                .is_some_and(|file| whisper::supported(&root.join("models").join(file)))
        })
        .collect()
}
fn catalog(root: &Path) -> Result<Catalog, String> {
    let dir = folder(root)?;
    let mut reports = vec![];
    let mut invalid = 0;
    if dir.exists() {
        for e in fs::read_dir(dir).map_err(|_| SAVE_MODEL)? {
            let entry = e.map_err(|_| SAVE_MODEL)?;
            let key = entry.file_name().to_string_lossy().to_string();
            if Uuid::parse_str(&key).is_err() {
                continue;
            }
            let report = (|| {
                let p = path(root, &key).ok()?;
                let file = p.join("report.json");
                if file.is_symlink() {
                    return None;
                }
                let r: Report = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
                let model = p
                    .join("models")
                    .join(stt::whisper_filename_for_id(&r.model)?);
                (r.key == key && model.is_file() && !model.is_symlink()).then_some(r)
            })();
            if let Some(r) = report {
                reports.push(r)
            } else {
                invalid += 1;
            }
        }
    }
    reports.sort_by_key(|r| std::cmp::Reverse(r.created));
    Ok(Catalog {
        models: available(root),
        reports,
        invalid,
    })
}

pub(crate) fn trained(root: &Path) -> Result<Vec<String>, String> {
    Ok(catalog(root)?
        .reports
        .into_iter()
        .map(|r| format!("{}@{}", r.model, r.key))
        .collect())
}

pub(crate) fn checkpoint(root: &Path, key: &str) -> Result<PathBuf, String> {
    path(root, key)
}

fn split(req: &Request) -> Result<(Vec<&Item>, Vec<&Item>), String> {
    let (train, test): (Vec<_>, Vec<_>) = req.items.iter().partition(|i| i.id != req.holdout);
    if train.is_empty() || test.is_empty() {
        return Err(SPLIT.into());
    }
    Ok((train, test))
}

fn evaluate(
    dir: &Path,
    db: &LibrarySnapshot,
    test: &[&Item],
    req: &Request,
    job: &Job,
) -> Result<Score, String> {
    job.check()?;
    let mut decoder = engine(
        dir,
        &req.model,
        SpeechLanguage::from_code(&req.language).ok_or("Неизвестный язык.")?,
    )?;
    let mut total = Score::default();
    for item in test {
        job.check()?;
        let clip = audio(db, item)?;
        let result = decoder.transcribe_all(&clip.pcm, RATE, &mut |_| job.check().is_ok());
        job.check()?;
        let text = result
            .map_err(|_| "Не удалось распознать контрольную реплику.")?
            .into_iter()
            .map(|s| s.text)
            .collect::<Vec<_>>()
            .join(" ");
        total.add(&wer(&item.reference.text, &text));
        job.advance();
    }
    Ok(total)
}

fn run(root: &Path, req: &Request, job: &Job) -> Result<Report, String> {
    let _guard = crate::editor::lock(root)?;
    let (train, test) = split(req)?;
    job.check()?;
    if !(1..=5).contains(&req.epochs)
        || !matches!(req.language.as_str(), "ru" | "en" | "es")
        || !available(root).contains(&req.model)
    {
        return Err("Проверьте модель, язык и число эпох.".into());
    }
    let db = validate(root, &req.items, || job.check())?;
    job.0.lock().unwrap().total = (req.epochs + 1) * train.len() + 2 * test.len();
    let dir = folder(root)?;
    fs::create_dir_all(&dir).map_err(|_| SAVE_MODEL)?;
    let tmp = tempfile::Builder::new()
        .prefix(".partial-")
        .tempdir_in(&dir)
        .map_err(|_| SAVE_MODEL)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700))
            .map_err(|_| SAVE_MODEL)?;
    }
    let filename = stt::whisper_filename_for_id(&req.model).ok_or(SAVE_MODEL)?;
    fs::create_dir(tmp.path().join("models")).map_err(|_| SAVE_MODEL)?;
    let dest = tmp.path().join("models").join(filename);
    let mut source = fs::File::open(root.join("models").join(filename)).map_err(|_| SAVE_MODEL)?;
    std::io::copy(
        &mut source,
        &mut fs::File::create(&dest).map_err(|_| SAVE_MODEL)?,
    )
    .map_err(|_| SAVE_MODEL)?;
    if !whisper::supported(&dest) {
        return Err("Проверьте формат исходной модели Whisper.".into());
    }
    job.stage("WER исходной модели");
    let before = evaluate(tmp.path(), &db, &test, req, job)?;
    let mut loss = vec![];
    for epoch in 0..=req.epochs {
        job.check()?;
        job.stage(&if epoch == req.epochs {
            "Проверка ошибки обучения".into()
        } else {
            format!("Обучение · эпоха {} из {}", epoch + 1, req.epochs)
        });
        loss.push(whisper::epoch(
            &dest,
            &db,
            &train,
            &req.language,
            job,
            epoch < req.epochs,
        )?);
    }
    job.stage("WER обученной копии");
    let after = evaluate(tmp.path(), &db, &test, req, job)?;
    let report = Report {
        key: Uuid::new_v4().to_string(),
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        model: req.model.clone(),
        language: req.language.clone(),
        epochs: req.epochs,
        train: train.len(),
        test: test.len(),
        holdout: req.holdout.clone(),
        loss,
        before,
        after,
    };
    fs::write(
        tmp.path().join("report.json"),
        serde_json::to_vec(&report).map_err(|_| SAVE_MODEL)?,
    )
    .map_err(|_| SAVE_MODEL)?;
    job.check()?;
    fs::rename(tmp.path(), dir.join(&report.key)).map_err(|_| SAVE_MODEL)?;
    Ok(report)
}

#[tauri::command]
pub(crate) fn training_catalog(app: tauri::AppHandle) -> Result<Catalog, String> {
    catalog(&crate::models::root(&app)?)
}
#[tauri::command]
pub(crate) fn training_progress(job: tauri::State<'_, Arc<Job>>, cancel: bool) -> Status {
    let mut s = job.0.lock().unwrap();
    if cancel && s.running {
        s.cancel = true;
    }
    s.clone()
}
#[tauri::command]
pub(crate) async fn training_start(
    app: tauri::AppHandle,
    request: Request,
) -> Result<Report, String> {
    let root = crate::models::root(&app)?;
    let job = app.state::<Arc<Job>>().inner().clone();
    {
        let mut status = job.0.lock().unwrap();
        if status.running {
            return Err("Уже идёт обучение.".into());
        }
        *status = Status {
            running: true,
            stage: "Подготовка модели".into(),
            ..Default::default()
        };
    }
    let worker = job.clone();
    let result = tauri::async_runtime::spawn_blocking(move || run(&root, &request, &worker)).await;
    job.0.lock().unwrap().running = false;
    result.map_err(|_| "Не удалось завершить обучение.")?
}
#[tauri::command]
pub(crate) fn training_delete(app: tauri::AppHandle, key: String) -> Result<(), String> {
    let root = crate::models::root(&app)?;
    let _guard = crate::editor::lock(&root)?;
    let dir = path(&root, &key)?;
    if !catalog(&root)?.reports.iter().any(|r| r.key == key) {
        return Err(SAVE_MODEL.into());
    }
    fs::remove_dir_all(dir).map_err(|_| "Не удалось удалить копию.".into())
}
#[tauri::command]
pub(crate) fn training_reveal(app: tauri::AppHandle, key: String) -> Result<(), String> {
    let dir = path(&crate::models::root(&app)?, &key)?;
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
mod tests {
    use super::*;
    #[test]
    fn held_out_meeting_excludes_both_channels() {
        let mut req = Request {
            model: "base".into(),
            language: "ru".into(),
            epochs: 1,
            holdout: "b".into(),
            items: vec![],
        };
        for id in ["a", "b"] {
            for ch in ["mic", "system"] {
                req.items.push(Item {
                    id: id.into(),
                    reference: Reference {
                        mark: None,
                        channel: ch.into(),
                        start: 0,
                        end: 1000,
                        text: "Тест".into(),
                        training: true,
                    },
                });
            }
        }
        let (train, test) = split(&req).unwrap();
        assert_eq!((train.len(), test.len()), (2, 2));
        assert!(train.iter().all(|i| i.id == "a"));
        assert!(test.iter().all(|i| i.id == "b"));
        req.items.truncate(2);
        assert!(split(&req).is_err());
        req.holdout = "a".into();
        assert!(split(&req).is_err());
    }
    #[test]
    #[ignore = "Две синтетические записи из check-training.sh"]
    fn training_fixture() {
        let root = PathBuf::from(std::env::var_os("MEETINGRAFT_TRAINING_FIXTURE").unwrap());
        let mut db = storage::AudioManifestStore::open(&root).unwrap();
        let mut items = vec![];
        for (id, text) in [
            (
                "train",
                "Сегодня мы проверяем работу приложения. Обсудим план проекта и сроки запуска.",
            ),
            ("test", "Завтра команда проверит API проекта RPRH."),
        ] {
            let raw = fs::read(root.join(format!("{id}.raw"))).unwrap();
            let end = (raw.len() / 32) as u64;
            db.begin_session(id, 100, "Тест").unwrap();
            db.append_chunk(AudioChannel::Mic, &raw, RATE, 0).unwrap();
            db.end_session(end + 100).unwrap();
            let reference = Reference {
                mark: None,
                channel: "mic".into(),
                start: 0,
                end,
                text: text.into(),
                training: true,
            };
            fs::create_dir_all(directory(&root, id).unwrap()).unwrap();
            store(&root, id, std::slice::from_ref(&reference)).unwrap();
            items.push(Item {
                id: id.into(),
                reference,
            });
        }
        drop(db);
        let req = Request {
            items,
            holdout: "test".into(),
            language: "ru".into(),
            model: std::env::var("MODEL").unwrap(),
            epochs: 1,
        };
        let original = root
            .join("models")
            .join(stt::whisper_filename_for_id(&req.model).unwrap());
        let before = fs::metadata(&original).unwrap().modified().unwrap();
        let job = Job::default();
        job.0.lock().unwrap().cancel = true;
        assert!(matches!(run(&root,&req,&job),Err(e) if e==CANCEL_TRAIN));
        assert!(catalog(&root).unwrap().reports.is_empty());
        job.0.lock().unwrap().cancel = false;
        let report = run(&root, &req, &job).unwrap();
        println!(
            "{} loss {:?}, WER {} -> {}",
            req.model, report.loss, report.before.rate, report.after.rate
        );
        assert!(report.loss[1] < report.loss[0]);
        assert_eq!(report.before.words, 6);
        assert_eq!(report.after.words, 6);
        assert_eq!(fs::metadata(&original).unwrap().modified().unwrap(), before);
        assert_eq!(catalog(&root).unwrap().reports.len(), 1);
        let id = format!("{}@{}", req.model, report.key);
        assert!(models(&root).contains(&id));
        let copy = Request { model: id, ..req };
        let db = LibrarySnapshot::open(&root).unwrap();
        let (_, test) = split(&copy).unwrap();
        let replay = evaluate(&root, &db, &test, &copy, &job).unwrap();
        assert_eq!(replay.rate, report.after.rate);
    }
}
