//! Только явно выбранный сетевой профиль. Обычные клиенты остаются на loopback.
use crate::{LlmClient, LlmError};
use reqwest::blocking::Client;
use std::{net::SocketAddrV4, time::Duration};

pub fn validate_lan_origin(origin: &str) -> bool {
    let Some(address) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    let Ok(addr) = address.parse::<SocketAddrV4>() else {
        return false;
    };
    addr.ip().is_private() && addr.port() != 0 && addr.to_string() == address
}

pub struct LanChat<'a> {
    pub origin: &'a str,
    pub model: &'a str,
    pub token: &'a str,
}

impl LlmClient for LanChat<'_> {
    fn complete(&self, system: &str, user: &str) -> Result<String, LlmError> {
        if !validate_lan_origin(self.origin)
            || self.token.trim().is_empty()
            || self.model.trim().is_empty()
        {
            return Err(LlmError::NotConfigured);
        }
        let failure = |e: reqwest::Error| {
            if e.is_timeout() {
                LlmError::Timeout { seconds: 600 }
            } else {
                LlmError::Transport("Нет ответа от сервера в локальной сети".into())
            }
        };
        let response=Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(600)).connect_timeout(Duration::from_secs(8))
            .build().map_err(failure)?
            .post(format!("{}/v1/chat/completions",self.origin)).bearer_auth(self.token)
            .json(&serde_json::json!({"model":self.model,"messages":[{"role":"system","content":system},{"role":"user","content":user}],"temperature":0.7,"max_tokens":4096,"stream":false}))
            .send().map_err(failure)?;
        if !response.status().is_success() {
            return Err(LlmError::Http {
                status: response.status().as_u16(),
                body: String::new(),
            });
        }
        let json: serde_json::Value = response.json().map_err(failure)?;
        parse(&json)
    }
}

fn parse(json: &serde_json::Value) -> Result<String, LlmError> {
    let choice = &json["choices"][0];
    if choice["finish_reason"] == "length" {
        return Err(LlmError::Transport(
            "Ответ обрезан. Попросите более короткий документ.".into(),
        ));
    }
    choice["message"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or(LlmError::EmptyResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_private_ipv4_with_explicit_port() {
        for addr in [
            "http://10.1.2.3:8001",
            "https://172.16.0.2:443",
            "http://192.168.10.1:8000",
        ] {
            assert!(validate_lan_origin(addr));
        }
        for addr in [
            "http://127.0.0.1:8001",
            "http://192.168.1.2:0",
            "http://10.1.2.3:80@evil",
            "http://10.1.2.3:80/x",
            "http://169.254.169.254:80",
            "http://172.32.0.1:80",
            "https://example.org:443",
            "http://8.8.8.8:80",
            "http://192.168.1.2:80?x",
        ] {
            assert!(!validate_lan_origin(addr));
        }
    }
    #[test]
    fn rejects_incomplete_output() {
        let mut r = serde_json::json!({"choices":[{"message":{"content":" Готово "},"finish_reason":"stop"}]});
        assert_eq!(parse(&r).unwrap(), "Готово");
        r["choices"][0]["finish_reason"] = "length".into();
        assert!(parse(&r).is_err());
        assert!(parse(&serde_json::json!({})).is_err());
    }
}
