use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    status: String,
    mic: f64,
    system: f64,
    mic_ms: u64,
    system_ms: u64,
    mic_peak: u32,
    system_peak: u32,
    events: u32,
    caption: String,
    lost: bool,
}

impl Report {
    fn passed(&self) -> bool {
        self.status == "finished"
            && !self.lost
            && self.mic_ms >= 9000
            && self.system_ms >= 9000
            && self.mic_peak > 32
            && self.system_peak > 32
            && self.events > 0
    }

    fn terminal(&self) -> bool {
        !matches!(self.status.as_str(), "" | "recording")
    }
}

#[derive(Default)]
struct Timing {
    first_caption: Option<Instant>,
    ack_ms: Option<u128>,
}

struct Probe {
    timing: Mutex<Timing>,
    child: Mutex<Child>,
    current: Mutex<Report>,
    mode: String,
}

#[tauri::command]
fn snapshot(probe: tauri::State<'_, Probe>) -> Report {
    probe.current.lock().unwrap().clone()
}

#[tauri::command]
fn rendered(app: tauri::AppHandle, probe: tauri::State<'_, Probe>, events: u32) {
    let report = snapshot(probe.clone());
    if report.events != events {
        return;
    }
    let mut timing = probe.timing.lock().unwrap();
    if report.status == "recording" && events > 0 && timing.ack_ms.is_none() {
        timing.ack_ms = timing.first_caption.map(|t| t.elapsed().as_millis());
        return;
    }
    if !report.terminal() {
        return;
    }
    let passed = report.passed() && timing.ack_ms.is_some();
    println!("mode={} status={} mic_ms={} system_ms={} mic_peak={} system_peak={} lost={} events={} first_live_ack_ms={:?} pass={}",
        probe.mode, report.status, report.mic_ms, report.system_ms, report.mic_peak,
        report.system_peak, report.lost, events, timing.ack_ms, passed);
    drop(timing);
    app.exit(if passed { 0 } else { 1 });
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 || !matches!(args[0].as_str(), "fixture" | "silent" | "devices") {
        eprintln!("Запустите run.sh с выбранным режимом");
        std::process::exit(2);
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![snapshot, rendered])
        .setup(move |app| {
            let path = std::env::current_exe()?.with_file_name("capture");
            let mut child = Command::new(path)
                .args(&args)
                .stdout(Stdio::piped())
                .spawn()?;
            let pipe = child.stdout.take().unwrap();
            app.manage(Probe {
                child: Mutex::new(child),
                timing: Mutex::default(),
                current: Mutex::default(),
                mode: args[0].clone(),
            });
            let handle = app.handle().clone();
            thread::spawn(move || {
                let state = handle.state::<Probe>();
                for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                    let Ok(report) = serde_json::from_str::<Report>(&line) else {
                        continue;
                    };
                    if report.status == "recording" && report.events > 0 {
                        state
                            .timing
                            .lock()
                            .unwrap()
                            .first_caption
                            .get_or_insert_with(Instant::now);
                    }
                    *state.current.lock().unwrap() = report;
                }
                let mut last = state.current.lock().unwrap();
                if !last.terminal() {
                    last.status = "helper".into();
                }
            });
            let timeout = app.handle().clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(120));
                eprintln!("Истекло время проверки");
                timeout.exit(2);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Не удалось открыть окно")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested {
                code: None,
                ref api,
                ..
            } = event
            {
                api.prevent_exit();
                app.exit(2);
            }
            if let tauri::RunEvent::Exit = event {
                let probe = app.state::<Probe>();
                let mut child = probe.child.lock().unwrap();
                let _ = child.kill();
                let _ = child.wait();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_tracks_and_captions_required() {
        let ok = Report {
            status: "finished".into(),
            mic_ms: 11500,
            system_ms: 11000,
            mic_peak: 100,
            system_peak: 200,
            events: 3,
            ..Default::default()
        };
        assert!(ok.passed());
        for fail in [
            Report {
                mic_ms: 0,
                ..ok.clone()
            },
            Report {
                system_ms: 0,
                ..ok.clone()
            },
            Report {
                mic_peak: 0,
                ..ok.clone()
            },
            Report {
                system_peak: 0,
                ..ok.clone()
            },
            Report {
                events: 0,
                ..ok.clone()
            },
            Report {
                lost: true,
                ..ok.clone()
            },
            Report {
                status: "capture".into(),
                ..ok.clone()
            },
        ] {
            assert!(!fail.passed());
        }
    }
}
