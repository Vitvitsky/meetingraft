//! Только разовый запрос итогов по явному подтверждению пользователя.
//! Локальные клиенты и фоновый пересбор сюда не обращаются.
use reqwest::blocking::{Client, Request};
use serde::Deserialize;
use std::time::Duration;

fn endpoint(provider: &str) -> Option<&'static str> {
    match provider {
        "openai" => Some("https://api.openai.com/v1/chat/completions"),
        "claude" => Some("https://api.anthropic.com/v1/chat/completions"),
        "gemini" => {
            Some("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions")
        }
        "deepseek" => Some("https://api.deepseek.com/chat/completions"),
        _ => None,
    }
}

fn request(
    client: &Client,
    provider: &str,
    model: &str,
    key: &str,
    system: &str,
    user: &str,
) -> Result<Request, String> {
    let url = endpoint(provider).ok_or("Неизвестный облачный сервис")?;
    if key.trim().is_empty() || model.trim().is_empty() {
        return Err("Укажите модель и API-ключ в настройках".into());
    }
    let body = serde_json::json!({
        "model": model.trim(),
        "max_tokens": 8192,
        "messages": [{"role":"system","content":system},{"role":"user","content":user}]
    });
    client
        .post(url)
        .bearer_auth(key.trim())
        .json(&body)
        .build()
        .map_err(|_| "Проверьте формат API-ключа".into())
}

#[derive(Deserialize)]
struct Reply {
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    message: Message,
    finish_reason: Option<String>,
}
#[derive(Deserialize)]
struct Message {
    content: String,
}

fn answer(reply: Reply) -> Result<String, String> {
    let choice = reply
        .choices
        .into_iter()
        .next()
        .ok_or("Пустой ответ модели")?;
    if choice.finish_reason.as_deref() != Some("stop") || choice.message.content.trim().is_empty() {
        return Err("Модель не завершила ответ. Итоги не сохранены".into());
    }
    Ok(choice.message.content)
}

pub fn cloud_completion(
    provider: &str,
    model: &str,
    key: &str,
    system: &str,
    user: &str,
) -> Result<String, String> {
    let client = Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| "Не удалось создать HTTPS-клиент")?;
    let request = request(&client, provider, model, key, system, user)?;
    let response = client
        .execute(request)
        .map_err(|_| "Ошибка соединения с облачным сервисом")?;
    // Тело ошибки провайдера может содержать входной текст или часть ключа.
    if !response.status().is_success() {
        return Err(format!(
            "Облачный сервис вернул HTTP {}",
            response.status().as_u16()
        ));
    }
    answer(
        response
            .json()
            .map_err(|_| "Не удалось прочитать ответ модели")?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_fixed_https_hosts_and_authorization_header() {
        let c = Client::new();
        for (provider, host) in [
            ("openai", "api.openai.com"),
            ("claude", "api.anthropic.com"),
            ("gemini", "generativelanguage.googleapis.com"),
            ("deepseek", "api.deepseek.com"),
        ] {
            let r = request(&c, provider, "model", "test-secret", "system", "sample").unwrap();
            assert_eq!(r.url().host_str(), Some(host));
            assert_eq!(r.url().scheme(), "https");
            assert!(r.url().query().is_none());
            assert_eq!(r.headers()["authorization"], "Bearer test-secret");
            let body = std::str::from_utf8(r.body().unwrap().as_bytes().unwrap()).unwrap();
            assert!(!body.contains("test-secret"));
            assert!(body.contains("sample"));
        }
        assert!(request(&c, "https://outside.invalid", "m", "k", "s", "u").is_err());
        assert!(request(&c, "openai", "m", " ", "s", "u").is_err());
    }

    #[test]
    fn partial_response_is_not_a_completed_artifact() {
        let parse = |reason: &str| {
            answer(serde_json::from_value(serde_json::json!({"choices":[{"message":{"content":"ok"},"finish_reason":reason}]})).unwrap())
        };
        assert_eq!(parse("stop").unwrap(), "ok");
        assert!(parse("length").is_err());
    }
}
