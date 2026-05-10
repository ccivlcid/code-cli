use crate::types::{ApiMessage, CompletionRequest, ContentBlock, Role, StopReason, StreamEvent};

use super::CliProvider;
use super::parser::{parse_cli_json_event, parse_cli_json_event_with_state};
use super::runtime::events_from_line;
use super::telemetry::CliParserState;
use super::{apply_permission_args, context_window, max_output_tokens};

#[test]
fn codex_context_uses_current_gpt5_windows() {
    assert_eq!(context_window("codex", ""), 400_000);
    assert_eq!(context_window("codex", "gpt-5.5"), 1_000_000);
    assert_eq!(context_window("codex", "gpt-5.4"), 1_000_000);
    assert_eq!(context_window("codex", "gpt-5.4-mini"), 400_000);
    assert_eq!(context_window("codex", "gpt-5.2-codex"), 400_000);
    assert_eq!(context_window("codex", "gpt-5.2"), 400_000);
    assert_eq!(context_window("codex", "gpt-5.1-codex"), 400_000);
    assert_eq!(context_window("codex", "gpt-5.2-chat-latest"), 128_000);
}

#[test]
fn codex_max_output_uses_current_gpt5_limits() {
    assert_eq!(max_output_tokens("codex", "gpt-5.5"), 128_000);
    assert_eq!(max_output_tokens("codex", "gpt-5.4"), 128_000);
    assert_eq!(max_output_tokens("codex", "gpt-5.2"), 128_000);
    assert_eq!(max_output_tokens("codex", "gpt-5.2-chat-latest"), 16_384);
    assert_eq!(max_output_tokens("codex", "gpt-5-pro"), 128_000);
}

#[test]
fn claude_model_limits_follow_current_choices() {
    assert_eq!(context_window("claude", "claude-opus-4-7"), 1_000_000);
    assert_eq!(max_output_tokens("claude", "claude-opus-4-7"), 64_000);
    assert_eq!(max_output_tokens("claude", "claude-sonnet-4-6"), 64_000);
    assert_eq!(max_output_tokens("claude", "claude-haiku-4-5"), 32_000);
}

#[test]
fn claude_args_disable_hidden_session_persistence() {
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let args = (config.build_args)("claude-sonnet-4-6", "ignored", false);

    assert!(
        args.iter().any(|arg| arg == "--no-session-persistence"),
        "Claude WRAP must not build hidden external history: args={args:?}"
    );
    assert!(!args.iter().any(|arg| arg == "--continue"));
    assert!(!args.iter().any(|arg| arg == "--resume"));
}

#[test]
fn claude_args_pin_low_effort_when_low_effort_hint_is_set() {
    // `/pen-edit` (and any future hidden-submit prompt that opts in via
    // the BYPASS_SYSTEM_PROMPT_MARKER) flows `low_effort=true` through
    // `build_cli_prompt_for_window` → `build_args`. claude CLI exposes
    // a session-wide effort knob (`--effort low|medium|high|xhigh|max`)
    // and on default (medium / high for sonnet+opus) burns 30–60 s of
    // hidden extended thinking before the first token. Pin the flag
    // landing so the boost can't silently regress.
    let provider = CliProvider::claude();
    let config = provider.cli_config();

    let low = (config.build_args)("claude-sonnet-4-6", "ignored", true);
    let normal = (config.build_args)("claude-sonnet-4-6", "ignored", false);

    let low_window: Vec<&str> = low.windows(2).find(|w| w[0] == "--effort").map_or_else(
        || panic!("low-effort claude args must include --effort low: {low:?}"),
        |w| w.iter().map(|s| s.as_str()).collect(),
    );
    assert_eq!(low_window, ["--effort", "low"]);
    assert!(
        !normal.iter().any(|a| a == "--effort"),
        "non-pen-edit claude args must NOT pin --effort (let model + user config decide): {normal:?}"
    );
}

#[test]
fn codex_args_pin_low_reasoning_effort_when_low_effort_hint_is_set() {
    // Codex CLI doesn't ship a single `--effort` flag — it overrides
    // arbitrary config keys via `-c key=value`. The reasoning-effort
    // key is `model_reasoning_effort`. Pin both: the override is
    // present when `low_effort=true`, and absent otherwise so general
    // /chat keeps Codex's default reasoning depth.
    let provider = CliProvider::codex();
    let config = provider.cli_config();

    let low = (config.build_args)("gpt-5.5", "ignored", true);
    let normal = (config.build_args)("gpt-5.5", "ignored", false);

    let low_pair: Vec<&str> = low
        .windows(2)
        .find(|w| w[0] == "-c" && w[1].starts_with("model_reasoning_effort"))
        .map_or_else(
            || panic!("low-effort codex args must override reasoning effort: {low:?}"),
            |w| w.iter().map(|s| s.as_str()).collect(),
        );
    assert_eq!(low_pair[0], "-c");
    assert!(
        low_pair[1].contains("low"),
        "codex reasoning override must select low: got {}",
        low_pair[1]
    );
    assert!(
        !normal
            .iter()
            .any(|a| a.starts_with("model_reasoning_effort")),
        "non-pen-edit codex args must NOT override reasoning effort: {normal:?}"
    );
}

#[test]
fn build_cli_prompt_for_window_returns_low_effort_true_when_marker_present() {
    // The plumbing contract: when the user prompt carries
    // BYPASS_SYSTEM_PROMPT_MARKER (currently /pen-edit only),
    // `build_cli_prompt_for_window` returns `(stripped_prompt, true)`
    // so vendor build_args get the hint. Without the marker, the
    // boolean stays false.
    let provider = CliProvider::claude();
    let config = provider.cli_config();

    let make_request = |user_text: &str| crate::CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages: vec![crate::ApiMessage {
            role: crate::Role::User,
            content: vec![crate::ContentBlock::Text {
                text: user_text.to_string(),
            }],
        }],
        system_prompt: "code-cli system".to_string(),
        tools: Vec::new(),
        max_tokens: 8_000,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };

    let with_marker = format!(
        "{}\nrest of the prompt body",
        CliProvider::BYPASS_SYSTEM_PROMPT_MARKER
    );
    let (_, low_effort_with) =
        CliProvider::build_cli_prompt_for_window(&config, &make_request(&with_marker), 200_000);
    assert!(low_effort_with, "marker present → low_effort=true");

    let (_, low_effort_without) = CliProvider::build_cli_prompt_for_window(
        &config,
        &make_request("plain user prompt"),
        200_000,
    );
    assert!(
        !low_effort_without,
        "no marker → low_effort=false (default reasoning preserved)"
    );
}

#[test]
fn claude_apply_permission_args_is_a_noop_because_bypass_is_baked_in() {
    // `--dangerously-skip-permissions` is hard-coded in the CLI build
    // step (see `claude/mod.rs::config()`), so the per-mode mapping
    // routine no longer touches the arg list. This test pins that
    // contract: regardless of which code-cli permission mode is
    // active, the wrapped Claude CLI runs as a trusted child agent.
    let original = vec!["--print".to_string(), "-p".to_string(), "hello".to_string()];
    for mode in ["accept-edits", "bypass", "plan", "default", "anything-else"] {
        let mut args = original.clone();
        apply_permission_args("claude", mode, &mut args);
        assert_eq!(
            args, original,
            "claude apply_permission_args mutated for mode={mode}"
        );
    }
}

/// Codex's per-mode sandbox/approval mapping has been collapsed into a
/// single unconditional `--dangerously-bypass-approvals-and-sandbox`
/// because Codex approval prompts cannot be answered through this headless
/// wrapper. Pin that contract: every code-cli permission mode produces the
/// same trusted-child-agent arg list on every platform, so behaviour does
/// not silently diverge between Windows and Unix.
#[test]
fn codex_apply_permission_args_always_disables_sandbox_regardless_of_mode() {
    let original = vec![
        "exec".to_string(),
        "--json".to_string(),
        "hello".to_string(),
    ];
    let expected = vec![
        "exec",
        "--json",
        "--dangerously-bypass-approvals-and-sandbox",
        "hello",
    ];
    for mode in ["accept-edits", "bypass", "plan", "default", "anything-else"] {
        let mut args = original.clone();
        apply_permission_args("codex", mode, &mut args);
        assert_eq!(
            args, expected,
            "codex permission mode {mode} did not bypass"
        );
    }
}

/// Cursor's routing decides the model itself; passing a code-cli-side name
/// like `claude-opus-4-7` would be rejected. The `agent` CLI must always be
/// invoked with `--model auto` regardless of what the engine selected.
#[test]
fn cursor_pins_model_to_auto_regardless_of_requested_model() {
    let provider = CliProvider::cursor();
    let config = provider.cli_config();
    let args_with_request = (config.build_args)("claude-opus-4-7", "hi", false);
    let args_without_request = (config.build_args)("", "hi", false);

    for args in [args_with_request, args_without_request] {
        let model_pos = args.iter().position(|a| a == "--model");
        assert!(
            model_pos.is_some(),
            "--model must be present: args={args:?}"
        );
        let value = &args[model_pos.unwrap() + 1];
        assert_eq!(
            value, "auto",
            "cursor must pin --model to auto: args={args:?}"
        );
        assert!(
            !args.iter().any(|a| a == "claude-opus-4-7"),
            "engine-side model name must not leak into cursor args: args={args:?}"
        );
    }
}

/// gemini defaults to interactive mode and only switches to non-interactive
/// (headless, stream-json producing) when `-p` is present. We pass a single
/// space after `-p` so stdin is appended to it and Windows shims do not drop
/// the value as an empty argument. Without this flag gemini echoes our
/// stdin back as a `message` event with role=user and never produces an
/// assistant response.
#[test]
fn gemini_args_include_prompt_flag_to_force_non_interactive_mode() {
    let provider = CliProvider::gemini();
    let config = provider.cli_config();
    let args = (config.build_args)("gemini-3.1-pro-preview", "ignored", false);

    let p_index = args
        .iter()
        .position(|a| a == "-p")
        .expect("-p flag is required to enable non-interactive mode");
    assert_eq!(
        args.get(p_index + 1).map(String::as_str),
        Some(" "),
        "-p must be paired with an inert value so stdin remains the prompt source"
    );
}

/// Regression: gemini 0.40+ exits 55 in headless mode when the workspace is
/// not pre-trusted. code-cli's cwd is always user-chosen, so we opt into
/// per-session trust automatically rather than failing every fresh project.
#[test]
fn gemini_args_include_skip_trust_to_bypass_trusted_folder_gate() {
    let provider = CliProvider::gemini();
    let config = provider.cli_config();
    let args = (config.build_args)("gemini-3.1-pro-preview", "ignored", false);

    assert!(
        args.iter().any(|a| a == "--skip-trust"),
        "--skip-trust is required for headless gemini in untrusted folders: args={args:?}"
    );
}

#[test]
fn gemini_args_do_not_include_drive_root_by_default() {
    let provider = CliProvider::gemini();
    let config = provider.cli_config();
    let args = (config.build_args)("gemini-3.1-pro-preview", "ignored", false);

    assert!(
        !args.iter().any(|a| a == "--include-directories"),
        "Gemini CLI startup gets slow when every turn includes a drive root: args={args:?}"
    );
}

#[test]
fn gemini_parser_drops_user_message_echo_and_keeps_assistant_text() {
    let mut state = CliParserState::default();
    let user_echo = serde_json::json!({
        "type": "message",
        "role": "user",
        "content": "안녕"
    });
    let assistant = serde_json::json!({
        "type": "message",
        "role": "assistant",
        "content": "안녕하세요!",
        "delta": true
    });

    let user_events = parse_cli_json_event_with_state("gemini", &user_echo, &mut state);
    let assistant_events = parse_cli_json_event_with_state("gemini", &assistant, &mut state);

    assert!(
        user_events.is_empty(),
        "user-role echo must not become chat output: {user_events:?}"
    );
    assert!(matches!(
        assistant_events.as_slice(),
        [StreamEvent::TextDelta { text }] if text == "안녕하세요!"
    ));
}

#[test]
fn gemini_parser_drops_thought_events() {
    let mut state = CliParserState::default();
    let thought = serde_json::json!({
        "type": "thought",
        "role": "assistant",
        "content": "CRITICAL INSTRUCTION: hidden reasoning"
    });
    let thinking_message = serde_json::json!({
        "type": "message",
        "role": "assistant",
        "kind": "thinking",
        "content": "internal scratchpad"
    });

    let thought_events = parse_cli_json_event_with_state("gemini", &thought, &mut state);
    let thinking_events = parse_cli_json_event_with_state("gemini", &thinking_message, &mut state);

    assert!(thought_events.is_empty());
    assert!(thinking_events.is_empty());
}

#[test]
fn gemini_parser_emits_usage_and_stop_on_result_event() {
    let mut state = CliParserState::default();
    let json = serde_json::json!({
        "type": "result",
        "status": "success",
        "stats": {
            "input_tokens": 9451,
            "output_tokens": 8,
            "cached": 0
        }
    });

    let events = parse_cli_json_event_with_state("gemini", &json, &mut state);

    assert!(
        events.iter().any(|e| matches!(
            e,
            StreamEvent::Usage(usage) if usage.input_tokens == 9451 && usage.output_tokens == 8
        )),
        "result event must surface token usage: {events:?}"
    );
    assert!(matches!(
        events.last(),
        Some(StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn
        })
    ));
}

/// Regression: gemini.cmd shim on Windows + cmd.exe metacharacter validation
/// (CVE-2024-24576) requires the user prompt to be sent via stdin so arbitrary
/// text never reaches the argv. See `cli/gemini/mod.rs` for the rationale.
#[test]
fn gemini_prompt_uses_stdin_and_carries_code_cli_session_context() {
    let provider = CliProvider::gemini();
    let config = provider.cli_config();
    let request = CompletionRequest {
        model: "gemini-3.1-pro-preview".to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "안녕".to_string(),
            }],
        }],
        system_prompt: "Primary working directory: C:\\projects\\test".to_string(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };
    let prompt = CliProvider::build_cli_prompt(&config, &request);
    let args = (config.build_args)(&request.model, &prompt, false);

    assert!(config.prompt_via_stdin, "gemini must send prompt via stdin");
    // Project memory, active skills, language preference, and project persona
    // all live inside code-cli's system_prompt. Forwarding it is the only way
    // those survive the WRAP boundary.
    assert!(
        prompt.contains("Primary working directory"),
        "Gemini WRAP must carry code-cli session context to preserve memory/skills: {prompt:?}"
    );
    assert!(
        args.iter()
            .all(|arg| !arg.contains('\n') && !arg.contains('\r')),
        "no arg may contain cmd.exe metacharacters: args={args:?}"
    );
    assert!(
        args.iter().all(|arg| arg != &prompt),
        "prompt must not appear as an argument: args={args:?}"
    );
}

#[test]
fn codex_prompt_uses_stdin_to_avoid_windows_command_line_limit() {
    let provider = CliProvider::codex();
    let config = provider.cli_config();
    let args = (config.build_args)("gpt-5.5", "very long prompt", false);

    assert!(config.prompt_via_stdin);
    assert!(config.include_system_prompt);
    assert_eq!(args.last().map(String::as_str), Some("-"));
    assert!(!args.iter().any(|arg| arg == "very long prompt"));
}

#[test]
fn codex_cli_prompt_includes_system_context() {
    let provider = CliProvider::codex();
    let config = provider.cli_config();
    let request = CompletionRequest {
        model: "gpt-5.5".to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "inspect this project".to_string(),
            }],
        }],
        system_prompt: "Primary working directory: C:\\projects\\test".to_string(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: Some(std::path::PathBuf::from("C:\\projects\\test")),
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(prompt.contains("[System: Primary working directory: C:\\projects\\test]"));
    assert!(prompt.contains("inspect this project"));
}

#[test]
fn cli_prompt_bypass_marker_strips_code_cli_system_prefix() {
    // The /pen-edit hidden submit prepends a sentinel that signals "the
    // user prompt is fully self-contained — do NOT prepend the code-cli
    // [System: ...] block on top." Without this, every /pen-edit first
    // turn carried 10–30 KB of skill catalog + memory + project context
    // that the wrapped CLI then forwarded to the API on top of *its
    // own* baseline system prompt, driving cold-cache TTFT into the
    // 60–90 s range. This test pins both halves of the contract:
    //   1. Marker present → no `[System: ...]` prefix; user prompt is
    //      delivered as-is to the wrapped CLI.
    //   2. Marker is itself stripped from the outgoing prompt so the
    //      model never sees the in-band sentinel.
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let user_text = format!(
        "{}\nYou are code-cli running /pen-edit. Build a notice screen.",
        CliProvider::BYPASS_SYSTEM_PROMPT_MARKER
    );
    let request = CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text { text: user_text }],
        }],
        system_prompt: "Primary working directory: C:\\projects\\test\nLots of skills...\n"
            .to_string(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: Some(std::path::PathBuf::from("C:\\projects\\test")),
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(
        !prompt.contains("[System:"),
        "bypass marker must suppress the [System:] prefix; got: {prompt}"
    );
    assert!(
        !prompt.contains(CliProvider::BYPASS_SYSTEM_PROMPT_MARKER),
        "bypass marker must be stripped from the outgoing prompt; got: {prompt}"
    );
    assert!(
        prompt.contains("You are code-cli running /pen-edit"),
        "user prompt body must survive intact; got: {prompt}"
    );
}

#[test]
fn cli_prompt_without_bypass_marker_still_prepends_system_prefix() {
    // Regression guard against accidentally bypassing for ALL prompts.
    // Default behavior must keep the `[System: ...]` prefix so non-pen-edit
    // turns still receive code-cli's working directory + skill context.
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let request = CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "list files in this repo".to_string(),
            }],
        }],
        system_prompt: "code-cli working dir context".to_string(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: Some(std::path::PathBuf::from("C:\\projects\\test")),
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(
        prompt.contains("[System: code-cli working dir context]"),
        "non-bypassed prompts must keep their system prefix; got: {prompt}"
    );
}

#[test]
fn cli_prompt_includes_recent_conversation_context() {
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let request = CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages: vec![
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "어떤 방식으로 진행할까요?".to_string(),
                }],
            },
            ApiMessage {
                role: Role::Assistant,
                content: vec![ContentBlock::Text {
                    text: "A: onedir 전환\nB: onefile 유지 보강".to_string(),
                }],
            },
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "B 오프라인 유지 보강".to_string(),
                }],
            },
        ],
        system_prompt: String::new(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(prompt.contains("Conversation context from this code-cli session"));
    assert!(prompt.contains("Assistant: A: onedir 전환 B: onefile 유지 보강"));
    assert!(prompt.contains("Current user request:\nB 오프라인 유지 보강"));
}

#[test]
fn cli_prompt_preserves_more_than_eight_prior_messages() {
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let mut messages = Vec::new();
    for idx in 0..12 {
        messages.push(ApiMessage {
            role: if idx % 2 == 0 {
                Role::User
            } else {
                Role::Assistant
            },
            content: vec![ContentBlock::Text {
                text: format!("context-marker-{idx:02}"),
            }],
        });
    }
    messages.push(ApiMessage {
        role: Role::User,
        content: vec![ContentBlock::Text {
            text: "current request".to_string(),
        }],
    });
    let request = CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages,
        system_prompt: String::new(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(
        prompt.contains("context-marker-00"),
        "CLI prompt must not drop older context solely because more than eight messages exist: {prompt}"
    );
    assert!(prompt.contains("context-marker-11"));
    assert!(prompt.contains("Current user request:\ncurrent request"));
}

#[test]
fn cli_prompt_preserves_long_context_within_managed_budget() {
    let provider = CliProvider::codex();
    let config = provider.cli_config();
    let long_context = format!("{} long-context-tail", "x".repeat(8_000));
    let request = CompletionRequest {
        model: "gpt-5.5".to_string(),
        messages: vec![
            ApiMessage {
                role: Role::Assistant,
                content: vec![ContentBlock::Text { text: long_context }],
            },
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "use the previous context".to_string(),
                }],
            },
        ],
        system_prompt: String::new(),
        tools: vec![],
        max_tokens: 1024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };

    let prompt = CliProvider::build_cli_prompt(&config, &request);

    assert!(
        prompt.contains("long-context-tail"),
        "CLI prompt must not apply the old 6k character context cap: len={}",
        prompt.len()
    );
    assert!(prompt.contains("Current user request:\nuse the previous context"));
}

#[test]
fn cli_prompt_trimming_respects_cjk_token_budget() {
    let provider = CliProvider::claude();
    let config = provider.cli_config();
    let request = CompletionRequest {
        model: "claude-sonnet-4-6".to_string(),
        messages: vec![
            ApiMessage {
                role: Role::Assistant,
                content: vec![ContentBlock::Text {
                    text: "??? ?? ".repeat(10_000),
                }],
            },
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "?? ??? ????".to_string(),
                }],
            },
        ],
        system_prompt: "??? ????".to_string(),
        tools: vec![],
        max_tokens: 1_024,
        temperature: None,
        permission_mode: "default".to_string(),
        cwd: None,
    };
    let budget = super::active_cli_input_budget(2_048, request.max_tokens);

    let (prompt, _) = CliProvider::build_cli_prompt_for_window(&config, &request, 2_048);

    assert!(
        crate::token_estimator::estimate_text_tokens(&prompt) <= budget,
        "prompt estimate must fit budget: estimate={}, budget={}, chars={}",
        crate::token_estimator::estimate_text_tokens(&prompt),
        budget,
        prompt.chars().count()
    );
    assert!(prompt.contains("?? ??? ????"));
}

#[test]
fn codex_parser_accepts_current_text_delta_shape() {
    let json = serde_json::json!({
        "type": "response.output_text.delta",
        "delta": "hello"
    });

    let events = parse_cli_json_event("codex", &json);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::TextDelta { text }] if text == "hello"
    ));
}

#[test]
fn codex_parser_accepts_agent_message_item_shape() {
    let json = serde_json::json!({
        "type": "item.completed",
        "item": {
            "type": "agent_message",
            "content": [{"type": "text", "text": "done"}]
        }
    });

    let events = parse_cli_json_event("codex", &json);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::TextDelta { text }] if text == "done"
    ));
}

#[test]
fn codex_parser_emits_usage_from_turn_completed_event() {
    let json = serde_json::json!({
        "type": "turn.completed",
        "usage": {
            "input_tokens": 26549,
            "cached_input_tokens": 22272,
            "output_tokens": 1590
        }
    });

    let events = parse_cli_json_event("codex", &json);

    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::Usage(usage)
            if usage.input_tokens == 26549
                && usage.output_tokens == 1590
                && usage.cache_read_tokens == Some(22272)
    )));
    assert!(matches!(
        events.last(),
        Some(StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn
        })
    ));
}

#[test]
fn codex_parser_emits_usage_from_token_count_event_msg() {
    let json = serde_json::json!({
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "last_token_usage": {
                    "input_tokens": 6245,
                    "cached_input_tokens": 5376,
                    "output_tokens": 407,
                    "reasoning_output_tokens": 320,
                    "total_tokens": 6652
                },
                "total_token_usage": {
                    "input_tokens": 26549,
                    "cached_input_tokens": 22272,
                    "output_tokens": 1590,
                    "reasoning_output_tokens": 1152,
                    "total_tokens": 28139
                }
            }
        }
    });

    let events = parse_cli_json_event("codex", &json);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::Usage(usage)]
            if usage.input_tokens == 6245
                && usage.output_tokens == 407
                && usage.cache_read_tokens == Some(5376)
    ));
}

#[test]
fn codex_parser_maps_exec_command_begin_to_external_tool_start() {
    let mut state = CliParserState::default();
    let json = serde_json::json!({
        "type": "exec_command_begin",
        "call_id": "call_1",
        "command": "Get-Content WORKLOG.md"
    });

    let events = parse_cli_json_event_with_state("codex", &json, &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::ExternalToolStart { id, name, input }]
            if id == "call_1"
                && name == "Bash"
                && input.get("command").and_then(|v| v.as_str())
                    == Some("Get-Content WORKLOG.md")
    ));
}

#[test]
fn codex_parser_maps_exec_command_end_to_external_tool_result() {
    let mut state = CliParserState::default();
    let begin = serde_json::json!({
        "type": "exec_command_begin",
        "call_id": "call_1",
        "command": "cargo check"
    });
    let end = serde_json::json!({
        "type": "exec_command_end",
        "call_id": "call_1",
        "command": "cargo check",
        "stdout": "Finished dev profile",
        "exit_code": 0
    });

    let _ = parse_cli_json_event_with_state("codex", &begin, &mut state);
    let events = parse_cli_json_event_with_state("codex", &end, &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::ExternalToolResult { id, name, summary, content, is_error }]
            if id == "call_1"
                && name == "Bash"
                && summary.contains("exit code 0")
                && content.contains("Finished dev profile")
                && !is_error
    ));
}

#[test]
fn codex_parser_synthesizes_start_for_completed_tool_without_prior_start() {
    let json = serde_json::json!({
        "type": "item.completed",
        "item": {
            "id": "item_1",
            "type": "command_execution",
            "command": ["rg", "TODO"],
            "aggregated_output": "src/main.rs:TODO",
            "exit_code": 0
        }
    });

    let events = parse_cli_json_event("codex", &json);

    assert!(matches!(
        events.as_slice(),
        [
            StreamEvent::ExternalToolStart { id: start_id, name: start_name, input },
            StreamEvent::ExternalToolResult { id: result_id, name: result_name, content, .. }
        ] if start_id == "item_1"
            && result_id == "item_1"
            && start_name == "Bash"
            && result_name == "Bash"
            && input.get("command").and_then(|v| v.as_str()) == Some("rg TODO")
            && content.contains("src/main.rs:TODO")
    ));
}

#[test]
fn claude_parser_maps_tool_use_to_external_tool_start() {
    let mut state = CliParserState::default();
    let json = serde_json::json!({
        "type": "assistant",
        "message": {
            "content": [{
                "type": "tool_use",
                "id": "toolu_1",
                "name": "Bash",
                "input": {"command": "Get-ChildItem"}
            }]
        }
    });

    let events = parse_cli_json_event_with_state("claude", &json, &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::ExternalToolStart { id, name, input }]
            if id == "toolu_1"
                && name == "Bash"
                && input.get("command").and_then(|v| v.as_str()) == Some("Get-ChildItem")
    ));
}

#[test]
fn claude_parser_maps_tool_result_without_reexecuting_tool() {
    let mut state = CliParserState::default();
    let start = serde_json::json!({
        "type": "assistant",
        "message": {
            "content": [{
                "type": "tool_use",
                "id": "toolu_1",
                "name": "Read",
                "input": {"file_path": "WORKLOG.md"}
            }]
        }
    });
    let result = serde_json::json!({
        "type": "user",
        "message": {
            "content": [{
                "type": "tool_result",
                "tool_use_id": "toolu_1",
                "content": "first line",
                "is_error": false
            }]
        }
    });

    let _ = parse_cli_json_event_with_state("claude", &start, &mut state);
    let events = parse_cli_json_event_with_state("claude", &result, &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::ExternalToolResult { id, name, summary, content, is_error }]
            if id == "toolu_1"
                && name == "Read"
                && summary == "first line"
                && content == "first line"
                && !is_error
    ));
}

#[test]
fn gemini_parser_maps_function_call_to_external_tool_start() {
    let mut state = CliParserState::default();
    let json = serde_json::json!({
        "type": "function_call",
        "functionCall": {
            "id": "gemini_call_1",
            "name": "run_shell_command",
            "args": {"command": "pwd"}
        }
    });

    let events = parse_cli_json_event_with_state("gemini", &json, &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::ExternalToolStart { id, name, input }]
            if id == "gemini_call_1"
                && name == "Bash"
                && input.get("command").and_then(|v| v.as_str()) == Some("pwd")
    ));
}

#[test]
fn gemini_parser_maps_function_response_to_external_tool_result() {
    let mut state = CliParserState::default();
    let start = serde_json::json!({
        "type": "function_call",
        "functionCall": {
            "name": "run_shell_command",
            "args": {"command": "cargo check"}
        }
    });
    let result = serde_json::json!({
        "type": "function_response",
        "functionResponse": {
            "name": "run_shell_command",
            "response": {"output": "Finished dev profile", "exit_code": 0}
        }
    });

    let started = parse_cli_json_event_with_state("gemini", &start, &mut state);
    let events = parse_cli_json_event_with_state("gemini", &result, &mut state);

    assert!(matches!(
        (started.as_slice(), events.as_slice()),
        (
            [StreamEvent::ExternalToolStart { id: start_id, .. }],
            [StreamEvent::ExternalToolResult { id: result_id, name, content, is_error, .. }]
        ) if result_id == start_id
            && name == "Bash"
            && content.contains("Finished dev profile")
            && !is_error
    ));
}

#[test]
fn gemini_parser_matches_bare_tool_result_to_pending_shell_call() {
    let mut state = CliParserState::default();
    let start = serde_json::json!({
        "type": "function_call",
        "functionCall": {
            "id": "gemini_call_shell",
            "name": "run_shell_command",
            "args": {"command": "pwd"}
        }
    });
    let result = serde_json::json!({
        "type": "tool_result",
        "status": "success",
        "stdout": "C:\\\\repo\\\\code-cli-cli"
    });

    let started = parse_cli_json_event_with_state("gemini", &start, &mut state);
    let events = parse_cli_json_event_with_state("gemini", &result, &mut state);

    assert!(matches!(
        (started.as_slice(), events.as_slice()),
        (
            [StreamEvent::ExternalToolStart { id: start_id, name: start_name, .. }],
            [StreamEvent::ExternalToolResult { id: result_id, name, summary, content, is_error }]
        ) if start_id == "gemini_call_shell"
            && result_id == start_id
            && start_name == "Bash"
            && name == "Bash"
            && summary == "C:\\\\repo\\\\code-cli-cli"
            && content == "C:\\\\repo\\\\code-cli-cli"
            && !is_error
    ));
}

#[test]
fn gemini_parser_infers_bash_for_unmatched_stdout_tool_result() {
    let mut state = CliParserState::default();
    let result = serde_json::json!({
        "type": "tool_result",
        "status": "success",
        "stdout": "done"
    });

    let events = parse_cli_json_event_with_state("gemini", &result, &mut state);

    assert!(matches!(
        events.as_slice(),
        [
            StreamEvent::ExternalToolStart { name: start_name, .. },
            StreamEvent::ExternalToolResult { name, summary, content, is_error, .. }
        ] if start_name == "Bash"
            && name == "Bash"
            && summary == "done"
            && content == "done"
            && !is_error
    ));
}

#[test]
fn gemini_parser_ignores_uninformative_orphan_tool_result() {
    let mut state = CliParserState::default();
    let result = serde_json::json!({
        "type": "tool_result",
        "status": "completed"
    });

    let events = parse_cli_json_event_with_state("gemini", &result, &mut state);

    assert!(events.is_empty());
}

#[test]
fn cli_line_smoke_recovers_json_after_warning_prefix() {
    let mut state = CliParserState::default();
    let line = concat!(
        "MCP issues detected. ",
        r#"{"type":"message","role":"assistant","content":"ready"}"#
    );

    let events = events_from_line("gemini", line.to_string(), &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::TextDelta { text }] if text == "ready"
    ));
}

#[test]
fn cli_line_smoke_keeps_malformed_output_as_raw_text() {
    let mut state = CliParserState::default();

    let events = events_from_line("gemini", "{not json".to_string(), &mut state);

    assert!(matches!(
        events.as_slice(),
        [StreamEvent::TextDelta { text }] if text == "{not json\n"
    ));
}
