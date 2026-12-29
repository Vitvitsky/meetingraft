use model_settings::{inventory, validate_server, Inventory, Settings};
use serde::Serialize;
use std::{io::Read, path::PathBuf, time::Duration};
use tauri::Manager;

#[derive(Serialize)]
pub(crate) struct State {
    settings: Settings,
    inventory: Inventory,
    external: Vec<String>,
    persisted: bool,
    lan: Option<crate::lan::Target>,
    keychain: bool,
    lan_error: Option<String>,
}

pub(crate) fn root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .data_dir()
        .map_err(|_| "Нет доступа к каталогу приложения")?
        .join("meetingraft"))
}

#[tauri::command]
pub(crate) fn model_settings_load(app: tauri::AppHandle) -> Result<State, String> {
    let root = root(&app)?;
    let saved = Settings::load(&root)?;
    let lan = crate::lan::target();
    Ok(State {
        keychain: cfg!(target_os = "macos"),
        lan_error: lan.as_ref().err().cloned(),
        lan: lan.unwrap_or_default(),
        persisted: saved.is_some(),
        settings: saved.unwrap_or_default(),
        inventory: inventory(&root),
        external: crate::lab::batch::installed(&root),
    })
}

#[tauri::command]
pub(crate) fn model_settings_save(
    app: tauri::AppHandle,
    settings: Settings,
) -> Result<State, String> {
    let path = root(&app)?;
    crate::lab::batch::validate(&path, &settings.batch)?;
    settings.save(&path)?;
    model_settings_load(app)
}

#[tauri::command]
pub(crate) async fn local_models(provider: String, url: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || discover(&provider, &url))
        .await
        .map_err(|_| "Ошибка запроса моделей")?
}

fn discover(provider: &str, url: &str) -> Result<Vec<String>, String> {
    validate_server(provider, url)?;
    let (path, key, field) = if provider == "ollama" {
        ("/api/tags", "models", "name")
    } else {
        ("/v1/models", "data", "id")
    };
    let response = local_http::client(url, Duration::from_secs(4))
        .map_err(|_| "Ошибка подключения")?
        .get(format!("{url}{path}"))
        .send()
        .map_err(|_| "Проверьте адрес и запуск сервера")?;
    if !response.status().is_success() {
        return Err(format!("Сервер вернул HTTP {}", response.status().as_u16()));
    }
    decode(response, key, field)
}

fn decode(input: impl Read, key: &str, field: &str) -> Result<Vec<String>, String> {
    let err = "Не удалось прочитать список моделей";
    let json: serde_json::Value = serde_json::from_reader(input.take(1 << 20)).map_err(|_| err)?;
    let mut list = json[key]
        .as_array()
        .ok_or(err)?
        .iter()
        .map(|m| {
            m[field]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 256)
                .map(String::from)
                .ok_or(err)
        })
        .collect::<Result<Vec<_>, _>>()?;
    list.sort();
    list.dedup();
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loopback_routes() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            thread,
        };
        for (provider, path, body) in [
            ("ollama", "/api/tags", r#"{"models":[{"name":"test"}]}"#),
            ("lmstudio", "/v1/models", r#"{"data":[{"id":"test"}]}"#),
            ("openai_compat", "/v1/models", r#"{"data":[{"id":"test"}]}"#),
        ] {
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", socket.local_addr().unwrap());
            let server = thread::spawn(move || {
                let (mut stream, _) = socket.accept().unwrap();
                let mut lines = BufReader::new(&stream).lines().map(Result::unwrap);
                assert_eq!(lines.next().unwrap(), format!("GET {path} HTTP/1.1"));
                for line in lines {
                    if line.is_empty() {
                        break;
                    }
                    assert!(!line.to_lowercase().starts_with("authorization:"));
                }
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            assert_eq!(discover(provider, &url).unwrap(), ["test"]);
            server.join().unwrap();
        }
    }

    #[test]
    fn catalogs() {
        assert_eq!(
            decode(&br#"{"models":[{"name":"a"}]}"#[..], "models", "name").unwrap(),
            ["a"]
        );
        assert_eq!(
            decode(&br#"{"data":[{"id":"b"}]}"#[..], "data", "id").unwrap(),
            ["b"]
        );
        assert!(decode(&br#"{"data":[{}]}"#[..], "data", "id").is_err());
        assert_eq!(
            discover("ollama", "https://example.org").unwrap_err(),
            local_http::LOCAL_ONLY
        );
    }
}
