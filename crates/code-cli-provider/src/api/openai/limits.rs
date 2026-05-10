//! Per-model context window and output token caps for OpenAI-compatible
//! deployments. Centralised here so adding a new model only touches one file.

pub(super) fn context_window(model: &str) -> u32 {
    match model {
        m if m.starts_with("gemini-3.1-flash-image") => 128_000,
        m if m.starts_with("gemini-3-pro-image") => 65_536,
        m if m.starts_with("gemini-3.1") => 1_048_576,
        m if m.starts_with("gemini-3-flash") => 1_048_576,
        m if m.starts_with("gemini-2.5-flash-image") => 65_536,
        m if m.starts_with("gemini-2.5") => 1_048_576,
        m if m.starts_with("gemini-2.0") => 1_048_576,
        m if m.starts_with("gpt-5.5") => 1_000_000,
        m if m.starts_with("gpt-5.4-mini") => 400_000,
        m if m.starts_with("gpt-5.4-nano") => 400_000,
        m if m.starts_with("gpt-5.4") => 1_000_000,
        m if m.starts_with("gpt-5.2-chat-latest") => 128_000,
        m if m.starts_with("gpt-5.2") => 400_000,
        m if m.starts_with("gpt-5.1") => 400_000,
        m if m.starts_with("gpt-5") => 400_000,
        m if m.starts_with("gpt-4o") => 128_000,
        m if m.starts_with("gpt-4-turbo") => 128_000,
        m if m.starts_with("gpt-4") => 8_192,
        m if m.starts_with("gpt-3.5") => 16_385,
        m if m.starts_with("o1") => 200_000,
        m if m.starts_with("o3") => 200_000,
        m if m.starts_with("o4") => 200_000,
        _ => 128_000,
    }
}

pub(super) fn max_output_tokens(model: &str) -> u32 {
    match model {
        m if m.starts_with("gemini-3.1-flash-image") => 32_768,
        m if m.starts_with("gemini-3-pro-image") => 32_768,
        m if m.starts_with("gemini-3.1-flash-tts") => 16_384,
        m if m.starts_with("gemini-3.1") => 65_536,
        m if m.starts_with("gemini-3-flash") => 65_536,
        m if m.starts_with("gemini-2.5-flash-image") => 32_768,
        m if m.starts_with("gemini-2.5") => 65_536,
        m if m.starts_with("gemini-2.0") => 8_192,
        m if m.starts_with("gpt-5.5") => 128_000,
        m if m.starts_with("gpt-5.4") => 128_000,
        m if m.starts_with("gpt-5.2-chat-latest") => 16_384,
        m if m.starts_with("gpt-5.2-pro") => 128_000,
        m if m.starts_with("gpt-5-pro") => 128_000,
        m if m.starts_with("gpt-5") => 128_000,
        m if m.starts_with("o1") => 100_000,
        m if m.starts_with("o3") => 100_000,
        m if m.starts_with("o4") => 100_000,
        m if m.starts_with("gpt-4o") => 16_384,
        m if m.starts_with("gpt-4-turbo") => 4_096,
        m if m.starts_with("gpt-3.5") => 4_096,
        _ => 16_384,
    }
}
