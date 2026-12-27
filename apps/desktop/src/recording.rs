use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;

#[derive(Clone, Copy, Default, PartialEq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Idle,
    Starting,
    Recording,
    Stopping,
    Finished,
    Error,
}
impl Phase {
    fn active(self) -> bool {
        matches!(self, Self::Starting | Self::Recording | Self::Stopping)
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Line {
    channel: String,
    text: String,
    partial: bool,
}

#[derive(Default, Clone, Deserialize, Serialize)]
pub(crate) struct Report {
    status: Phase,
    id: String,
    seconds: u64,
    mic: f64,
    system: f64,
    lines: Vec<Line>,
    error: String,
    #[serde(default)]
    stalled: bool,
}

impl Report {
    fn apply(&mut self, mut update: Report) {
        let mut history = std::mem::take(&mut self.lines);
        for line in update.lines.drain(..) {
            history.retain(|prev| !prev.partial || prev.channel != line.channel);
            history.push(line);
        }
        history.drain(..history.len().saturating_sub(60));
        update.lines = history;
        if self.status == Phase::Stopping && update.status.active() {
            update.status = Phase::Stopping
        }
        *self = update;
    }
}

#[derive(Default)]
struct Session {
    report: Report,
    input: Option<ChildStdin>,
    heartbeat: Option<Instant>,
}

#[derive(Clone, Default)]
pub(crate) struct Recorder(Arc<Mutex<Session>>);

impl Recorder {
    fn start(&self, path: &Path, root: &Path) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        if state.report.status.active() {
            return Err("Уже идёт запись".into());
        }
        let mut child = Command::new(path)
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Не удалось запустить процесс записи. Пересоберите Desktop.")?;
        let pipe = child.stdout.take().unwrap();
        *state = Session {
            input: child.stdin.take(),
            report: Report {
                status: Phase::Starting,
                ..Default::default()
            },
            heartbeat: Some(Instant::now()),
        };
        let session = self.0.clone();
        thread::spawn(move || {
            let mut last = None;
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let Ok(update) = serde_json::from_str::<Report>(&line) else {
                    continue;
                };
                if !update.status.active() {
                    last = Some(update);
                    break;
                }
                let mut state = session.lock().unwrap();
                state.report.apply(update);
                state.heartbeat = Some(Instant::now());
            }
            let success = child.wait().is_ok_and(|s| s.success());
            let mut state = session.lock().unwrap();
            state.input = None;
            if let Some(update) = last.filter(|_| success) {
                state.report.apply(update);
            } else {
                state.report.status = Phase::Error;
                state.report.error =
                    "Процесс записи прервался. Проверьте сохранённую часть в библиотеке.".into();
            }
        });
        Ok(())
    }

    fn stop(&self) -> bool {
        let mut state = self.0.lock().unwrap();
        if !state.report.status.active() {
            return false;
        }
        state.report.status = Phase::Stopping;
        state.input = None;
        true
    }

    fn snapshot(&self) -> Report {
        let state = self.0.lock().unwrap();
        let mut report = state.report.clone();
        report.stalled = state
            .heartbeat
            .is_some_and(|t| t.elapsed() > Duration::from_secs(5))
            && report.status == Phase::Recording;
        report
    }
}

#[tauri::command]
pub(crate) fn recording_status(recorder: tauri::State<'_, Recorder>) -> Option<Report> {
    available().then(|| recorder.snapshot())
}

fn available() -> bool {
    cfg!(target_os = "macos")
        && std::env::current_exe().is_ok_and(|p| p.with_file_name("capture").is_file())
}

#[tauri::command]
pub(crate) fn recording_start(
    app: tauri::AppHandle,
    recorder: tauri::State<'_, Recorder>,
) -> Result<(), String> {
    if super::lab::active(&app) {
        return Err("Сначала завершите сравнение моделей.".into());
    }
    if super::editor::preparing(&app) {
        return Err("Дождитесь подготовки расшифровки или отмените её в редакторе.".into());
    }
    if !available() {
        return Err("Компонент записи недоступен".into());
    }
    let root = super::models::root(&app)?;
    let settings = model_settings::Settings::load(&root)?.unwrap_or_default();
    let files = model_settings::inventory(&root);
    if (settings.live == "auto" && files.automatic.is_none())
        || (settings.live != "auto" && !files.whisper.contains(&settings.live))
    {
        return Err("Не найдена модель живых субтитров. Проверьте раздел «Модели».".into());
    }
    recorder.start(
        &std::env::current_exe()
            .map_err(|_| "Нет доступа к процессу записи")?
            .with_file_name("capture"),
        &root,
    )
}

#[tauri::command]
pub(crate) fn recording_stop(recorder: tauri::State<'_, Recorder>) {
    recorder.stop();
}

#[tauri::command]
pub(crate) fn recording_dismiss(recorder: tauri::State<'_, Recorder>) {
    let mut state = recorder.0.lock().unwrap();
    if !state.report.status.active() {
        *state = Session::default()
    }
}

pub fn stop_before_exit(app: &tauri::AppHandle) -> bool {
    app.state::<Recorder>().stop() || super::editor::preparing(app) || super::lab::active(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replace_partial_by_channel() {
        let mut report = Report::default();
        for (channel, text, partial) in [
            ("mic", "a", true),
            ("system", "b", true),
            ("mic", "c", false),
            ("mic", "d", true),
        ] {
            report.apply(Report {
                lines: vec![Line {
                    channel: channel.into(),
                    text: text.into(),
                    partial,
                }],
                ..Default::default()
            });
        }
        assert_eq!(
            report
                .lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>(),
            ["b", "c", "d"]
        );
    }
    #[test]
    fn stalled_does_not_report_normal_capture() {
        let recorder = Recorder::default();
        {
            let mut session = recorder.0.lock().unwrap();
            session.report.status = Phase::Recording;
            session.heartbeat = Some(Instant::now() - Duration::from_secs(8));
        }
        assert!(recorder.snapshot().stalled);
        recorder.stop();
        assert!(!recorder.snapshot().stalled);
    }

    #[test]
    fn stop_wins_over_pending_update() {
        let recorder = Recorder::default();
        assert!(!recorder.stop());
        recorder.0.lock().unwrap().report.status = Phase::Starting;
        assert!(recorder.stop());
        recorder.0.lock().unwrap().report.apply(Report {
            status: Phase::Recording,
            ..Default::default()
        });
        assert_eq!(recorder.snapshot().status, Phase::Stopping);
    }

    #[test]
    #[ignore = "bash check-capture.sh создаёт временную библиотеку и контрольные дорожки"]
    fn control_tracks() {
        let root = std::path::PathBuf::from(std::env::var_os("MEETINGRAFT_FIXTURE").unwrap());
        for mode in ["missing", "both"] {
            let dir = root.join(mode);
            let recorder = Recorder::default();
            let helper = Path::new("target/check/capture");
            recorder.start(helper, &dir).unwrap();
            assert!(recorder.start(helper, &dir).is_err());
            let start = Instant::now();
            let mut levels = [0.0_f64; 4];
            let mut live = false;
            loop {
                thread::sleep(Duration::from_millis(50));
                assert!(start.elapsed().as_secs() < 90);
                let r = recorder.snapshot();
                if r.status == Phase::Recording {
                    live |= !r.lines.is_empty();
                    if r.seconds < 5 || r.seconds >= 8 {
                        let i = if r.seconds < 5 { 0 } else { 2 };
                        levels[i] = levels[i].max(r.mic);
                        levels[i + 1] = levels[i + 1].max(r.system);
                    }
                    if r.seconds >= 11 {
                        recorder.stop();
                    }
                }
                if r.status.active() {
                    continue;
                }
                println!(
                    "{mode}: {:?}, seconds={}, live={live}, levels={levels:?}, {}",
                    r.status, r.seconds, r.error
                );
                if mode == "missing" {
                    assert_eq!(r.status, Phase::Error);
                    assert!(r.error.contains("системный звук"));
                } else {
                    assert_eq!(r.status, Phase::Finished);
                    assert!(
                        live && levels[0] > 0.01
                            && levels[1] == 0.
                            && levels[2] < 0.001
                            && levels[3] > 0.01
                    );
                    let snapshot = storage::LibrarySnapshot::open(&dir).unwrap();
                    assert_eq!(snapshot.audio_channels(&r.id).unwrap().len(), 2);
                    assert_eq!(snapshot.meetings().unwrap().len(), 1);
                    let saved = snapshot.captions(&r.id).unwrap();
                    assert!(!saved.is_empty());
                    assert!(r
                        .lines
                        .iter()
                        .any(|l| !l.partial && l.text == saved.last().unwrap().text));
                    assert!(r.lines.iter().any(|l| l.channel == "mic"));
                    assert!(r.lines.iter().any(|l| l.channel == "system"));
                    crate::editor::check_preparation(&dir, &r.id);
                }
                break;
            }
        }
    }
}
