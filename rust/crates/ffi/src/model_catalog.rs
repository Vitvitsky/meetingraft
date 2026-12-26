//! Единый каталог для платформенных оболочек. Ключи остаются в хранилище ОС.
#[derive(uniffi::Record)]
pub struct FfiModelPreset {
    pub engine: String,
    pub model: String,
    pub base_url: String,
}

#[uniffi::export]
pub fn model_presets() -> Vec<FfiModelPreset> {
    [
        ("ollama", "gemma2", "http://127.0.0.1:11434"),
        ("lmStudio", "local-model", "http://127.0.0.1:1234"),
        ("openai_compat", "local-model", "http://127.0.0.1:8000"),
        ("openai", "gpt-4.1-mini", ""),
        ("claude", "claude-haiku-4-5", ""),
        ("gemini", "gemini-helium", ""),
        ("deepseek", "deepseek-flash", ""),
    ]
    .into_iter()
    .map(|(engine, model, url)| FfiModelPreset {
        engine: engine.into(),
        model: model.into(),
        base_url: url.into(),
    })
    .collect()
}

#[uniffi::export]
pub fn valid_model_address(engine: String, base_url: String) -> bool {
    model_presets().into_iter().any(|preset| {
        preset.engine == engine
            && if preset.base_url.is_empty() {
                base_url.is_empty()
            } else {
                postcall::validate_local_model_url(&base_url).is_ok()
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_presets_accept_a_custom_address() {
        for preset in model_presets() {
            assert!(valid_model_address(preset.engine.clone(), preset.base_url));
            assert!(!valid_model_address(
                preset.engine,
                "https://external.example".into()
            ));
        }
        assert!(!valid_model_address(
            "openai".into(),
            "http://localhost:9000".into()
        ));
        assert!(!valid_model_address("unknown".into(), String::new()));
    }
}
