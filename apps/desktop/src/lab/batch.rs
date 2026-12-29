//! Финал использует ту же нарезку по паузам и те же процессы, что Лаборатория.
use super::{external, pieces, samples, RATE};
use domain::TranscriptSegment;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};
use stt::{BatchTranscribeError as Error, BatchTranscriber};

pub(crate) fn installed(root: &Path) -> Vec<String> {
    external::available(root)
        .filter(|m| matches!(m.as_str(), "gigaam-v4" | "tinyasr"))
        .collect()
}
pub(crate) fn validate(root: &Path, model: &str) -> Result<(), String> {
    match model {
        "gigaam" => {
            Err("GigaAM v3 недоступна в редакторе. Выберите GigaAM v4, TinyASR или Whisper.".into())
        }
        "auto" | "whisper" => Ok(()),
        id if model_settings::WHISPER.contains(&id) || installed(root).iter().any(|m| m == id) => {
            Ok(())
        }
        _ => Err("Модель недоступна. Проверьте установку в Лаборатории.".into()),
    }
}
pub(crate) fn create(root: &Path, model: &str) -> Box<dyn BatchTranscriber> {
    Box::new(Local {
        root: root.into(),
        model: model.into(),
        worker: None,
    })
}
struct Local {
    root: PathBuf,
    model: String,
    worker: Option<external::Worker>,
}

struct Poll<'a>(RefCell<&'a mut dyn FnMut(f32) -> bool>, f32);
impl external::Check for Poll<'_> {
    fn check(&self) -> Result<(), String> {
        if self.0.borrow_mut()(self.1) {
            Ok(())
        } else {
            Err(super::CANCEL.into())
        }
    }
}
fn failure(message: String) -> Error {
    if message == super::CANCEL {
        Error::Cancelled
    } else {
        Error::Decode(message)
    }
}
impl BatchTranscriber for Local {
    fn transcribe_all(
        &mut self,
        pcm: &[i16],
        rate: u32,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Vec<TranscriptSegment>, Error> {
        if rate != RATE {
            return Err(Error::Decode(super::AUDIO.into()));
        }
        if !progress(0.) {
            return Err(Error::Cancelled);
        }
        let mut poll = Poll(RefCell::new(progress), 0.);
        if self.worker.is_none() {
            self.worker = Some(
                external::Worker::open(&self.root, &self.model, "ru", &poll).map_err(failure)?,
            );
        }
        let worker = self.worker.as_ref().unwrap();
        let parts = pieces(pcm);
        let mut result = Vec::new();
        for (i, p) in parts.iter().enumerate() {
            poll.1 = i as f32 / parts.len() as f32;
            external::Check::check(&poll).map_err(failure)?;
            let (text, _) = worker
                .transcribe(&poll, samples(pcm, RATE, p))
                .map_err(failure)?;
            if !text.is_empty() {
                result.push(TranscriptSegment::new(p.start_ms, p.end_ms, text));
            }
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_or_live_models_do_not_fall_back() {
        let root = tempfile::tempdir().unwrap();
        for model in ["gigaam", "gigaam-v4", "tinyasr", "tinyasr-live", "../x"] {
            assert!(validate(root.path(), model).is_err());
        }
        assert!(validate(root.path(), "large-v3-turbo").is_ok());
        let mut engine = create(root.path(), "tinyasr");
        assert!(matches!(
            engine.transcribe_all(&[0; 800], RATE, &mut |_| false),
            Err(Error::Cancelled)
        ));
    }
}
