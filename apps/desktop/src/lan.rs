//! Ключ и адрес хранятся вместе в связке ключей. В WebView уходит только адрес и модель.
use postcall::{
    lan::{validate_lan_origin, LanChat},
    LlmClient, LlmError,
};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const SERVICE: &str = "dev.meetingraft.desktop.lan.v1";
const ACCOUNT: &str = "openai-compatible";
const ERROR: &str = "Не удалось прочитать или изменить сетевой профиль в связке ключей";
const CHANGED: &str = "Сетевой профиль изменился. Откройте диалог заново.";

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Target {
    url: String,
    model: String,
}
#[derive(Serialize, Deserialize)]
struct Secret {
    #[serde(flatten)]
    target: Target,
    key: String,
}
impl Secret {
    fn validate(&self) -> Result<(), String> {
        if !validate_lan_origin(&self.target.url) {
            return Err(
                "Укажите частный IPv4 и порт без /v1, например https://192.168.1.2:8001".into(),
            );
        }
        let model = &self.target.model;
        if model.is_empty()
            || model.len() > 180
            || !model
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
        {
            return Err("Проверьте ID модели".into());
        }
        if self.key.is_empty()
            || self.key.len() > 512
            || !self
                .key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
        {
            return Err("Введите Bearer-ключ без префикса".into());
        }
        Ok(())
    }
    fn public(&self) -> Target {
        self.target.clone()
    }
}

fn read() -> Result<Option<Secret>, String> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let out = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
        .output()
        .map_err(|_| ERROR)?;
    if out.status.code() == Some(44) {
        return Ok(None);
    }
    if !out.status.success() {
        return Err(ERROR.into());
    }
    let secret: Secret = serde_json::from_slice(&out.stdout).map_err(|_| ERROR)?;
    secret.validate()?;
    Ok(Some(secret))
}
pub(crate) fn target() -> Result<Option<Target>, String> {
    Ok(read()?.map(|s| s.public()))
}

#[tauri::command]
pub(crate) fn lan_configure(target: Option<Target>, key: String) -> Result<Option<Target>, String> {
    if !cfg!(target_os = "macos") {
        return Err(ERROR.into());
    }
    let Some(target) = target else {
        let out = Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", SERVICE, "-a", ACCOUNT])
            .output()
            .map_err(|_| ERROR)?;
        if !out.status.success() {
            return Err(ERROR.into());
        }
        return Ok(None);
    };
    let secret = Secret { target, key };
    secret.validate()?;
    // Команда фиксирована, данные только в hex через stdin, никогда в argv.
    let bytes = serde_json::to_vec(&secret).map_err(|_| ERROR)?;
    let mut child = Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ERROR)?;
    let mut input = child.stdin.take().ok_or(ERROR)?;
    let mut command = format!("add-generic-password -s {SERVICE} -a {ACCOUNT} -U -X ");
    use std::fmt::Write as _;
    for byte in bytes {
        write!(command, "{byte:02x}").map_err(|_| ERROR)?;
    }
    let written = writeln!(input, "{command}");
    drop(input);
    if !child.wait().map_err(|_| ERROR)?.success() || written.is_err() {
        return Err(ERROR.into());
    }
    let current = read()?.ok_or(ERROR)?;
    if current.target != secret.target || current.key != secret.key {
        return Err(ERROR.into());
    }
    Ok(Some(current.public()))
}

fn send(secret: Secret, confirmed: &Target, system: &str, user: &str) -> Result<String, String> {
    if &secret.target != confirmed {
        return Err(CHANGED.into());
    }
    LanChat {
        origin: &secret.target.url,
        model: &secret.target.model,
        token: &secret.key,
    }
    .complete(system, user)
    .map_err(|e| match e {
        LlmError::Http {
            status: 401 | 403, ..
        } => "Проверьте Bearer-ключ и права доступа".into(),
        LlmError::Http { status, .. } => format!("Сетевой сервер вернул HTTP {status}"),
        _ => e.to_string(),
    })
}

#[tauri::command]
pub(crate) async fn lan_generate(
    app: tauri::AppHandle,
    source: crate::summaries::Source,
    confirmed: Target,
) -> Result<String, String> {
    let dir = crate::models::root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let secret = read()?.ok_or(CHANGED)?;
        let (system, user) = crate::summaries::prompts(&dir, &source)?;
        send(secret, &confirmed, &system, &user)
    })
    .await
    .map_err(|_| "Не удалось выполнить сетевой запрос")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_is_public_but_key_stays_private() {
        let secret = Secret {
            target: Target {
                url: "http://10.0.0.1:8001".into(),
                model: "demo".into(),
            },
            key: "private-test-key".into(),
        };
        secret.validate().unwrap();
        let mut target = secret.public();
        assert!(!serde_json::to_string(&target)
            .unwrap()
            .contains("private-test-key"));
        target.model = "changed".into();
        assert_eq!(send(secret, &target, "", "").unwrap_err(), CHANGED);
    }
    #[test]
    #[ignore = "Явный запуск с настроенным сервером и синтетическим текстом"]
    fn configured_server() {
        let secret = read().unwrap().unwrap();
        let target = secret.public();
        let result = send(
            secret,
            &target,
            "Ответь одним коротким предложением на русском.",
            "Решили перенести демонстрацию на пятницу. На какой день перенесли демонстрацию?",
        )
        .unwrap();
        assert!(result.to_lowercase().contains("пятниц"));
    }
}
