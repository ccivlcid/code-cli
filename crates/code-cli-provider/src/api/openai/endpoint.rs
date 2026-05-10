/// Resolve the chat completions URL for the configured base URL.
///
/// Honours OpenAI-compatible deployments (Ollama, vLLM, generativelanguage)
/// that expose their own API prefix instead of OpenAI's `/v1`.
pub(super) fn chat_completions_url_for_base(base_url: &str) -> String {
    if base_url.ends_with("/chat/completions") {
        base_url.to_string()
    } else if base_url_includes_api_prefix(base_url) {
        format!("{base_url}/chat/completions")
    } else {
        format!("{base_url}/v1/chat/completions")
    }
}

fn base_url_includes_api_prefix(base_url: &str) -> bool {
    if base_url.ends_with("/chat/completions") {
        return true;
    }
    base_url.ends_with("/v1") || base_url.ends_with("/v1beta") || base_url.ends_with("/openai")
}

/// Resolve the `/models` listing URL for the configured base URL.
///
/// Mirrors [`chat_completions_url_for_base`] but uses `/models` so that
/// OpenAI-compatible deployments (Ollama, vLLM, Gemini OpenAI-compat, custom
/// gateways) all hit the right path regardless of their API prefix.
pub(super) fn models_url_for_base(base_url: &str) -> String {
    if base_url.ends_with("/models") {
        return base_url.to_string();
    }
    if base_url_includes_api_prefix(base_url) {
        return format!("{base_url}/models");
    }
    format!("{base_url}/v1/models")
}

#[cfg(test)]
mod tests {
    use super::chat_completions_url_for_base;

    #[test]
    fn chat_completions_url_keeps_openai_compatible_prefixes() {
        assert_eq!(
            chat_completions_url_for_base(
                "https://generativelanguage.googleapis.com/v1beta/openai"
            ),
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        );
        assert_eq!(
            chat_completions_url_for_base("http://localhost:11434/v1"),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn chat_completions_url_adds_v1_for_provider_roots() {
        assert_eq!(
            chat_completions_url_for_base("https://api.openai.com"),
            "https://api.openai.com/v1/chat/completions"
        );
    }
}
