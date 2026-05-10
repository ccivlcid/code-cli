//! Model-facing prompt assembly for `/pen-edit`.
//!
//! Two markdown templates (API vs CLI provider) live as sibling files in
//! `commands/prompts/` and are pulled in via `include_str!`. The path
//! prefix is `../prompts/` because this file lives in the `pen_edit/`
//! submodule directory; the templates stay shared at the `commands/`
//! level so other slash commands can keep using them.

use super::parse::ScreenType;
use super::parse::screen_label;

/// Single source of truth for design-rule sizing strings. Used by both
/// the model-facing prompt rules and the inline stub comment so the
/// two can never drift apart.
pub(super) const ADMIN_SIZING: &str = "input 32px, radius 3px, border #d3d3d3, popup radius 0px";
pub(super) const BUSINESS_SIZING: &str = "input 39px, radius 0px, border #ccc, popup radius 7px";

/// Sizing rules the model receives. When the screen type is
/// ambiguous, the rule string itself instructs the model to ask the
/// user first and shows both rule sets so it can apply whichever is
/// chosen without re-fetching the prompt.
pub(super) fn screen_rules(screen: Option<ScreenType>) -> String {
    match screen {
        Some(ScreenType::Admin) => format!("Admin sizing — {ADMIN_SIZING}."),
        Some(ScreenType::Business) => format!("Business sizing — {BUSINESS_SIZING}."),
        None => format!(
            "Screen type unspecified — ASK THE USER which one before any render() call. \
             Once chosen:\n\
             - Admin sizing — {ADMIN_SIZING}.\n\
             - Business sizing — {BUSINESS_SIZING}."
        ),
    }
}

/// API-mode prompt template, embedded at compile time from
/// `prompts/pen_edit_api.md`. The prep pipeline injects `STUB_PATH` and
/// `ROOT_ID` after binding, so the model only ever sees the
/// "now design incrementally" phase.
const PROMPT_API_TEMPLATE: &str = include_str!("../prompts/pen_edit_api.md");

/// CLI-mode variant. Same shape but the bearer token is read by the
/// spawned external CLI from `$CODE_CLI_PEN_TOKEN` / `$env:CODE_CLI_PEN_TOKEN`,
/// not embedded as a literal — keeps it out of the model's persistent
/// conversation log.
///
/// We ship two parallel templates and pick at compile time:
/// - `prompts/pen_edit_cli.md` — Windows / PowerShell variant
///   (`Send-Rpc` / `Send-Save` functions, `Invoke-RestMethod`,
///   `[UTF8Encoding]::GetBytes()` to dodge PowerShell 5.1's
///   ISO-8859-1 default body encoding).
/// - `prompts/pen_edit_cli_posix.md` — macOS / Linux variant
///   (`bash + curl + jq`, `LC_ALL=C.UTF-8`).
///
/// The model only ever sees one variant, matching the host the code-cli
/// binary is running on, so it doesn't have to branch on the platform
/// itself. `cfg!(target_os)` is a compile-time switch — fine here
/// because the binary is built per-platform anyway.
#[cfg(target_os = "windows")]
const PROMPT_CLI_TEMPLATE: &str = include_str!("../prompts/pen_edit_cli.md");
#[cfg(not(target_os = "windows"))]
const PROMPT_CLI_TEMPLATE: &str = include_str!("../prompts/pen_edit_cli_posix.md");

#[allow(clippy::too_many_arguments)]
pub(super) fn build_prompt_api(
    cwd: &str,
    idea: &str,
    screen: Option<ScreenType>,
    domain: &str,
    variant: &str,
    stub_path: &str,
    root_id: &str,
    pen_url: &str,
) -> String {
    fill_prompt(
        PROMPT_API_TEMPLATE,
        cwd,
        idea,
        screen,
        domain,
        variant,
        stub_path,
        root_id,
        pen_url,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_prompt_cli(
    cwd: &str,
    idea: &str,
    screen: Option<ScreenType>,
    domain: &str,
    variant: &str,
    stub_path: &str,
    root_id: &str,
    pen_url: &str,
) -> String {
    fill_prompt(
        PROMPT_CLI_TEMPLATE,
        cwd,
        idea,
        screen,
        domain,
        variant,
        stub_path,
        root_id,
        pen_url,
    )
}

/// Substitute `{{PLACEHOLDER}}` tokens in a markdown template. Pure
/// string replacement — no regex or templating engine — keeps the
/// contract with the `.md` files trivial: every `{{NAME}}` in the
/// template must appear in the match arms below, and vice versa.
#[allow(clippy::too_many_arguments)]
fn fill_prompt(
    template: &str,
    cwd: &str,
    idea: &str,
    screen: Option<ScreenType>,
    domain: &str,
    variant: &str,
    stub_path: &str,
    root_id: &str,
    pen_url: &str,
) -> String {
    template
        .replace("{{CWD}}", cwd)
        .replace("{{IDEA}}", idea)
        .replace("{{SCREEN_LABEL}}", screen_label(screen))
        .replace("{{DOMAIN}}", domain)
        .replace("{{VARIANT}}", variant)
        .replace("{{CHOSEN_RULES}}", &screen_rules(screen))
        .replace("{{PEN_URL}}", pen_url)
        .replace("{{STUB_PATH}}", stub_path)
        .replace("{{ROOT_ID}}", root_id)
}
