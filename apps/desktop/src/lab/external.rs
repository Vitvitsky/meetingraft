//! Независимые локальные фильтры. Вход — последовательность моно WAV,
//! выход — одна строка TSV на файл. Пути встреч процессу не передаются.
use super::{Lab, RATE};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

pub(super) const MODELS: [&str; 8] = [
    "tinyasr",
    "tinyasr-15s",
    "tinyasr-30s",
    "tinyasr-live",
    "gigaam-v4",
    "gigaam-v4-live",
    "gigaam-v4-15s",
    "gigaam-v4-30s",
];

fn command(root: &Path, model: &str) -> Option<Command> {
    if !MODELS.contains(&model) {
        return None;
    }
    let windows = super::windows::width(model).is_some();
    let base = if model.starts_with("gigaam-v4-") {
        "gigaam-v4"
    } else if windows {
        "tinyasr"
    } else {
        model.strip_suffix("-live").unwrap_or(model)
    };
    let home = root.join("lab-engines");
    let dir = home.join(base);
    if home.is_symlink() || dir.is_symlink() || !dir.join("protocol-v1").is_file() {
        return None;
    }
    let mut cmd = if base == "tinyasr" {
        let exe = if windows { "tinyasr-words" } else { base };
        for name in [exe, "model.tzf", "vad.onnx"] {
            let path = dir.join(name);
            if path.is_symlink() || !path.is_file() {
                return None;
            }
        }
        Command::new(dir.join(exe))
    } else {
        for name in [
            "env/bin/python",
            "gigaam_v4.py",
            "modeling_gigaam.py",
            "config.json",
            "model.safetensors",
            "raw_tokenizer.model",
            "e2e_tokenizer.model",
            "vad_config.json",
            "vad.safetensors",
        ] {
            if !dir.join(name).is_file() {
                return None;
            }
        }
        let mut cmd = Command::new(dir.join("env/bin/python"));
        if windows {
            // Старые установки содержат фильтр без --words. Код с метками поставляется с Desktop.
            cmd.args([
                "-I",
                "-B",
                "-c",
                include_str!("../../../../tools/lab-asr/gigaam_v4.py"),
            ]);
        } else {
            cmd.args(["-I", "-B", "gigaam_v4.py"]);
        }
        cmd
    };
    cmd.current_dir(&dir)
        .env_clear()
        .env("HOME", &dir)
        .env("PATH", "/usr/bin:/bin")
        .env("LC_CTYPE", "UTF-8");
    if windows {
        cmd.arg("--words");
    }
    if model.ends_with("-live") {
        cmd.arg("--stream");
    }
    Some(cmd)
}

pub(super) fn available(root: &Path) -> impl Iterator<Item = String> + '_ {
    MODELS
        .into_iter()
        .filter(|m| command(root, m).is_some())
        .map(String::from)
}

fn wav(pcm: &[i16]) -> Vec<u8> {
    let size = (pcm.len() * 2) as u32;
    let mut buf = Vec::with_capacity(size as usize + 44);
    buf.extend(b"RIFF");
    buf.extend((36 + size).to_le_bytes());
    buf.extend(b"WAVEfmt ");
    buf.extend(16u32.to_le_bytes());
    buf.extend([1, 0, 1, 0]);
    buf.extend(RATE.to_le_bytes());
    buf.extend((2 * RATE).to_le_bytes());
    buf.extend([2, 0, 16, 0]);
    buf.extend(b"data");
    buf.extend(size.to_le_bytes());
    for x in pcm {
        buf.extend(x.to_le_bytes());
    }
    buf
}

pub(super) struct Worker {
    child: Child,
    send: Sender<Vec<u8>>,
    receive: Receiver<String>,
    model: String,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) trait Check {
    fn check(&self) -> Result<(), String>;
}
impl Check for Lab {
    fn check(&self) -> Result<(), String> {
        Lab::check(self)
    }
}
impl Worker {
    pub(super) fn open(
        root: &Path,
        model: &str,
        lang: &str,
        lab: &dyn Check,
    ) -> Result<Self, String> {
        let mut cmd = command(root, model).ok_or("Проверьте установку распознавателя.")?;
        cmd.args(["--language", lang]);
        Self::spawn(cmd, model, lab)
    }
    fn spawn(mut cmd: Command, model: &str, lab: &dyn Check) -> Result<Self, String> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| format!("Не удалось запустить {model}. Проверьте установку."))?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (send, requests) = mpsc::channel::<Vec<u8>>();
        let (responses, receive) = mpsc::channel();
        // Запись и чтение могут блокироваться одновременно с отменой.
        std::thread::spawn(move || loop {
            let mut line = String::new();
            if output.by_ref().take(65536).read_line(&mut line).is_err() || !line.ends_with('\n') {
                break;
            }
            line.pop();
            if responses.send(line).is_err() {
                break;
            }
            let Ok(bytes) = requests.recv() else { break };
            if input.write_all(&bytes).is_err() {
                break;
            }
        });
        let worker = Self {
            child,
            send,
            receive,
            model: model.into(),
        };
        if worker.wait(lab)? != "READY" {
            return Err(worker.failure());
        }
        Ok(worker)
    }
    fn failure(&self) -> String {
        format!(
            "Сбой локального движка {}. Проверьте модель и окружение.",
            self.model
        )
    }
    fn wait(&self, lab: &dyn Check) -> Result<String, String> {
        let started = Instant::now();
        loop {
            lab.check()?;
            match self.receive.recv_timeout(Duration::from_millis(80)) {
                Ok(line) => return Ok(line),
                Err(RecvTimeoutError::Disconnected) => return Err(self.failure()),
                Err(RecvTimeoutError::Timeout) if started.elapsed().as_secs() >= 180 => {
                    return Err(format!("Движок {} не ответил за 180 секунд.", self.model))
                }
                Err(_) => {}
            }
        }
    }
    pub(super) fn request(&self, lab: &dyn Check, pcm: &[i16]) -> Result<String, String> {
        if pcm.is_empty() || pcm.len() > 30 * RATE as usize {
            return Err(super::AUDIO.into());
        }
        self.send.send(wav(pcm)).map_err(|_| self.failure())?;
        self.wait(lab)
    }
    pub(super) fn transcribe(
        &self,
        lab: &dyn Check,
        pcm: &[i16],
    ) -> Result<(String, Option<u64>), String> {
        let line = self.request(lab, pcm)?;
        let (ms, text) = line.split_once('\t').ok_or_else(|| self.failure())?;
        let first = ms.parse::<u64>().map_err(|_| self.failure())?;
        if first > pcm.len() as u64 / 16 || (first > 0 && !self.model.ends_with("-live")) {
            return Err(self.failure());
        }
        Ok((text.trim().into(), (first > 0).then_some(first)))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn stub(script: &str, lab: &dyn Check) -> Result<Worker, String> {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script]);
        Worker::spawn(cmd, "tinyasr-live", lab)
    }
    #[test]
    fn filter_handles_pcm_and_rejects_bad_responses() {
        let bytes = wav(&[-1, 256]);
        assert_eq!(&bytes[4..8], &40u32.to_le_bytes());
        assert_eq!(&bytes[44..], &[255, 255, 0, 1]);
        let lab = Lab::default();
        assert!(stub("echo INVALID", &lab).is_err());
        let filter=stub(r#"echo READY; head -c 3244 >/dev/null; printf '100\tok\n'; head -c 3244 >/dev/null; printf '101\tlate\n'"#,&lab).unwrap();
        assert_eq!(
            filter.transcribe(&lab, &[0; 1600]).unwrap(),
            ("ok".into(), Some(100))
        );
        assert!(filter.transcribe(&lab, &[0; 1600]).is_err());
    }
    #[test]
    fn cancel_works_even_if_filter_stalls() {
        let lab = Lab::default();
        let filter = stub("echo READY; exec sleep 60", &lab).unwrap();
        lab.0.lock().unwrap().cancel = true;
        assert_eq!(
            filter.transcribe(&lab, &[0; 1600]).unwrap_err(),
            super::super::CANCEL
        );
    }
}
