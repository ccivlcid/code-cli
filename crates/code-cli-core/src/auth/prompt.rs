use super::api_key::has_claude_cli_oauth_only;

pub fn validate_api_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("API key is empty.".to_string());
    }
    if key.len() < 10 {
        return Err("API key is too short.".to_string());
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "API key contains invalid characters. Only alphanumeric, dashes, and underscores are allowed."
                .to_string(),
        );
    }
    Ok(())
}

pub fn key_format_hint(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "sk-ant-...",
        "openai" => "sk-...",
        "gemini" => "AIza...",
        "cursor" => "cur-...",
        "custom" => "(optional; required only if your endpoint needs one)",
        _ => "(your API key)",
    }
}

pub fn key_url(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "https://console.anthropic.com/settings/keys",
        "openai" => "https://platform.openai.com/api-keys",
        "gemini" => "https://aistudio.google.com/apikey",
        "cursor" => "https://cursor.com/settings",
        "custom" => "(check your provider's documentation)",
        _ => "(check your provider's documentation)",
    }
}

pub fn default_env_var(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "ANTHROPIC_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "gemini" => "GEMINI_API_KEY",
        "cursor" => "CURSOR_API_KEY",
        "custom" => "CUSTOM_API_KEY",
        _ => "API_KEY",
    }
}

/// Providers that may run without any API key but still accept one when present.
pub fn is_optional_key_provider(provider: &str) -> bool {
    provider == "custom"
}

pub fn prompt_api_key(provider: &str) -> std::io::Result<String> {
    use std::io::{self, IsTerminal, Write};

    if !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "Cannot prompt for API key: stdin is not a terminal",
        ));
    }

    println!();
    println!("  API key not found for provider '{}'.", provider);
    println!("  Get one at: {}", key_url(provider));
    println!();
    print!("  Enter your API key ({}): ", key_format_hint(provider));
    io::stdout().flush()?;

    let mut key = String::new();
    io::stdin().read_line(&mut key)?;
    let key = key.trim().to_string();

    if key.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "No key entered",
        ));
    }

    Ok(key)
}

pub fn prompt_save_to_config() -> std::io::Result<bool> {
    use std::io::{self, IsTerminal, Write};

    if !io::stdin().is_terminal() {
        return Ok(false);
    }

    print!("  Save to config file (~/.code-cli/config.toml)? [Y/n]: ");
    io::stdout().flush()?;

    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let answer = answer.trim().to_lowercase();

    Ok(answer.is_empty() || answer == "y" || answer == "yes")
}

pub fn print_missing_key_error(provider: &str) {
    let env_var = default_env_var(provider);
    let hint = key_format_hint(provider);
    let url = key_url(provider);

    eprintln!("Error: API key not found for provider '{}'.", provider);
    eprintln!();

    if provider == "anthropic" && has_claude_cli_oauth_only() {
        eprintln!("  Note: Claude CLI is logged in, but OAuth tokens cannot be used");
        eprintln!("  with the Anthropic API directly. You need a separate API key.");
        eprintln!();
    }

    eprintln!("  Option 1: Set environment variable");
    eprintln!("    export {}={}", env_var, hint);
    eprintln!();
    eprintln!("  Option 2: Add to config file (~/.code-cli/config.toml)");
    eprintln!("    [provider.{}]", provider);
    eprintln!("    api_key = \"{}\"", hint);
    eprintln!();
    eprintln!("  Get your key at: {}", url);
}
