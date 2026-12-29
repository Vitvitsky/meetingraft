//! Один файл назначений для Desktop и основного клиента. Не открывает SQLite.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const FILE: &str = "model-profiles-v1.json";
const INVALID: &str = "Не удалось прочитать model-profiles-v1.json. Проверьте формат настроек.";
const WRITE_ERROR: &str = "Не удалось сохранить настройки моделей";
pub const WHISPER: [&str; 3] = ["base", "small", "large-v3-turbo"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub url: String,
    pub model: String,
}

impl Profile {
    pub fn engine(&self) -> &'static str {
        if self.provider == "ollama" {
            "ollama"
        } else {
            "openai_compat"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub live: String,
    pub batch: String,
    pub post: Option<String>,
    pub profiles: Vec<Profile>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            live: "auto".into(),
            batch: "auto".into(),
            post: None,
            profiles: vec![],
        }
    }
}

#[derive(Serialize)]
pub struct Inventory {
    pub whisper: Vec<String>,
    pub gigaam: bool,
    pub automatic: Option<String>,
}

fn present(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub fn inventory(root: &Path) -> Inventory {
    let whisper = WHISPER
        .into_iter()
        .filter(|id| stt::resolve_whisper_model(root, Some(id)).is_some_and(|p| present(&p)))
        .map(str::to_owned)
        .collect();
    let gigaam = stt::resolve_gigaam_models(root).is_ok_and(|m| {
        [m.encoder, m.decoder, m.joiner, m.tokens]
            .iter()
            .all(|p| present(p))
    });
    let automatic = stt::resolve_whisper_model(root, None)
        .filter(|p| present(p))
        .and_then(|p| p.file_name()?.to_str().map(str::to_owned));
    Inventory {
        whisper,
        gigaam,
        automatic,
    }
}

pub fn validate_server(provider: &str, url: &str) -> Result<(), &'static str> {
    if !matches!(provider, "ollama" | "lmstudio" | "openai_compat") {
        return Err("Неизвестный тип сервера");
    }
    local_http::validate(url)?;
    if url.ends_with('/')
        || url.ends_with("/v1")
        || url.ends_with("/api")
        || url.trim() != url
        || url.chars().any(char::is_control)
        || url.len() > 512
    {
        return Err("Укажите базовый адрес без конечного слеша, /v1 или /api");
    }
    Ok(())
}

impl Settings {
    pub fn active(&self) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| Some(&p.id) == self.post.as_ref())
    }

    pub fn batch_selection(&self) -> (&str, &str) {
        match self.batch.as_str() {
            "auto" => ("auto", "auto"),
            "whisper" => ("whisper", "auto"),
            "gigaam" => ("gigaam", "auto"),
            "tinyasr" | "gigaam-v4" | "hybrid-v4-turbo" => ("external", &self.batch),
            id => ("whisper", id),
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.live != "auto" && !WHISPER.contains(&self.live.as_str()) {
            return Err("Недоступная модель субтитров");
        }
        if self.batch_selection().0 == "whisper"
            && self.batch != "whisper"
            && !WHISPER.contains(&self.batch.as_str())
        {
            return Err("Недоступная модель финальной расшифровки");
        }
        if self.post.is_some() && self.active().is_none() {
            return Err("Выберите профиль постобработки");
        }
        if self.profiles.len() > 100 {
            return Err("Слишком много профилей");
        }
        for (i, p) in self.profiles.iter().enumerate() {
            validate_server(&p.provider, &p.url)?;
            for field in [&p.id, &p.name, &p.model] {
                if field.is_empty()
                    || field.trim() != field
                    || field.chars().any(char::is_control)
                    || field.len() > 256
                {
                    return Err("Укажите название и ID модели без лишних пробелов");
                }
            }
            if self.profiles[..i].iter().any(|other| {
                other.id == p.id
                    || other.name.to_lowercase() == p.name.to_lowercase()
                    || (other.engine() == p.engine()
                        && other.model == p.model
                        && other.url == p.url)
            }) {
                return Err("Название или подключение уже используется");
            }
        }
        Ok(())
    }

    pub fn load(root: &Path) -> Result<Option<Self>, &'static str> {
        let data = match fs::read(root.join(FILE)) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(INVALID),
        };
        let settings: Self = serde_json::from_slice(&data).map_err(|_| INVALID)?;
        settings.validate()?;
        Ok(Some(settings))
    }

    pub fn save(&self, root: &Path) -> Result<(), &'static str> {
        self.validate()?;
        let found = inventory(root);
        for id in [&self.live, &self.batch] {
            if WHISPER.contains(&id.as_str()) && !found.whisper.contains(id)
                || id == "gigaam" && !found.gigaam
            {
                return Err("Файлы выбранной модели отсутствуют. Обновите список.");
            }
        }
        fs::create_dir_all(root).map_err(|_| WRITE_ERROR)?;
        let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(|_| WRITE_ERROR)?;
        let data = serde_json::to_vec_pretty(self).map_err(|_| WRITE_ERROR)?;
        tmp.write_all(&data)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|_| WRITE_ERROR)?;
        tmp.persist(root.join(FILE)).map_err(|_| WRITE_ERROR)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile(id: &str) -> Profile {
        Profile {
            id: id.into(),
            name: id.into(),
            provider: "ollama".into(),
            url: "http://127.0.0.1:11434".into(),
            model: id.into(),
        }
    }

    #[test]
    fn independent_assignments_and_atomic_rejection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(Settings::load(root), Ok(None));
        fs::create_dir(root.join("models")).unwrap();
        for name in [
            "ggml-base.bin",
            "ggml-small.bin",
            "ggml-large-v3-turbo.bin.partial",
        ] {
            fs::write(root.join("models").join(name), b"test").unwrap();
        }
        let mut s = Settings {
            live: "base".into(),
            batch: "small".into(),
            post: Some("b".into()),
            profiles: vec![profile("a"), profile("b")],
        };
        s.save(root).unwrap();
        let saved = Settings::load(root).unwrap().unwrap();
        assert_eq!(s, saved);
        assert_eq!(saved.batch_selection(), ("whisper", "small"));
        assert_eq!(saved.active().unwrap().model, "b");
        s.live = "gigaam".into();
        assert!(s.save(root).is_err());
        s.live = "large-v3-turbo".into();
        assert!(s.save(root).is_err());
        s.live = "base".into();
        s.profiles.pop();
        assert!(s.save(root).is_err());
        assert_eq!(Settings::load(root).unwrap().unwrap(), saved);
    }

    #[test]
    fn external_batch_does_not_change_live_or_post() {
        let dir = tempfile::tempdir().unwrap();
        for model in ["gigaam-v4", "tinyasr", "hybrid-v4-turbo"] {
            let config = Settings {
                batch: model.into(),
                ..Settings::default()
            };
            config.save(dir.path()).unwrap();
            let saved = Settings::load(dir.path()).unwrap().unwrap();
            assert_eq!(saved.batch_selection(), ("external", model));
            assert_eq!(saved.live, "auto");
            assert!(saved.active().is_none());
            assert!(
                Settings {
                    live: model.into(),
                    ..saved
                }
                .save(dir.path())
                .is_err()
            );
        }
    }

    #[test]
    fn validates_local_profiles() {
        let mut s = Settings::default();
        for url in [
            "https://example.org",
            "http://user:token@localhost",
            "http://localhost:1234/v1",
            "http://127.0.0.1?key=x",
        ] {
            assert!(validate_server("ollama", url).is_err());
        }
        for kind in ["lmstudio", "openai_compat"] {
            assert!(validate_server(kind, "http://localhost:1234").is_ok());
        }
        s.profiles = vec![profile("one"), profile("one")];
        assert!(s.validate().is_err());
        s.profiles.clear();
        s.batch = "gigaam".into();
        assert_eq!(s.batch_selection(), ("gigaam", "auto"));
        assert_eq!(s.active(), None);
    }
}
