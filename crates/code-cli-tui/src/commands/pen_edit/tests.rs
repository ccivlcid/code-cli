use std::collections::HashMap;

use super::parse::{
    OpenDecision, OpenMode, ProviderMode, ScreenType, decide_open_mode, detect_provider_mode,
    idea_to_domain_slug, parse_idea,
};
use super::prompt::{build_prompt_api, build_prompt_cli};
use super::stub::{
    build_minimal_stub_content, next_free_variant_suffix, prepare_stub_path, rotate_to_backup,
    variant_file_path,
};
use super::ui_msg::{build_display_prompt, build_header_msg};

const URL: &str = "http://127.0.0.1:9515";

fn empty_extras() -> HashMap<String, String> {
    HashMap::new()
}

#[test]
fn decide_open_mode_no_open_always_skips_explicit() {
    assert_eq!(
        decide_open_mode(OpenMode::NoOpen, false, false),
        OpenDecision::SkipExplicit
    );
    assert_eq!(
        decide_open_mode(OpenMode::NoOpen, true, true),
        OpenDecision::SkipExplicit,
        "NoOpen must ignore env and headless"
    );
}

#[test]
fn decide_open_mode_auto_respects_env_then_headless_then_opens() {
    assert_eq!(
        decide_open_mode(OpenMode::Auto, true, false),
        OpenDecision::SkipEnv
    );
    assert_eq!(
        decide_open_mode(OpenMode::Auto, false, true),
        OpenDecision::SkipHeadless
    );
    assert_eq!(
        decide_open_mode(OpenMode::Auto, false, false),
        OpenDecision::Open
    );
}

#[test]
fn decide_open_mode_auto_env_takes_precedence_over_headless() {
    // If both signals say "skip", we surface the user-controllable
    // one (env) so the user can flip it without changing terminals.
    assert_eq!(
        decide_open_mode(OpenMode::Auto, true, true),
        OpenDecision::SkipEnv
    );
}

#[test]
fn idea_to_domain_slug_kebab_cases_and_strips_punctuation() {
    assert_eq!(
        idea_to_domain_slug("User Management Page"),
        "user-management-page"
    );
    assert_eq!(
        idea_to_domain_slug("  multiple   spaces  "),
        "multiple-spaces"
    );
    assert_eq!(
        idea_to_domain_slug("symbols!@# stay clean"),
        "symbols-stay-clean"
    );
}

#[test]
fn idea_to_domain_slug_falls_back_when_input_is_empty() {
    assert_eq!(idea_to_domain_slug(""), "design");
    assert_eq!(idea_to_domain_slug("   "), "design");
}

#[test]
fn idea_to_domain_slug_hashes_non_ascii_inputs_so_they_dont_collide() {
    // Pure-Korean and pure-symbol inputs used to all collapse onto
    // the literal "design" slug, which silently overwrote prior
    // sessions on the same path. Each distinct non-ASCII input now
    // gets its own deterministic hash suffix.
    let notice = idea_to_domain_slug("공지사항");
    let menu = idea_to_domain_slug("메뉴");
    let symbols = idea_to_domain_slug("###");
    assert!(notice.starts_with("design-"), "got: {notice}");
    assert!(menu.starts_with("design-"), "got: {menu}");
    assert!(symbols.starts_with("design-"), "got: {symbols}");
    assert_ne!(notice, menu, "distinct inputs must yield distinct slugs");
    assert_ne!(notice, symbols);
    // Same input on a different run must produce the same slug so a
    // user resuming a session lands on the same .jsx file.
    assert_eq!(notice, idea_to_domain_slug("공지사항"));
}

#[test]
fn build_prompt_includes_target_file_and_root_id() {
    let p = build_prompt_api(
        "/repo",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/repo/docs/specs/images/notice/notice-list.jsx",
        "node:42",
        URL,
    );
    assert!(p.contains("/repo/docs/specs/images/notice/notice-list.jsx"));
    assert!(p.contains("node:42"));
    assert!(p.contains("SCREEN TYPE: admin"));
    assert!(p.contains("공지사항"));
}

#[test]
fn build_prompt_admin_and_business_pick_different_sizing_rules() {
    let admin = build_prompt_api(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    let business = build_prompt_api(
        "/r",
        "x",
        Some(ScreenType::Business),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(admin.contains("input 32px"));
    assert!(!admin.contains("input 39px"));
    assert!(business.contains("input 39px"));
    assert!(!business.contains("input 32px"));
}

#[test]
fn build_prompt_unspecified_screen_tells_model_to_ask() {
    let p = build_prompt_api("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL);
    assert!(p.contains("SCREEN TYPE: unspecified"));
    assert!(p.contains("ASK THE USER"));
    // Both rule sets ride along so the model can apply whichever
    // the user picks without a second prompt round-trip.
    assert!(p.contains("input 32px"));
    assert!(p.contains("input 39px"));
}

#[test]
fn build_prompt_forbids_backend_code() {
    let p = build_prompt_api(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(p.contains("Frontend design only"));
    assert!(p.contains("NEVER generate Java"));
}

#[test]
fn detect_provider_mode_is_case_insensitive() {
    assert_eq!(detect_provider_mode("cli"), ProviderMode::Cli);
    assert_eq!(detect_provider_mode("CLI"), ProviderMode::Cli);
    assert_eq!(detect_provider_mode("Cli"), ProviderMode::Cli);
    assert_eq!(detect_provider_mode("api"), ProviderMode::Api);
    assert_eq!(detect_provider_mode(""), ProviderMode::Api);
}

#[test]
fn build_prompt_api_mode_uses_native_pen_tool_syntax() {
    let p = build_prompt_api(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("Pen{action: rpc"),
        "API prompt must reference the in-process Pen tool"
    );
    assert!(
        !p.contains("curl"),
        "API prompt must not push curl recipes onto the model"
    );
}

#[test]
fn build_prompts_carry_pen_gen1_palette_anchors() {
    // The first /pen-edit shipping with the slim prompt produced a
    // Tailwind-flavoured screen (`#3B82F6` blue, generic class names
    // like `btn-primary`) that didn't match the user's pen-gen1
    // design system. The canonical pen-pwa pen-edit skill names
    // a small set of role-coloured hex values; both prompts must
    // surface enough of them that the model picks them over invented
    // ones.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        for hex in ["#556a9d", "#7cbb77", "#fd8238", "#545454"] {
            assert!(
                p.contains(hex),
                "{name} prompt must anchor the pen-gen1 palette ({hex}): {p}"
            );
        }
        assert!(
            p.contains(".btn-type1") && p.contains(".input1"),
            "{name} prompt must reference the component class library: {p}"
        );
    }
}

#[test]
fn build_prompt_cli_mode_keeps_action_buttons_out_of_admin_page_head() {
    // First successful e2e produced a screen with [검색][신규 등록]
    // buttons crammed into the page header AND duplicated in the
    // toolbar — because the prompt's only example placed them in the
    // header. The canonical pen-pwa structure puts:
    //   - .btn-type1 "검색" inside .admin-page-search
    //   - .btn-ttype1~3 toolbar buttons inside .admin-page-top
    // and leaves .admin-page-head as breadcrumb + title only.
    // Both prompts must teach this split so the model places buttons
    // correctly the first time.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains(".admin-page-search") && p.contains(".admin-page-top"),
        "CLI prompt must name the canonical sections that own action buttons: {p}"
    );
    assert!(
        p.contains("breadcrumb") || p.contains("page title only"),
        "CLI prompt must explain that .admin-page-head is breadcrumb+title only: {p}"
    );
    assert!(
        p.contains(".btn-ttype"),
        "CLI prompt must show the toolbar 36 px button class for new/csv/delete: {p}"
    );
}

#[test]
fn build_prompt_cli_mode_encourages_multi_root_section_bundling() {
    // Each `render` is one Bash tool round trip (~20–30 s including
    // model thinking). Bundling 2–3 small sibling sections via
    // multi-root JSX into ONE render cuts total turns and is the
    // single biggest knob for /pen-edit latency. The prompt must
    // explicitly encourage it (and show the `<>...</>` example) so
    // the model doesn't default to one-section-per-render.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("Bundle") && p.contains("multi-root"),
        "CLI prompt must encourage multi-root bundling: {p}"
    );
    assert!(
        p.contains("<>"),
        "CLI prompt must show the multi-root JSX shorthand: {p}"
    );
}

#[test]
fn build_prompt_cli_mode_pins_powershell_tool_over_bash_indirection() {
    // 2026-05-10 e2e regression: model picked `Bash $ powershell
    // -Command "..."` (cmd.exe quoting + 1–2 s startup overhead) for
    // the first Phase A render call, failed exit 1 in 16.0 s, then
    // self-recovered to the PowerShell tool. Pin the prompt directive
    // that steers the model to the PowerShell tool from the first try.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("PowerShell` tool directly") || p.contains("PowerShell tool directly"),
        "CLI prompt must steer the model to the PowerShell tool: {p}"
    );
    assert!(
        p.contains("powershell -Command"),
        "CLI prompt must explicitly call out the wrong-path Bash + powershell -Command: {p}"
    );
}

#[test]
fn build_prompt_cli_mode_warns_powershell_state_is_not_persistent() {
    // First e2e wasted a tool call when the model defined the prelude
    // alone, then tried to call `Send-Rpc` from a fresh PowerShell
    // process where the function wasn't defined. Each Bash invocation
    // is a separate process; the prompt must surface this so the
    // model inlines the helpers in every PS call from the start.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("does NOT persist") || p.contains("does not persist"),
        "CLI prompt must warn that PowerShell state isn't shared between tool calls: {p}"
    );
}

#[test]
fn build_prompt_cli_mode_warns_about_render_budget() {
    // 80 lines / 5KB per render is the canonical cap from the
    // pen-pwa skill — beyond that the dashboard's main thread
    // blocks long enough to stall the WebSocket. The prompt must
    // surface this so the model splits big pages into multiple
    // renders rather than dumping everything in one call.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("80 lines") || p.contains("80-line"),
        "CLI prompt must surface the 80-line render budget: {p}"
    );
    assert!(
        p.contains("WebSocket") || p.contains("WS stall"),
        "CLI prompt must explain WHY the budget exists: {p}"
    );
}

#[test]
fn build_prompts_warn_against_export_jsx_dump_in_b1() {
    // Without an explicit prohibition the model called the dashboard's
    // `export_jsx` command in B-1 and saved the resulting canvas
    // scenegraph dump as the `.jsx` file. The result was unusable: not
    // a real React component (no `import React`, no `className`, only
    // `<Frame w={N}>` placeholders), and Korean text was mangled to
    // `?` because the dump path didn't preserve UTF-8 round-tripping.
    // Both prompts must steer the model away from this shortcut.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.contains("export_jsx"),
            "{name} prompt must mention export_jsx (to forbid it): {p}"
        );
        assert!(
            p.contains("scenegraph"),
            "{name} prompt must explain WHY export_jsx is forbidden \
             (returns scenegraph dump, not React): {p}"
        );
    }
}

#[test]
fn build_prompt_cli_mode_pins_utf8_charset_for_http_bodies() {
    // Both shells need UTF-8 wire encoding so Korean / CJK doesn't get
    // mangled to `?`. The Windows variant goes through PowerShell
    // (`[UTF8Encoding]::GetBytes()`) and the macOS / Linux variant
    // through bash (`LC_ALL=C.UTF-8`). The wire-format pin is the
    // same on both: `Content-Type: application/json; charset=utf-8`.
    // Pin BOTH the helper definition and the charset header so a
    // future prompt edit can't accidentally drop either.
    let p = build_prompt_cli(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("charset=utf-8"),
        "CLI prompt must set Content-Type charset=utf-8: {p}"
    );
    // Each shell defines a small helper that wraps the byte-encoding
    // and headers (`Send-Rpc` in PowerShell, `send_rpc` in bash). The
    // case-sensitive split is intentional — it matches each shell's
    // convention.
    assert!(
        p.contains("Send-Rpc") || p.contains("send_rpc"),
        "CLI prompt must define a send_rpc/Send-Rpc helper the model can paste: {p}"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn build_prompt_cli_mode_windows_uses_powershell_byte_encoding() {
    // The PowerShell variant must explicitly route bodies through
    // `[UTF8Encoding]::GetBytes()` to dodge PS 5.1's ISO-8859-1
    // default. cfg-gated to Windows only because the macOS / Linux
    // build ships the bash variant of the prompt instead.
    let p = build_prompt_cli(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("UTF8Encoding"),
        "Windows CLI prompt must use [UTF8Encoding] byte-encoding: {p}"
    );
}

#[cfg(not(target_os = "windows"))]
#[test]
fn build_prompt_cli_mode_posix_pins_locale_and_jq_for_json_construction() {
    // The bash variant relies on `LC_ALL=C.UTF-8` (default POSIX
    // locale loses non-ASCII silently) and `jq -n` for JSON
    // assembly (hand-concatenated strings break on the first quote
    // or newline in JSX).
    let p = build_prompt_cli(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("LC_ALL"),
        "POSIX CLI prompt must export LC_ALL=C.UTF-8 to preserve CJK: {p}"
    );
    assert!(
        p.contains("jq -n"),
        "POSIX CLI prompt must teach `jq -n --arg ...` for JSON construction: {p}"
    );
}

#[test]
fn build_prompts_distinguish_canvas_jsx_from_react_file_jsx() {
    // The single biggest source of broken /pen-edit output: model
    // confuses the canvas's pen-pwa JSX dialect (native props:
    // `w={N} flex="col" bg="#fff"`) with the saved file's React
    // dialect (`<div className="..."><header>`). Both prompts must
    // call this distinction out so the model doesn't reach for
    // `className` during render() (ignored by the canvas) or
    // `<Frame w=...>` in the saved file (not a real React component).
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.contains("TWO JSX DIALECTS"),
            "{name} prompt must headline the two-dialect distinction: {p}"
        );
        assert!(
            p.contains("flex=\"col\"") || p.contains("flex=\"row\""),
            "{name} prompt must teach the canvas's flex layout vocabulary: {p}"
        );
        assert!(
            p.contains("className="),
            "{name} prompt must show that className= belongs in the saved React file: {p}"
        );
    }
}

#[test]
fn build_prompt_cli_mode_carries_system_prompt_bypass_marker() {
    // CLI-mode /pen-edit prompts carry an in-band sentinel that tells
    // CliProvider to skip prepending code-cli's [System: ...] block.
    // The user prompt is fully self-contained — adding 10–30 KB of
    // skill catalog + memory on top is pure cold-cache TTFT tax.
    // Pin both halves: the sentinel sits in the prompt body, AND the
    // API-mode template does NOT carry it (API providers send
    // system_prompt as a separate request field, not via in-band
    // markers, and the bypass logic is CLI-specific).
    let cli = build_prompt_cli(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        cli.contains("<!--CODE_CLI_CLI_BYPASS_SYSTEM_PROMPT-->"),
        "CLI-mode prompt must carry the bypass sentinel: {cli}"
    );

    let api = build_prompt_api(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    assert!(
        !api.contains("<!--CODE_CLI_CLI_BYPASS_SYSTEM_PROMPT-->"),
        "API-mode prompt must NOT carry the CLI-only bypass sentinel: {api}"
    );
}

#[test]
fn build_prompt_cli_mode_uses_env_var_token_and_powershell() {
    let p = build_prompt_cli(
        "/r",
        "공지사항",
        Some(ScreenType::Admin),
        "notice",
        "list",
        "/r/notice.jsx",
        "node:1",
        URL,
    );
    // Both shell variants drive the dashboard via HTTP POST to
    // `/rpc`. The transport tool differs (`Invoke-RestMethod` on
    // PowerShell, `curl` on bash) — assert whichever the active OS
    // ships and keep the contract pinned.
    #[cfg(target_os = "windows")]
    {
        assert!(
            p.contains("Invoke-RestMethod"),
            "Windows CLI prompt must drive the dashboard via Invoke-RestMethod: {p}"
        );
        assert!(
            p.contains("ConvertTo-Json"),
            "Windows CLI prompt must use ConvertTo-Json so JSX with Korean / quotes \
             never lands in a hand-built JSON literal that triggers \
             'invalid unicode escape': {p}"
        );
        // PowerShell access is `$env:CODE_CLI_PEN_TOKEN`.
        assert!(
            p.contains("$env:CODE_CLI_PEN_TOKEN"),
            "Windows CLI prompt must reference the bearer via $env:CODE_CLI_PEN_TOKEN: {p}"
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        assert!(
            p.contains("curl"),
            "POSIX CLI prompt must drive the dashboard via curl: {p}"
        );
        assert!(
            p.contains("jq"),
            "POSIX CLI prompt must use jq to build JSON bodies: {p}"
        );
        // bash access is `$CODE_CLI_PEN_TOKEN` (no `env:` prefix).
        assert!(
            p.contains("$CODE_CLI_PEN_TOKEN"),
            "POSIX CLI prompt must reference the bearer via $CODE_CLI_PEN_TOKEN: {p}"
        );
    }
    assert!(p.contains("/rpc"));
    assert!(p.contains("node:1"));
    assert!(
        !p.contains("Pen{action:"),
        "CLI prompt must not reference the unavailable Pen tool"
    );
}

#[test]
fn build_prompt_cli_mode_keeps_screen_rules_and_hard_rules() {
    let admin = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    let business = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Business),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(admin.contains("input 32px"));
    assert!(business.contains("input 39px"));
    assert!(admin.contains("Frontend design only"));
    assert!(admin.contains("NEVER generate Java"));
}

#[test]
fn build_prompt_uses_runtime_pen_url() {
    // Pass a custom URL so we can prove it landed in the prompt
    // (and that no one is sneaking in the hardcoded 9515).
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        "http://127.0.0.1:14242",
    );
    assert!(p.contains("http://127.0.0.1:14242"));
}

#[test]
fn build_minimal_stub_content_uses_shorthand_props_and_flex_col() {
    // The first /pen-edit screenshot to land on disk (`design-65264c8c-list.png`)
    // showed all five sections (page-head / search / toolbar / table /
    // pagination) overlapping in the top-left corner. Two root-cause
    // bugs in the stub:
    //   1. Used raw SceneNode props `width={1024} height={768}` —
    //      silently ignored by the pen-pwa renderer, so the page
    //      collapsed to the default 100×100 Frame.
    //   2. No `flex="col"` — every render() the model issued at
    //      `parent_id=ROOT_ID` stacked at (0,0) because the parent
    //      had no auto-layout.
    // Pin both fixes so a future stub edit can't quietly reintroduce
    // either failure mode.
    let stub = build_minimal_stub_content(Some(ScreenType::Admin), "공지사항");
    assert!(
        !stub.contains("width=") && !stub.contains("height="),
        "stub must use shorthand `w=`/`h=` — raw SceneNode names are \
         silently ignored by the renderer: {stub}"
    );
    assert!(
        stub.contains("w={"),
        "stub must set `w={{N}}` so the page is wider than the default 100 px: {stub}"
    );
    assert!(
        stub.contains("flex=\"col\""),
        "stub must set `flex=\"col\"` so child sections stack vertically \
         instead of piling at (0,0): {stub}"
    );
}

#[test]
fn build_minimal_stub_content_is_a_single_jsx_expression_not_a_module() {
    // The PWA wraps whatever we send inside a React fragment before
    // parsing it with sucrase, so the stub MUST be a JSX expression
    // and MUST NOT contain module-level constructs (`import`, `export`,
    // `function`). The previous module-shaped stub was placed inside
    // the fragment as parser-invalid text and the `load-jsx` ack never
    // came back — see stub.rs's docstring for the full failure mode.
    let stub = build_minimal_stub_content(Some(ScreenType::Admin), "공지사항");
    assert!(
        !stub.contains("import "),
        "stub must not contain `import ...` (would land inside a JSX fragment): {stub}"
    );
    assert!(
        !stub.contains("export "),
        "stub must not contain `export ...`: {stub}"
    );
    assert!(
        !stub.contains("function "),
        "stub must not declare a function: {stub}"
    );
    assert!(
        stub.contains("<Frame"),
        "stub must use the dashboard's `Frame` element: {stub}"
    );
    assert!(
        stub.trim().ends_with("/>"),
        "stub must be a self-closing JSX expression: {stub}"
    );
}

#[test]
fn build_minimal_stub_content_is_screen_and_idea_independent() {
    // Sizing rules and the idea description travel through the model
    // prompt (`{{CHOSEN_RULES}}`, `{{IDEA}}`); they no longer live in
    // the stub. The stub's only job is to parse, give the dashboard a
    // root frame to attach renders to, and stay out of the way. So
    // every (screen, idea) pair must produce the same minimal stub.
    let admin = build_minimal_stub_content(Some(ScreenType::Admin), "공지");
    let business = build_minimal_stub_content(Some(ScreenType::Business), "대시보드");
    let unspecified = build_minimal_stub_content(None, "x");
    assert_eq!(admin, business);
    assert_eq!(admin, unspecified);
}

#[test]
fn build_display_prompt_truncates_long_input_and_stays_single_line() {
    let display = build_display_prompt(
        "build a really really really really long idea description",
        Some(ScreenType::Business),
        "build-a-really",
        "list",
    );
    assert!(display.contains("/pen-edit"));
    assert!(display.contains("business"));
    assert!(display.contains("docs/specs/images/build-a-really/build-a-really-list.jsx"));
    assert!(!display.contains('\n'));
    assert!(display.len() < 220);
}

#[test]
fn build_header_msg_carries_decision_into_user_visible_text() {
    let header = build_header_msg(
        OpenMode::Auto,
        Some(ScreenType::Admin),
        "notice",
        "list",
        OpenDecision::SkipEnv,
        ProviderMode::Api,
        URL,
    );
    assert!(header.contains("/pen-edit"));
    assert!(header.contains("CODE_CLI_PEN_NO_OPEN"));
    assert!(header.contains(URL));
}

#[test]
fn build_header_msg_uses_correct_command_label_per_mode() {
    let auto = build_header_msg(
        OpenMode::Auto,
        Some(ScreenType::Admin),
        "x",
        "list",
        OpenDecision::Open,
        ProviderMode::Api,
        URL,
    );
    let no_open = build_header_msg(
        OpenMode::NoOpen,
        Some(ScreenType::Admin),
        "x",
        "list",
        OpenDecision::SkipExplicit,
        ProviderMode::Api,
        URL,
    );
    assert!(auto.starts_with("/pen-edit "));
    assert!(no_open.starts_with("/pen-edit-no-open "));
}

#[test]
fn build_header_msg_appends_cli_transport_note_when_in_cli_mode() {
    let api_header = build_header_msg(
        OpenMode::Auto,
        Some(ScreenType::Admin),
        "x",
        "list",
        OpenDecision::Open,
        ProviderMode::Api,
        URL,
    );
    let cli_header = build_header_msg(
        OpenMode::Auto,
        Some(ScreenType::Admin),
        "x",
        "list",
        OpenDecision::Open,
        ProviderMode::Cli,
        URL,
    );
    assert!(!api_header.contains("CLI provider"));
    assert!(cli_header.contains("CLI provider"));
    assert!(cli_header.contains("HTTP curl transport"));
}

#[test]
fn build_prompts_do_not_default_to_batch_update_for_section_renders() {
    // Section growth is `render` per major block. batch_update has a
    // narrow place — bulk property fixes — but must NEVER be the
    // default for adding new sections. (a) atomic batches roll the
    // whole call back when one id is wrong, which is brittle for
    // initial renders; (b) the model burned 60+ s in the past
    // retrying batch_update misshapes before the server-side
    // normaliser landed. The role split:
    //   - `render` → new content (one section per call, ≤80 lines)
    //   - `batch_update` → property tweaks across existing nodes
    // Both prompts must keep that split in their headline guidance.
    for p in [
        build_prompt_api(
            "/r",
            "x",
            Some(ScreenType::Admin),
            "x",
            "list",
            "/r/x.jsx",
            "node:1",
            URL,
        ),
        build_prompt_cli(
            "/r",
            "x",
            Some(ScreenType::Admin),
            "x",
            "list",
            "/r/x.jsx",
            "node:1",
            URL,
        ),
    ] {
        assert!(
            !p.contains("Default to `batch_update`") && !p.contains("Default to batch_update"),
            "prompt must not advertise batch_update as the default path: {p}"
        );
    }
}

#[test]
fn build_prompt_api_mode_drives_completion_with_save_png_not_bash_decode() {
    let p = build_prompt_api(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    // Completion phase must instruct the model to produce all three
    // artifacts and to use the in-process save_png action — never a
    // platform-specific Bash recipe.
    assert!(p.contains("COMPLETION"));
    assert!(p.contains("Pen{action: save_png"));
    assert!(!p.contains("base64 -d"));
    assert!(!p.contains("certutil"));
}

#[test]
fn build_prompt_cli_mode_drives_completion_via_save_png_endpoint() {
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(p.contains("COMPLETION"));
    assert!(p.contains("/ai/save-png"));
    assert!(p.contains("/ai/save-jsx"));
    assert!(!p.contains("base64 -d"));
    assert!(!p.contains("certutil"));
}

#[test]
fn build_prompts_stay_under_size_budget() {
    // /pen-edit optimisation history: CLI prompt grew from ~4 KB
    // (round 1 target) to 21 KB by round 5, dominating a 3 m 4 s TTFT
    // measured on the 2026-05-09 e2e run. Round 7 brought it to
    // ~10 KB; the 2026-05-10 diet (Phase B 1-call collapse +
    // palette/section catalog compression) brings it under 8 KB.
    // Round 10 (toolbar single-Text rule + always-ask directive +
    // related HARD RULE) adds ~600 B of high-signal safety guidance,
    // raising the cap to 9 KB. Round 12 (numbered plain-text ASK
    // format + AskUserQuestion ban) and Round 13 (render() APPEND
    // warning preventing the duplicate-page-head bug observed in
    // 2026-05-10 e2e) push to ~9.1 KB. 10 KB cap. Hold the line.
    const BUDGET: usize = 10_000;
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "공지사항",
                Some(ScreenType::Admin),
                "notice",
                "list",
                "/r/notice.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "공지사항",
                Some(ScreenType::Admin),
                "notice",
                "list",
                "/r/notice.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.len() <= BUDGET,
            "{name} prompt ({} B) exceeds budget {} B — slim it before adding more",
            p.len(),
            BUDGET
        );
    }
}

#[test]
fn build_prompts_pin_phase_a_to_two_renders() {
    // Round-5 e2e did 4 renders for an admin list page (page-head +
    // page-search bundled, then 3 separate calls for toolbar / table /
    // pagination). Each render is one Bash tool round trip, ~25 s
    // including model thinking. Pinning Phase A to TWO renders cuts
    // ~50 s off the wall clock. Both prompts must surface this so the
    // model defaults to two from turn one.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.contains("TWO renders") || p.contains("two renders"),
            "{name} prompt must pin Phase A at exactly two renders: {p}"
        );
        assert!(
            p.contains("page-head") && p.contains("page-search") && p.contains("page-top"),
            "{name} prompt must list the three sections that bundle into render #1: {p}"
        );
        assert!(
            p.contains("table-area") && p.contains("paging"),
            "{name} prompt must list the two sections that bundle into render #2: {p}"
        );
    }
}

#[test]
fn build_prompt_cli_mode_drops_post_save_verify_step() {
    // Round-5 e2e tacked a separate `ls -la` Bash call AND a
    // `Get-ChildItem` PowerShell call onto B-3 to "verify" the saved
    // artifacts. Both are wasted round trips — the save endpoints
    // return 200 on success. The prompt must explicitly forbid the
    // verify step so the model doesn't shadow-paste it from the old
    // prompt skeleton.
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("wasted") && (p.contains("verify") || p.contains("Verify")),
        "CLI prompt must explicitly call out the verify step as wasted: {p}"
    );
    // The B-3 example body itself must NOT contain the verify call any
    // more — the only mention should be the prohibition.
    let occurrences = p.matches("Get-ChildItem").count();
    assert!(
        occurrences <= 1,
        "CLI prompt should not still ship a Get-ChildItem verify in the B-3 example \
         (occurrences={occurrences}, expected ≤1 — only the prohibition mention): {p}"
    );
}

#[test]
fn build_header_msg_marks_unspecified_screen_for_user() {
    let header = build_header_msg(
        OpenMode::Auto,
        None,
        "x",
        "list",
        OpenDecision::Open,
        ProviderMode::Api,
        URL,
    );
    assert!(header.contains("unspecified"));
    assert!(header.contains("model will ask"));
}

// ────────────────────────────────────────────────────────────────────
// parse_idea — variant inference: explicit syntax, built-in dict,
// project-config extras, default fallback. Pin the (domain, variant)
// split so future edits to the dictionary or syntax can't quietly
// regress the slug-stability contract:
//   same domain   + different variant → SAME folder slug
//   different domain                  → distinct folder slugs
// ────────────────────────────────────────────────────────────────────

#[test]
fn parse_idea_explicit_slash_takes_precedence_over_dictionary() {
    // `/` is the explicit override. Even when the right-hand side would
    // also match a built-in keyword (`detail` here), the slash form is
    // the rule that applies — the user told us literally what to do.
    let parsed = parse_idea("공지화면/detail", &empty_extras());
    assert_eq!(parsed.domain_text, "공지화면");
    assert_eq!(parsed.variant.as_deref(), Some("detail"));
    assert!(parsed.explicit);
}

#[test]
fn parse_idea_explicit_slash_accepts_arbitrary_korean_variant() {
    // Out-of-dictionary Korean variant — `slugify_variant` keeps Hangul
    // intact rather than hashing, so the file name is human-readable
    // (`..-통계.jsx`).
    let parsed = parse_idea("공지화면/통계", &empty_extras());
    assert_eq!(parsed.domain_text, "공지화면");
    assert_eq!(parsed.variant.as_deref(), Some("통계"));
    assert!(parsed.explicit);
}

#[test]
fn parse_idea_explicit_colon_syntax_works() {
    // Colon form: `domain :variant`. The ` :` separator (space then
    // colon) avoids colliding with valid Korean punctuation in domain
    // names.
    let parsed = parse_idea("회원가입 :create", &empty_extras());
    assert_eq!(parsed.domain_text, "회원가입");
    assert_eq!(parsed.variant.as_deref(), Some("create"));
    assert!(parsed.explicit);
}

#[test]
fn parse_idea_dictionary_korean_keywords_resolve_to_canonical_slugs() {
    let cases = [
        ("공지화면 리스트", "공지화면", "list"),
        ("공지화면 목록", "공지화면", "list"),
        ("공지화면 상세", "공지화면", "detail"),
        ("공지화면 상세화면", "공지화면", "detail"),
        ("공지화면 팝업", "공지화면", "popup"),
        ("회원가입 신규등록", "회원가입", "create"),
        ("공지화면 등록", "공지화면", "create"),
        ("공지화면 수정", "공지화면", "edit"),
        ("공지화면 검색", "공지화면", "search"),
    ];
    for (input, want_domain, want_variant) in cases {
        let parsed = parse_idea(input, &empty_extras());
        assert_eq!(
            parsed.variant.as_deref(),
            Some(want_variant),
            "input {input:?} should resolve to variant {want_variant:?}"
        );
        assert_eq!(
            parsed.domain_text, want_domain,
            "input {input:?} should leave {want_domain:?} as domain text"
        );
        assert!(
            !parsed.explicit,
            "input {input:?} was inferred from dictionary, not explicit"
        );
    }
}

#[test]
fn parse_idea_dictionary_english_keywords_resolve_to_canonical_slugs() {
    let cases = [
        ("notice list", "notice", "list"),
        ("notice detail", "notice", "detail"),
        ("notice popup", "notice", "popup"),
        ("notice modal", "notice", "popup"),
        ("notice create", "notice", "create"),
        ("notice edit", "notice", "edit"),
        ("notice search", "notice", "search"),
    ];
    for (input, want_domain, want_variant) in cases {
        let parsed = parse_idea(input, &empty_extras());
        assert_eq!(
            parsed.variant.as_deref(),
            Some(want_variant),
            "input {input:?}"
        );
        assert_eq!(parsed.domain_text, want_domain, "input {input:?}");
    }
}

#[test]
fn parse_idea_dictionary_picks_longest_keyword_when_multiple_match() {
    // `상세화면` and `상세` both match the input. The longer keyword
    // wins so the more specific intent is recorded — same canonical
    // slug here, but the rule is what matters.
    let parsed = parse_idea("공지화면 상세화면", &empty_extras());
    assert_eq!(parsed.variant.as_deref(), Some("detail"));
    assert_eq!(
        parsed.domain_text, "공지화면",
        "the matched `상세화면` substring must be stripped \
         (longest match wins so we don't leave `화면` dangling)"
    );
}

#[test]
fn parse_idea_returns_none_variant_when_no_signal_in_input() {
    // Round 11: when input has no explicit `/`-syntax AND no
    // dictionary keyword AND no project extra match, `parse_idea`
    // returns `variant=None` — the caller must ask the user instead
    // of silently defaulting to `list`. This is the "추론하지 말고
    // 사용자에게 물어보기" rule applied to variant detection.
    let parsed = parse_idea("공지화면", &empty_extras());
    assert_eq!(parsed.variant, None);
    assert_eq!(parsed.domain_text, "공지화면");
    assert!(!parsed.explicit);
}

#[test]
fn parse_idea_project_extras_extend_the_dictionary() {
    // Project teams extend the built-in dictionary via
    // `.code-cli/project.toml [pen_edit.variants]` — keyword → canonical
    // slug. The map must be consulted before the input falls through
    // to `list`.
    let mut extras = HashMap::new();
    extras.insert("통계".to_string(), "stats".to_string());
    extras.insert("dashboard".to_string(), "dashboard".to_string());

    let parsed = parse_idea("공지화면 통계", &extras);
    assert_eq!(parsed.variant.as_deref(), Some("stats"));
    assert_eq!(parsed.domain_text, "공지화면");

    let parsed = parse_idea("notice dashboard", &extras);
    assert_eq!(parsed.variant.as_deref(), Some("dashboard"));
    assert_eq!(parsed.domain_text, "notice");
}

#[test]
fn parse_idea_project_extras_can_override_builtin_when_keyword_matches_better() {
    // If the project entry's keyword is longer than the built-in
    // match, the project entry wins. This lets teams override
    // `등록 → create` with their own canonical slug (e.g.,
    // `신규등록 → register`) without recompiling.
    let mut extras = HashMap::new();
    extras.insert("신규등록".to_string(), "register".to_string());

    let parsed = parse_idea("회원가입 신규등록", &extras);
    assert_eq!(
        parsed.variant.as_deref(),
        Some("register"),
        "project entry `신규등록` (4 chars) beats built-in `등록` (2 chars) and `신규등록` (built-in `create`)"
    );
}

#[test]
fn parse_idea_strips_variant_so_same_domain_collapses_to_one_slug() {
    // The whole point of variant detection: `공지화면 리스트` and
    // `공지화면 상세` must produce the SAME folder slug so iteration
    // on the same screen lives in one folder. Pin this end-to-end
    // through `idea_to_domain_slug`.
    let list = parse_idea("공지화면 리스트", &empty_extras());
    let detail = parse_idea("공지화면 상세", &empty_extras());
    let bare = parse_idea("공지화면", &empty_extras());

    let slug_list = idea_to_domain_slug(&list.domain_text);
    let slug_detail = idea_to_domain_slug(&detail.domain_text);
    let slug_bare = idea_to_domain_slug(&bare.domain_text);

    assert_eq!(
        slug_list, slug_detail,
        "list/detail variants of the same domain must share a slug"
    );
    assert_eq!(
        slug_list, slug_bare,
        "bare-input variant=None must still land on the same folder slug"
    );
    assert_ne!(
        list.variant, detail.variant,
        "but the variant suffix must still differ"
    );
}

#[test]
fn parse_idea_distinct_domains_get_distinct_slugs() {
    let notice = parse_idea("공지화면 리스트", &empty_extras());
    let signup = parse_idea("회원가입 리스트", &empty_extras());
    assert_ne!(
        idea_to_domain_slug(&notice.domain_text),
        idea_to_domain_slug(&signup.domain_text),
        "different domains must not collide"
    );
}

// ────────────────────────────────────────────────────────────────────
// prepare_stub_path — file layout invariant.
// ────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn prepare_stub_path_puts_variant_in_filename_under_domain_folder() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();

    let list_path = prepare_stub_path(&cwd, "design-abcd", "list")
        .await
        .unwrap();
    let detail_path = prepare_stub_path(&cwd, "design-abcd", "detail")
        .await
        .unwrap();

    // Both variants share the same folder.
    assert_eq!(list_path.parent().unwrap(), detail_path.parent().unwrap());
    assert!(
        list_path.parent().unwrap().ends_with("design-abcd"),
        "folder name must be the domain slug: {list_path:?}"
    );

    // File names carry the variant suffix.
    assert_eq!(
        list_path.file_name().unwrap().to_string_lossy(),
        "design-abcd-list.jsx"
    );
    assert_eq!(
        detail_path.file_name().unwrap().to_string_lossy(),
        "design-abcd-detail.jsx"
    );

    // Parent directory was created.
    assert!(list_path.parent().unwrap().is_dir());
}

#[tokio::test]
async fn prepare_stub_path_isolates_distinct_domains_into_distinct_folders() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();

    let notice = prepare_stub_path(&cwd, "design-notice", "list")
        .await
        .unwrap();
    let signup = prepare_stub_path(&cwd, "design-signup", "list")
        .await
        .unwrap();

    assert_ne!(
        notice.parent().unwrap(),
        signup.parent().unwrap(),
        "distinct domains must live in distinct folders"
    );
}

#[test]
fn next_free_variant_suffix_picks_first_unused_increment() {
    // Round 14: when /pen-edit hits an existing target file, the
    // conflict picker offers "save as new" using the next free
    // numeric suffix (`-2`, `-3`, ...). Pin the increment search:
    // existing `-2` and `-3` skip to `-4`.
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();
    let domain = "design-x";
    let parent = dir
        .path()
        .join("docs")
        .join("specs")
        .join("images")
        .join(domain);
    std::fs::create_dir_all(&parent).unwrap();
    // Seed: -2 and -3 already on disk, -4 free.
    std::fs::write(parent.join("design-x-list-2.jsx"), "stub").unwrap();
    std::fs::write(parent.join("design-x-list-3.jsx"), "stub").unwrap();

    let next = next_free_variant_suffix(&cwd, domain, "list");
    assert_eq!(next, "list-4", "must pick first unused N >= 2");

    // Sanity: bare base variant with nothing on disk still starts at 2
    // (the unsuffixed `list.jsx` is what triggered the conflict; we're
    // looking for the next AVAILABLE suffix, never returning the
    // unsuffixed base).
    let dir2 = tempfile::tempdir().unwrap();
    let cwd2 = dir2.path().to_string_lossy().to_string();
    assert_eq!(
        next_free_variant_suffix(&cwd2, "design-y", "list"),
        "list-2"
    );
}

#[test]
fn rotate_to_backup_moves_existing_to_bak_jsx_sibling() {
    // First overwrite: existing target rotates to `.bak.jsx`. The
    // returned path is the backup location so the caller can surface
    // it in a status message.
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("design-z-list.jsx");
    std::fs::write(&target, b"original contents").unwrap();

    let bak = rotate_to_backup(&target).expect("first rotation must succeed");
    assert_eq!(
        bak.file_name().unwrap().to_string_lossy(),
        "design-z-list.bak.jsx"
    );
    assert!(bak.exists(), "backup file must exist after rotation");
    assert!(!target.exists(), "target must be moved, not copied");
    assert_eq!(std::fs::read(&bak).unwrap(), b"original contents");
}

#[test]
fn rotate_to_backup_overwrites_prior_backup_single_slot() {
    // Documented UX: only the most recent overwrite is preserved as
    // `.bak.jsx`. A second rotation removes the prior backup and
    // replaces it with the new one. Older backups are NOT preserved
    // — the user is responsible for git-versioning if they need
    // longer history.
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("design-z-list.jsx");
    let bak = dir.path().join("design-z-list.bak.jsx");
    std::fs::write(&bak, b"older backup").unwrap();
    std::fs::write(&target, b"newer original").unwrap();

    let returned = rotate_to_backup(&target).expect("rotation must succeed");
    assert_eq!(returned, bak);
    assert_eq!(
        std::fs::read(&bak).unwrap(),
        b"newer original",
        "second rotation must overwrite the older backup"
    );
}

#[test]
fn variant_file_path_matches_prepare_stub_path_layout() {
    // Sync `variant_file_path` (used in the conflict probe) and async
    // `prepare_stub_path` (used in the prep pipeline) must agree on
    // the file layout — otherwise the conflict check would probe a
    // different file than the one the prep pipeline actually writes.
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();
    let sync_path = variant_file_path(&cwd, "design-q", "list");
    let async_path =
        tokio_test_block(async { prepare_stub_path(&cwd, "design-q", "list").await.unwrap() });
    assert_eq!(sync_path, async_path);
}

/// Tiny block-on helper for sync tests that need to call one async
/// function. Avoids pulling `tokio::test` macros into a sync test
/// just for path-layout parity.
fn tokio_test_block<F: std::future::Future>(fut: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("test runtime")
        .block_on(fut)
}

// ────────────────────────────────────────────────────────────────────
// Variant token wiring through prompt + ui_msg.
// ────────────────────────────────────────────────────────────────────

#[test]
fn build_prompts_substitute_variant_token_into_paths() {
    // The PNG name and (in CLI prompts) the CSS sibling carry the
    // variant suffix. Pin both so a future prompt edit can't drop the
    // `{{VARIANT}}` placeholder and silently revert to hardcoded
    // `-list.png`.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "notice",
                "detail",
                "/r/notice-detail.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "notice",
                "detail",
                "/r/notice-detail.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.contains("notice-detail.png"),
            "{name} prompt PNG name must carry the variant suffix: {p}"
        );
        assert!(
            !p.contains("notice-list.png"),
            "{name} prompt must not still reference the hardcoded -list.png \
             when a different variant was requested: {p}"
        );
        assert!(
            !p.contains("{{VARIANT}}"),
            "{name} prompt must substitute every {{{{VARIANT}}}} token: {p}"
        );
    }
}

#[test]
fn build_prompt_cli_mode_collapses_phase_b_into_single_bash_call() {
    // 2026-05-10 round: prior prompts told the model to do B-1+B-2 in
    // one PowerShell call and B-3 in a second. Collapsing all three
    // saves into one Bash call cuts ~25 s of subprocess + RPC round
    // trip on CLI. Pin BOTH:
    //   (a) headline guidance says "ONE Bash call" for Phase B
    //   (b) /ai/save-jsx and /ai/save-png each appear exactly once in
    //       the prompt body (no second `Send-Save '/ai/save-png'`
    //       block that hints at a follow-up call).
    let p = build_prompt_cli(
        "/r",
        "x",
        Some(ScreenType::Admin),
        "x",
        "list",
        "/r/x.jsx",
        "node:1",
        URL,
    );
    assert!(
        p.contains("ONE Bash call") || p.contains("ONE call"),
        "CLI prompt must headline Phase B as a single call: {p}"
    );
    // The actual `Send-Save '/ai/save-jsx'` and `Send-Save
    // '/ai/save-png'` invocations must each appear exactly once in
    // the Phase B example body — a second occurrence would teach the
    // model to split the saves across two Bash calls and undo the
    // collapse. (Plain `/ai/save-jsx` may still appear in prose
    // mentions, e.g. HARD RULES, which we don't constrain.)
    assert_eq!(
        p.matches("Send-Save '/ai/save-jsx'").count(),
        1,
        "Send-Save save-jsx call must appear exactly once: {p}"
    );
    assert_eq!(
        p.matches("Send-Save '/ai/save-png'").count(),
        1,
        "Send-Save save-png call must appear exactly once: {p}"
    );
}

#[test]
fn build_prompts_include_thinking_disable_directive() {
    // /pen-edit is deterministic UI scaffolding — extended-reasoning
    // models burn 30–60 s of hidden thinking before the first token
    // when left to default behaviour, which dominates TTFT on cold
    // cache. The prompt directive is the cross-vendor LCD: claude
    // CLI honours `--effort low` flag-side, but gemini CLI has no
    // such flag, so we tell the model directly. Both API and CLI
    // prompts carry it.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
        (
            "api",
            build_prompt_api(
                "/r",
                "x",
                Some(ScreenType::Admin),
                "x",
                "list",
                "/r/x.jsx",
                "node:1",
                URL,
            ),
        ),
    ] {
        assert!(
            p.contains("Answer directly"),
            "{name} prompt must instruct the model to answer directly: {p}"
        );
        assert!(
            p.contains("extended reasoning") || p.contains("extended thinking"),
            "{name} prompt must explicitly call out extended reasoning: {p}"
        );
    }
}

#[test]
fn build_prompts_pin_toolbar_to_single_text_node() {
    // 2026-05-10 Round 10 regression: a prior /pen-edit run produced a
    // PNG where `.admin-page-top` left-side count rendered as
    // overlapping garbage ("12" stacked on "8") because the model
    // split "전체 128 건" into separate Text nodes inside a Frame
    // that had no flex set. Pin the prompt directive on both
    // platforms so a future prompt edit can't drop the rule.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
        (
            "api",
            build_prompt_api("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
    ] {
        assert!(
            p.contains("SINGLE `<Text>`") || p.contains("ONE `<Text>전체 N건</Text>`"),
            "{name} prompt must pin toolbar count as a single Text node: {p}"
        );
        assert!(
            p.contains("flex=\"row\""),
            "{name} prompt must teach flex=\"row\" for the toolbar Frame: {p}"
        );
    }
}

#[test]
fn build_prompts_warn_that_render_appends_to_avoid_duplicate_sections() {
    // Round 13 regression: a 2026-05-10 e2e produced a PNG where
    // page-head + page-search + page-top appeared TWICE because the
    // model sent Render 2's payload as `<>page-head + page-search +
    // page-top + table-area + paging</>` instead of just
    // `<>table-area + paging</>`. Root cause: model assumed render()
    // replaces children of parent_id, but it actually appends. Pin
    // the explicit warning so future prompt edits keep it.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
        (
            "api",
            build_prompt_api("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
    ] {
        assert!(
            p.contains("APPENDS") || p.contains("appends"),
            "{name} prompt must explain that render() appends (not replaces): {p}"
        );
        assert!(
            p.contains("TWICE")
                || p.contains("twice")
                || p.contains("Re-including")
                || p.contains("re-including"),
            "{name} prompt must warn about the duplicate-section consequence: {p}"
        );
    }
}

#[test]
fn build_prompts_pin_numbered_plain_text_ask_format_for_screen_type() {
    // Round 12: a prior /pen-edit run had the model invoke
    // `AskUserQuestion` (a tool the wrapped CLI exposes but that
    // can't route an answer back through the code-cli pen-edit flow)
    // — the call failed twice (598ms + 744ms wasted) before the
    // model fell back to plain-text Q&A. Pin the prompt directive
    // so the model reaches for plain text + numbered options on
    // the first try.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
        (
            "api",
            build_prompt_api("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
    ] {
        assert!(
            p.contains("AskUserQuestion"),
            "{name} prompt must mention AskUserQuestion (to forbid it): {p}"
        );
        assert!(
            p.contains("plain text") || p.contains("plain-text"),
            "{name} prompt must steer the model toward plain-text Q&A: {p}"
        );
        assert!(
            p.contains("1. Admin") && p.contains("2. Business"),
            "{name} prompt must show the canonical numbered ASK format \
             (1. Admin / 2. Business) so the user can reply just `1` or `2`: {p}"
        );
    }
}

#[test]
fn build_prompts_force_ask_user_for_screen_type() {
    // Round 10: keyword inference for screen type was deleted
    // (`infer_screen_type` is gone, mod.rs forces `screen=None` on
    // every invocation). The prompt is now the sole arbiter of the
    // ASK rule — pin both prompts to call it out so a regression to
    // silent auto-pick is impossible.
    for (name, p) in [
        (
            "cli",
            build_prompt_cli("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
        (
            "api",
            build_prompt_api("/r", "x", None, "x", "list", "/r/x.jsx", "node:1", URL),
        ),
    ] {
        assert!(
            p.contains("ASK THE USER admin vs business"),
            "{name} prompt must include the explicit ASK directive: {p}"
        );
        assert!(
            p.contains("never infer") || p.contains("Never auto-pick"),
            "{name} prompt must forbid keyword auto-inference: {p}"
        );
    }
}

#[test]
fn build_header_msg_includes_variant_in_user_visible_path() {
    let header = build_header_msg(
        OpenMode::Auto,
        Some(ScreenType::Admin),
        "design-notice",
        "detail",
        OpenDecision::Open,
        ProviderMode::Api,
        URL,
    );
    assert!(
        header.contains("design-notice/design-notice-detail.jsx"),
        "header must show the per-variant path: {header}"
    );
}
