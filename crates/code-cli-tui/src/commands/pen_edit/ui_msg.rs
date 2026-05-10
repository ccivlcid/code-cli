//! User-visible chat-area messages for `/pen-edit`. Pure string assembly.
//!
//! Kept separate from `mod.rs` so future i18n work can target this file
//! without touching the orchestration plumbing.

use super::parse::{OpenDecision, OpenMode, ProviderMode, ScreenType, screen_label};

pub(super) fn build_header_msg(
    mode: OpenMode,
    screen: Option<ScreenType>,
    domain: &str,
    variant: &str,
    decision: OpenDecision,
    pmode: ProviderMode,
    pen_url: &str,
) -> String {
    let cmd_label = match mode {
        OpenMode::Auto => "/pen-edit",
        OpenMode::NoOpen => "/pen-edit-no-open",
    };
    let decision_note = match decision {
        // The Tauri webview is the only auto-launched dashboard host;
        // `prep_pipeline` reports `LaunchedShell` / `ReusedShell` as a
        // follow-up status line once `open_dashboard` returns. The
        // skip variants below describe what to do when code-cli is
        // *not* the one launching it (CODE_CLI_PEN_NO_OPEN, headless
        // session, or `/pen-edit-no-open`).
        OpenDecision::Open => {
            format!("pre-warming pen-server, Tauri dashboard opens shortly \u{2192} {pen_url}")
        }
        OpenDecision::SkipExplicit => format!("manual: dashboard URL is {pen_url}"),
        OpenDecision::SkipEnv => {
            format!("skipped (CODE_CLI_PEN_NO_OPEN=1) \u{2192} dashboard URL is {pen_url}")
        }
        OpenDecision::SkipHeadless => {
            format!(
                "skipped (headless session) \u{2192} port-forward {pen_url} to a desktop session"
            )
        }
    };
    let mode_note = match pmode {
        ProviderMode::Api => "",
        ProviderMode::Cli => " [CLI provider \u{2192} HTTP curl transport]",
    };
    let screen_note = if screen.is_none() {
        " (screen type unspecified — model will ask)"
    } else {
        ""
    };
    format!(
        "{cmd_label} ({}){screen_note} docs/specs/images/{domain}/{domain}-{variant}.jsx{mode_note} \u{2014} {decision_note}",
        screen_label(screen),
    )
}

pub(super) fn build_display_prompt(
    idea: &str,
    screen: Option<ScreenType>,
    domain: &str,
    variant: &str,
) -> String {
    let short = if idea.chars().count() > 60 {
        let head: String = idea.chars().take(57).collect();
        format!("{head}...")
    } else {
        idea.to_string()
    };
    format!(
        "/pen-edit ({}): {short} \u{2192} docs/specs/images/{domain}/{domain}-{variant}.jsx",
        screen_label(screen),
    )
}
