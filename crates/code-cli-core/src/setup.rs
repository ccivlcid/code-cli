use std::io::{self, IsTerminal, Write};

use crate::config::{AppConfig, KNOWN_PROVIDERS, ProviderEntry};

/// First-run setup wizard.
///
/// Runs when no config file exists and stdin is a terminal.
/// Flow: welcome -> provider -> connection mode -> API key -> model -> language -> save
pub fn run_setup_wizard() -> anyhow::Result<AppConfig> {
    if !io::stdin().is_terminal() {
        anyhow::bail!(
            "First-run setup requires an interactive terminal.\n\
             Run 'code-cli' in a terminal, or create ~/.code-cli/config.toml manually."
        );
    }

    print_banner();

    // 1. Provider selection
    let provider = select_provider()?;

    // 2. Connection mode (CLI or API)
    let (mode, api_key) = select_mode(&provider)?;

    // 3. Model selection
    let model = select_model(&provider, &mode)?;

    // 4. Custom Endpoint URL
    let base_url = if provider == "custom" {
        Some(prompt_base_url_interactive()?)
    } else {
        None
    };

    // 5. Language selection
    let language = select_language()?;

    // 6. Build and save config
    let mut config = AppConfig::default();
    config.provider.default = provider.clone();
    config.tui.language = language;

    let entry = config.provider.get_or_create(&provider);
    entry.mode = mode.clone();
    entry.model = model.clone();
    if mode == "api"
        && let Some(key) = api_key
    {
        entry.api_key = Some(key);
    }
    if let Some(url) = base_url {
        entry.base_url = Some(url);
    }

    config.save()?;
    let _ = crate::init::init_user_dir();

    println!();
    println!("  Configuration saved to ~/.code-cli/config.toml");
    println!("  Global skills directory ready at ~/.code-cli/skills/");
    println!("  You can change settings anytime with /model, /provider, /language");
    println!();

    Ok(config)
}

fn print_banner() {
    println!();
    println!("  code-cli");
    println!("  Let's set up your configuration.");
    println!();
}

fn select_provider() -> anyhow::Result<String> {
    println!("  Select a provider:");
    println!();
    println!("    [1] Claude    (Anthropic)        - recommended");
    println!("    [2] ChatGPT   (OpenAI)");
    println!("    [3] Google    (Gemini)");
    println!("    [4] Cursor");
    println!("    [5] Custom Endpoint (local model server, GLM, vLLM, OpenRouter, ...)");
    println!();

    loop {
        print!("  Choice [1]: ");
        io::stdout().flush()?;

        let input = read_line_trimmed();

        let provider = match input.as_str() {
            "1" | "anthropic" | "claude" | "" => "anthropic",
            "2" | "openai" | "chatgpt" | "gpt" | "codex" => "openai",
            "3" | "gemini" | "google" => "gemini",
            "4" | "cursor" => "cursor",
            "5" | "custom" | "glm" => "custom",
            _ => {
                println!("  Invalid choice. Enter 1-5.");
                continue;
            }
        };

        if !KNOWN_PROVIDERS.contains(&provider) {
            println!("  Unknown provider.");
            continue;
        }

        return Ok(provider.to_string());
    }
}

fn select_mode(provider: &str) -> anyhow::Result<(String, Option<String>)> {
    if provider == "custom" {
        println!();
        println!("  Custom Endpoint mode.");
        let key = prompt_optional_api_key_interactive(provider)?;
        return Ok(("api".to_string(), key));
    }

    let cli_binary = cli_binary_for(provider);
    let cli_available = check_cli_installed(cli_binary);

    println!();
    println!("  Connection mode:");
    println!();

    if cli_available {
        println!(
            "    [1] CLI  - uses '{}' CLI (detected)  [recommended]",
            cli_binary
        );
        println!("        No API key needed. Uses the CLI's own login.");
    } else {
        println!("    [1] CLI  - uses '{}' CLI (not found)", cli_binary);
        println!("        Install and login first: {} login", cli_binary);
    }
    println!();
    println!("    [2] API  - direct API calls (needs an API key)");
    println!();

    let default = if cli_available || provider == "openai" {
        "1"
    } else {
        "2"
    };

    loop {
        print!("  Choice [{}]: ", default);
        io::stdout().flush()?;

        let input = read_line_trimmed();
        let choice = if input.is_empty() {
            default
        } else {
            input.as_str()
        };

        match choice {
            "1" | "cli" => {
                if !cli_available {
                    println!();
                    println!("  '{}' CLI is not installed.", cli_binary);
                    println!(
                        "  Install it first, then re-run 'code-cli'. Or choose [2] to use an API key."
                    );
                    println!();
                    continue;
                }
                return Ok(("cli".to_string(), None));
            }
            "2" | "api" => {
                let key = prompt_api_key_interactive(provider)?;
                return Ok(("api".to_string(), Some(key)));
            }
            _ => {
                println!("  Invalid choice. Enter 1 or 2.");
            }
        }
    }
}

fn select_model(provider: &str, mode: &str) -> anyhow::Result<String> {
    let default_model = match (provider, mode) {
        ("openai", "api") => "gpt-5.5".to_string(),
        ("openai", "cli") => String::new(),
        _ => ProviderEntry::default_for(provider).model,
    };

    println!();
    println!("  Default model:");

    // Show suggestions per provider
    match provider {
        "anthropic" => {
            println!("    claude-sonnet-4-6  [default, recommended]");
            println!("    claude-opus-4-7");
            println!("    claude-haiku-4-5");
            println!("    claude-opus-4-6");
            println!("    claude-opus-4-1-20250805");
        }
        "openai" if mode == "cli" => {
            println!("    <empty>  [default, Codex CLI configured model]");
            println!("    gpt-5.5");
            println!("    gpt-5.4");
            println!("    gpt-5.4-mini");
            println!("    gpt-5.2-codex");
            println!("    gpt-5.2");
            println!("    gpt-5.1-codex-max");
            println!("    gpt-5.1-codex");
            println!("    gpt-5-codex");
        }
        "openai" => {
            println!("    gpt-5.5  [default, recommended]");
            println!("    gpt-5.4");
            println!("    gpt-5.4-mini");
            println!("    gpt-5.4-nano");
            println!("    gpt-5.2");
            println!("    gpt-5.2-codex");
            println!("    gpt-5.2-chat-latest");
            println!("    gpt-5-mini");
            println!("    gpt-5-nano");
            println!("    gpt-4.1");
        }
        "gemini" => {
            println!("    gemini-3.1-pro-preview  [default, recommended]");
            println!("    gemini-3.1-pro-preview-customtools");
            println!("    gemini-3-flash-preview");
            println!("    gemini-3.1-flash-lite-preview");
            println!("    gemini-2.5-pro");
            println!("    gemini-2.5-flash");
            println!("    gemini-2.5-flash-lite");
        }
        "cursor" => {
            println!("    cursor  [default]");
        }
        "custom" => {
            println!("    qwen3:latest");
            println!("    qwen2.5-coder:latest");
            println!("    glm4:latest");
            println!("    llama3.3:latest");
            println!("    llama3.2:latest");
            println!("    llama3.1:latest");
        }
        _ => {}
    }

    println!();
    let default_label = if default_model.is_empty() {
        if provider == "openai" && mode == "cli" {
            "Codex CLI default"
        } else {
            "none"
        }
    } else {
        default_model.as_str()
    };
    print!("  Model [{}]: ", default_label);
    io::stdout().flush()?;

    let input = read_line_trimmed();
    if input.is_empty() {
        Ok(default_model)
    } else {
        Ok(input)
    }
}

fn select_language() -> anyhow::Result<String> {
    println!();
    println!("  Response language:");
    println!();
    println!("    [1] English           [default]");
    println!("    [2] Korean");
    println!("    [3] Japanese");
    println!("    [4] Chinese");
    println!("    [5] Spanish");
    println!("    [6] French");
    println!("    [7] Deutsch (German)");
    println!();

    loop {
        print!("  Choice [1]: ");
        io::stdout().flush()?;

        let input = read_line_trimmed();

        let lang = match input.as_str() {
            "1" | "en" | "english" | "" => "en",
            "2" | "ko" | "korean" => "ko",
            "3" | "ja" | "japanese" => "ja",
            "4" | "zh" | "chinese" => "zh",
            "5" | "es" | "spanish" => "es",
            "6" | "fr" | "french" => "fr",
            "7" | "de" | "german" => "de",
            _ => {
                println!("  Invalid choice. Enter 1-7.");
                continue;
            }
        };

        return Ok(lang.to_string());
    }
}

fn prompt_api_key_interactive(provider: &str) -> anyhow::Result<String> {
    let url = crate::auth::key_url(provider);
    let hint = crate::auth::key_format_hint(provider);

    println!();
    println!("  Get your API key at: {}", url);

    loop {
        print!("  API key ({}): ", hint);
        io::stdout().flush()?;

        let key = read_line_trimmed();

        if key.is_empty() {
            println!("  Key cannot be empty.");
            continue;
        }

        if let Err(e) = crate::auth::validate_api_key(&key) {
            println!("  Invalid key: {}", e);
            continue;
        }

        return Ok(key);
    }
}

fn prompt_optional_api_key_interactive(provider: &str) -> anyhow::Result<Option<String>> {
    let url = crate::auth::key_url(provider);
    let hint = crate::auth::key_format_hint(provider);

    println!();
    println!("  API key is optional for custom endpoints.");
    println!("  Provider docs: {}", url);

    loop {
        print!("  API key [{}; blank for none]: ", hint);
        io::stdout().flush()?;

        let key = read_line_trimmed();
        if key.is_empty() {
            return Ok(None);
        }

        if let Err(e) = crate::auth::validate_api_key(&key) {
            println!("  Invalid key: {}", e);
            continue;
        }

        return Ok(Some(key));
    }
}

fn prompt_base_url_interactive() -> anyhow::Result<String> {
    println!();
    println!("  Custom Endpoint URL:");
    println!("    Example: https://api.example.com/v1");

    loop {
        print!("  Base URL: ");
        io::stdout().flush()?;

        let url = read_line_trimmed();
        if url.is_empty() {
            println!("  Base URL cannot be empty.");
            continue;
        }
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            println!("  Base URL must start with http:// or https://.");
            continue;
        }
        return Ok(url.trim_end_matches('/').to_string());
    }
}

/// Returns the CLI binary name for a given provider.
fn cli_binary_for(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "claude",
        "openai" => "codex",
        "gemini" => "gemini",
        "cursor" => "agent",
        _ => "",
    }
}

/// Checks whether a CLI binary is on PATH (single sync call, setup-time only).
fn check_cli_installed(binary: &str) -> bool {
    if binary.is_empty() {
        return false;
    }
    let cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    std::process::Command::new(cmd)
        .arg(binary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Reads a line from stdin and trims whitespace. Returns an empty string on error.
fn read_line_trimmed() -> String {
    let mut buf = String::new();
    if io::stdin().read_line(&mut buf).is_err() {
        return String::new();
    }
    buf.trim().to_string()
}
