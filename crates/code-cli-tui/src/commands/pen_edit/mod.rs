//! Slash commands `/pen-edit`, `/pen-edit-no-open` — drive the
//! pen-pwa Tauri dashboard for a design session.
//!
//! Both share the same workflow prompt; only the auto-open behavior
//! differs:
//!
//! | Command              | Auto-open behavior                                                       |
//! |----------------------|--------------------------------------------------------------------------|
//! | `/pen-edit`          | Smart: skip if `CODE_CLI_PEN_NO_OPEN=1` or headless session, else open.   |
//! | `/pen-edit-no-open`  | Never open. URL is shown in the system message; user opens manually.     |
//!
//! See `docs/PEN_INTEGRATION_PLAN.md` Phase 4 for the design. The
//! OS-browser fallback documented there has since been removed —
//! `open_dashboard` is Tauri-only.
//!
//! ### Module layout
//!
//! - [`parse`]   — pure inference / parsing (screen type, domain slug, open decision)
//! - [`prompt`]  — model-facing prompt template assembly + sizing rules
//! - [`stub`]    — JSX stub path layout and minimal-content template
//! - [`ui_msg`]  — user-visible chat-area messages (header / display prompt)
//! - [`tests`]   — unit tests (separated to keep production code under the 500-line cap)
//!
//! ### Concurrency
//!
//! Re-invoking `/pen-edit` while a previous prep pipeline is still
//! in flight cancels the prior task at the next `tokio::select!`
//! checkpoint instead of silently replacing `pen_event_rx` /
//! `pen_prep_rx` (which would orphan the first task's status &
//! outcome messages into dropped channels).

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::actions::reject_if_background_running;
use crate::*;

mod parse;
mod prompt;
mod stub;
mod ui_msg;

#[cfg(test)]
mod tests;

use parse::{
    OpenDecision, OpenMode, ProviderMode, ScreenType, detect_provider_mode, display_cwd,
    idea_to_domain_slug, parse_idea, resolve_open_decision,
};
use prompt::{build_prompt_api, build_prompt_cli};
use stub::{
    build_minimal_stub_content, next_free_variant_suffix, prepare_stub_path, rotate_to_backup,
    variant_file_path,
};
use ui_msg::{build_display_prompt, build_header_msg};

/// Maximum time the prep pipeline waits for the PWA inside the Tauri
/// webview to register over WebSocket. After warmup the webview has to
/// finish first paint for `/health` to flip to `ok`; on cold cache
/// that can take several seconds. 60s leaves room without making the
/// TUI feel hung.
const PREP_DASHBOARD_TIMEOUT: Duration = Duration::from_secs(60);
const HELP: &str = "Usage:\n  \
                    /pen-edit <도메인 설명>          - smart: launch Tauri dashboard unless env/headless suppresses\n  \
                    /pen-edit-no-open <도메인 설명>  - manual: show URL only, no auto-launch";

pub(super) fn cmd_pen_edit(app: &mut App, arg: &str) {
    run(app, arg, OpenMode::Auto);
}

pub(super) fn cmd_pen_edit_no_open(app: &mut App, arg: &str) {
    run(app, arg, OpenMode::NoOpen);
}

fn run(app: &mut App, arg: &str, mode: OpenMode) {
    if reject_if_background_running(app) {
        return;
    }
    let arg = arg.trim();
    if arg.is_empty() || matches!(arg, "help" | "--help" | "-h" | "?") {
        app.push_system_msg(HELP.to_string());
        return;
    }

    // Cancel any in-flight prep pipeline before starting a new one.
    // Without this, the second invocation would replace
    // `pen_event_rx`/`pen_prep_rx` and the first task's status &
    // outcome messages would silently land in dropped channels.
    if let Some(prev) = app.bg_tasks.pen_prep_cancel.take() {
        prev.cancel();
        app.push_system_msg(
            "ℹ pen-edit: cancelling previous in-flight prep before restarting.".to_string(),
        );
    }

    // `parse_idea` splits the idea text into (domain, variant) using
    // explicit `domain/variant` syntax first, then a built-in keyword
    // dictionary, then project-defined extras from
    // `.code-cli/project.toml [pen_edit.variants]`. Folder = domain,
    // file = `{slug}-{variant}.jsx` so iterating on the same domain
    // (`공지화면 리스트` / `공지화면 상세`) shares one folder while
    // distinct domains stay isolated.
    let extra_variants = app.engine.project_config.pen_edit.variants.clone();
    let parsed = parse_idea(arg, &extra_variants);
    // Round 11: when input gave no variant signal at all (no
    // `domain/variant` syntax, no dictionary keyword, no project
    // extra), don't silently default to `list` — open the variant
    // picker overlay and stash the original (idea, mode) so the
    // dispatcher can re-invoke `cmd_pen_edit{,_no_open}` once the
    // user picks. Per the project's "추론하지 말고 사용자에게 물어보기"
    // rule.
    let Some(variant) = parsed.variant.clone() else {
        open_pen_edit_variant_picker(app, arg, mode);
        return;
    };
    // Screen type is intentionally NEVER inferred from input keywords —
    // an admin/business misclassification picks the wrong sizing rules
    // (input height 32 vs 39, popup radius 0 vs 7, border #d3d3d3 vs
    // #ccc) and the user only notices in the rendered PNG. Forcing
    // `None` makes the prompt's "ASK THE USER (admin vs business)
    // before first render()" rule fire on every invocation.
    let screen: Option<ScreenType> = None;
    let domain = idea_to_domain_slug(&parsed.domain_text);
    // Round 14: surface a target-file conflict to the user before
    // launching the prep pipeline. Without this check, a second
    // `/pen-edit 공지화면 리스트` silently overwrites the previous
    // deliverable. The picker offers overwrite-with-backup, save-as-
    // new (auto -N suffix), or cancel.
    let cwd_str = display_cwd(&app.cwd);
    if variant_file_path(&cwd_str, &domain, &variant).exists() {
        open_pen_edit_conflict_picker(app, &parsed.domain_text, &variant, mode);
        return;
    }
    let decision = resolve_open_decision(mode);
    let pmode = detect_provider_mode(&app.provider_mode);
    let pen_url = code_cli_tools::pen::PenHandle::shared().configured_url();

    app.push_system_msg(build_header_msg(
        mode, screen, &domain, &variant, decision, pmode, &pen_url,
    ));

    let (status_tx, status_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let (outcome_tx, outcome_rx) = tokio::sync::mpsc::unbounded_channel::<PenPrepOutcome>();
    app.bg_tasks.pen_event_rx = Some(status_rx);
    app.bg_tasks.pen_prep_rx = Some(outcome_rx);

    let cancel = CancellationToken::new();
    app.bg_tasks.pen_prep_cancel = Some(cancel.clone());

    let request = PenPrepRequest {
        cwd: display_cwd(&app.cwd),
        idea: arg.to_string(),
        domain,
        variant,
        screen,
        pmode,
    };
    spawn_prep_pipeline(request, decision, cancel, status_tx, outcome_tx);
}

/// Snapshot of everything the prep pipeline needs to build the final
/// hidden-submit prompt. Cloning is cheap (small strings) and lets the
/// async task own a copy without borrowing from `App`.
#[derive(Debug, Clone)]
struct PenPrepRequest {
    cwd: String,
    idea: String,
    domain: String,
    variant: String,
    screen: Option<ScreenType>,
    pmode: ProviderMode,
}

/// What `prep_pipeline` returns to the TUI poll loop.
///
/// `Ready` carries the *final* hidden-submit prompt (with `rootId`,
/// stub path, and dashboard URL already substituted) so the polling
/// code just sets `pending_action`. `Failed` carries a user-visible
/// message that goes straight to the system chat — every failure
/// path produces one and only one `Failed`.
#[derive(Debug)]
pub(crate) enum PenPrepOutcome {
    Ready { prompt: String, display: String },
    Failed(String),
}

/// Code-enforced workflow for `/pen-edit`: warmup → launch Tauri shell
/// → wait for the PWA to register → write a minimal stub → bind via
/// `open_jsx` → emit the short prompt the model actually executes.
/// Replaces the previous "ask the model nicely to poll, write a stub,
/// and bind" approach, which was unreliable across providers (Gemini
/// 3.1 in particular would skip Step 0 and dump a fully-authored file).
fn spawn_prep_pipeline(
    request: PenPrepRequest,
    decision: OpenDecision,
    cancel: CancellationToken,
    status_tx: UnboundedSender<String>,
    outcome_tx: UnboundedSender<PenPrepOutcome>,
) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        let _ = outcome_tx.send(PenPrepOutcome::Failed(
            "\u{2715} pen-edit: no tokio runtime; cannot start prep pipeline.".to_string(),
        ));
        return;
    };
    rt.spawn(async move { prep_pipeline(request, decision, cancel, status_tx, outcome_tx).await });
}

/// Run `fut` with cooperative cancellation. Returns `Some(value)` if
/// the future completes, `None` if `cancel` fires first. `biased`
/// makes the cancel branch poll first so a token cancelled before
/// the future is even scheduled still wins the race.
async fn cancellable<F, T>(cancel: &CancellationToken, fut: F) -> Option<T>
where
    F: Future<Output = T>,
{
    tokio::select! {
        biased;
        _ = cancel.cancelled() => None,
        v = fut => Some(v),
    }
}

fn cancelled_outcome() -> PenPrepOutcome {
    PenPrepOutcome::Failed(
        "\u{2715} pen-edit: cancelled (a newer /pen-edit took over).".to_string(),
    )
}

async fn prep_pipeline(
    request: PenPrepRequest,
    decision: OpenDecision,
    cancel: CancellationToken,
    status_tx: UnboundedSender<String>,
    outcome_tx: UnboundedSender<PenPrepOutcome>,
) {
    let handle = code_cli_tools::pen::PenHandle::shared();

    let Some(warm_result) = cancellable(&cancel, handle.warmup()).await else {
        let _ = outcome_tx.send(cancelled_outcome());
        return;
    };
    if let Err(err) = warm_result {
        let configured = handle.configured_url();
        let port = configured.rsplit(':').next().unwrap_or("9515");
        let _ = outcome_tx.send(PenPrepOutcome::Failed(format!(
            "\u{2715} pen-edit: pen-server failed to bind {configured} ({err}). \
             Another process may already hold the port. \
             Free it (PowerShell: \
             `Get-Process -Id (Get-NetTCPConnection -LocalPort {port}).OwningProcess`) \
             and rerun /pen-edit."
        )));
        return;
    }

    // After warmup, the actual bound URL is authoritative — pulled
    // from the listener's `local_addr`, which is what the model and
    // user need to talk to (not the configured request).
    let pen_url = handle.bound_url().await;

    if matches!(decision, OpenDecision::Open) {
        // Tauri-only since the OS-browser fallback was removed
        // (`CODE_CLI_PEN_USE_BROWSER` and the `LaunchedBrowser` outcome
        // are gone). Errors fail loudly through `outcome_tx` so the
        // user sees exactly why the dashboard didn't open instead of
        // a silent re-route.
        match code_cli_tools::dashboard::open_dashboard(&pen_url) {
            Ok(code_cli_tools::dashboard::DashboardOutcome::LaunchedShell) => {
                let _ = status_tx.send("\u{2713} launched Tauri dashboard window".to_string());
            }
            Ok(code_cli_tools::dashboard::DashboardOutcome::ReusedShell) => {
                let _ =
                    status_tx.send("\u{2713} reusing existing Tauri dashboard window".to_string());
            }
            Err(err) => {
                let _ =
                    outcome_tx.send(PenPrepOutcome::Failed(format!("\u{2715} pen-edit: {err}")));
                return;
            }
        }
    }

    let _ = status_tx.send(format!("\u{23F3} waiting for dashboard at {pen_url}..."));
    let token = match cancellable(&cancel, handle.wait_for_client(PREP_DASHBOARD_TIMEOUT)).await {
        Some(Ok(Some(t))) => Some(t),
        Some(Ok(None)) => {
            let _ = outcome_tx.send(PenPrepOutcome::Failed(format!(
                "\u{2715} pen-edit: Tauri dashboard didn't register with pen-server within {}s. \
                 Verify the webview window opened and rerun /pen-edit.",
                PREP_DASHBOARD_TIMEOUT.as_secs()
            )));
            return;
        }
        Some(Err(err)) => {
            let _ = outcome_tx.send(PenPrepOutcome::Failed(format!(
                "\u{2715} pen-edit: pen-server is not running ({err})."
            )));
            return;
        }
        None => {
            let _ = outcome_tx.send(cancelled_outcome());
            return;
        }
    };
    let _ = status_tx.send("\u{2713} dashboard connected".to_string());

    let stub_path = match prepare_stub_path(&request.cwd, &request.domain, &request.variant).await {
        Ok(p) => p,
        Err(err) => {
            let _ = outcome_tx.send(PenPrepOutcome::Failed(format!(
                "\u{2715} pen-edit: failed to prepare stub directory: {err}"
            )));
            return;
        }
    };
    // Variant lives in the file name (`{slug}-{variant}.jsx`), so
    // re-running the same `domain + variant` overwrites by design and
    // a different variant lands in a sibling file. There's no React-
    // module/canvas-shape conflict to recover from anymore — the prior
    // backup-rotation mechanism is gone.
    let stub_existed = tokio::fs::metadata(&stub_path).await.is_ok();
    let _ = status_tx.send(if stub_existed {
        format!(
            "\u{2713} overwriting existing variant: {} (B-1 will replace contents on completion)",
            stub_path.display()
        )
    } else {
        format!(
            "\u{2713} dashboard ready: {} (auto-written on completion alongside .css + screenshot)",
            stub_path.display()
        )
    });

    if cancel.is_cancelled() {
        let _ = outcome_tx.send(cancelled_outcome());
        return;
    }

    let initial_content = build_minimal_stub_content(request.screen, &request.idea);
    let cwd_path = PathBuf::from(&request.cwd);
    let bind_outcome = match cancellable(
        &cancel,
        handle.open_jsx(
            &stub_path.to_string_lossy(),
            Some(&request.cwd),
            Some(&cwd_path),
            Some(&initial_content),
        ),
    )
    .await
    {
        Some(Ok(o)) => o,
        Some(Err(err)) => {
            let _ = outcome_tx.send(PenPrepOutcome::Failed(format!(
                "\u{2715} pen-edit: failed to bind .jsx: {err}"
            )));
            return;
        }
        None => {
            let _ = outcome_tx.send(cancelled_outcome());
            return;
        }
    };
    let root_id = bind_outcome.root_id.unwrap_or_default();
    let root_label = if root_id.is_empty() {
        "(null)".to_string()
    } else {
        root_id.clone()
    };
    let _ = status_tx.send(format!("\u{2713} bound to dashboard, rootId={root_label}"));

    // CLI providers spawn an external CLI subprocess that does its
    // own shell-driven curl. To keep the bearer token out of the
    // model's persistent conversation log we hand it to the
    // subprocess via the process env (`CODE_CLI_PEN_TOKEN`) and refer
    // to it as `$CODE_CLI_PEN_TOKEN` from inside the prompt. The
    // token lifecycle (issuance, rotation on reload) lives on
    // `PenHandle`, so the actual setenv call lives there too.
    if matches!(request.pmode, ProviderMode::Cli)
        && let Some(t) = token.as_deref()
    {
        handle.install_subprocess_token(t);
    }

    let stub_str = stub_path.to_string_lossy().to_string();
    let prompt = match request.pmode {
        ProviderMode::Api => build_prompt_api(
            &request.cwd,
            &request.idea,
            request.screen,
            &request.domain,
            &request.variant,
            &stub_str,
            &root_id,
            &pen_url,
        ),
        ProviderMode::Cli => build_prompt_cli(
            &request.cwd,
            &request.idea,
            request.screen,
            &request.domain,
            &request.variant,
            &stub_str,
            &root_id,
            &pen_url,
        ),
    };
    let display = build_display_prompt(
        &request.idea,
        request.screen,
        &request.domain,
        &request.variant,
    );
    let _ = outcome_tx.send(PenPrepOutcome::Ready { prompt, display });
}

/// Six canonical screen variants the variant picker offers when the
/// user's input gave no explicit `/`-syntax / dictionary keyword /
/// project-extra hint. `(label_for_picker, canonical_slug)`. The
/// terminal sentinel value [`VARIANT_PICK_CUSTOM`] is appended as a
/// 7th option for users wanting a free-text variant (e.g., `통계`,
/// `dashboard`).
const VARIANT_PICKER_CHOICES: &[(&str, &str)] = &[
    ("리스트 (list)", "list"),
    ("상세 (detail)", "detail"),
    ("팝업 (popup)", "popup"),
    ("등록 (create)", "create"),
    ("수정 (edit)", "edit"),
    ("검색 (search)", "search"),
];

/// Picker option value that means "user wants to type a custom
/// variant". Caught by [`apply_pen_edit_variant_selection`] which
/// pre-fills the input box with `/pen-edit {idea}/` so the user can
/// just append the custom variant name + Enter.
const VARIANT_PICK_CUSTOM: &str = "__custom__";

/// Push the variant-picker overlay and stash the original invocation
/// args on `app.pen_edit_pending_arg` so the dispatcher can re-invoke
/// `cmd_pen_edit{,_no_open}` once the user picks. The `is_no_open`
/// flag captures which command (`/pen-edit` vs `/pen-edit-no-open`)
/// was used, so re-invocation routes back to the same one.
fn open_pen_edit_variant_picker(app: &mut App, idea: &str, mode: OpenMode) {
    let is_no_open = matches!(mode, OpenMode::NoOpen);
    app.pen_edit_pending_arg = Some((idea.to_string(), is_no_open));

    let mut items: Vec<PickerItem> = VARIANT_PICKER_CHOICES
        .iter()
        .map(|(label, value)| PickerItem {
            label: (*label).to_string(),
            value: (*value).to_string(),
            hint: String::new(),
            is_separator: false,
        })
        .collect();
    // 7th option: free-text custom variant. Selecting it pre-fills the
    // input line with `/pen-edit {idea}/` so the user can just type
    // the variant name (e.g., `통계`, `dashboard`, `report`) and hit
    // Enter — no extra typing of the verbose path.
    items.push(PickerItem {
        label: "직접 입력 (custom)".to_string(),
        value: VARIANT_PICK_CUSTOM.to_string(),
        hint: "input box에 prefill됨".to_string(),
        is_separator: false,
    });

    app.overlays.picker = Some(Picker {
        title: format!("/pen-edit \"{idea}\" — 어떤 화면?"),
        items,
        selected: 0,
        scroll: 0,
        filter: String::new(),
        action: PickerAction::PenEditVariant,
    });
    app.push_system_msg(format!(
        "ℹ pen-edit: \"{idea}\" 화면 종류가 명확하지 않습니다. \
         picker에서 선택하거나 Esc로 취소하세요."
    ));
}

/// Picker dispatcher entry point — called by `apply_picker_selection`
/// when the user confirms a `PenEditVariant` choice. Pops the stashed
/// `(idea, is_no_open)`, builds the explicit `{idea}/{value}` syntax
/// (which `parse_idea`'s explicit-split branch handles deterministically
/// without going through the dictionary), and re-invokes the right
/// pen-edit command so the now-complete arg goes through the normal
/// prep pipeline.
pub(crate) fn apply_pen_edit_variant_selection(app: &mut App, value: &str) {
    let Some((idea, is_no_open)) = app.pen_edit_pending_arg.take() else {
        // Picker fired without a stashed context — pen-edit was
        // cancelled or the App was reloaded. Surface a soft note
        // instead of silently dropping the click.
        app.push_system_msg(
            "ℹ pen-edit: variant selection ignored — no /pen-edit invocation pending.".to_string(),
        );
        return;
    };
    // "직접 입력" — instead of running pen-edit immediately, pre-fill
    // the input line with the verbose `/pen-edit {idea}/` form so the
    // user just appends the custom variant name + Enter. We do NOT
    // submit on the user's behalf because the variant is free text
    // and the user might want to edit the idea slug too.
    if value == VARIANT_PICK_CUSTOM {
        let cmd = if is_no_open {
            "/pen-edit-no-open"
        } else {
            "/pen-edit"
        };
        app.input_set(format!("{cmd} {idea}/"));
        return;
    }
    let new_arg = format!("{idea}/{value}");
    if is_no_open {
        cmd_pen_edit_no_open(app, &new_arg);
    } else {
        cmd_pen_edit(app, &new_arg);
    }
}

// ────────────────────────────────────────────────────────────────────
// Conflict picker — Round 14. Surfaces existing-file overwrite to the
// user before the prep pipeline silently clobbers prior work.
// ────────────────────────────────────────────────────────────────────

/// Picker option sentinels for the conflict picker. Strings rather
/// than an enum because the picker dispatcher routes by string value.
const CONFLICT_PICK_OVERWRITE: &str = "__overwrite__";
const CONFLICT_PICK_NEW: &str = "__new__";
const CONFLICT_PICK_CANCEL: &str = "__cancel__";

/// Open the conflict picker. Stashes `(domain_text, variant,
/// is_no_open)` so the dispatcher can rotate the existing file or
/// pick a fresh suffix and re-invoke `cmd_pen_edit{,_no_open}` with
/// explicit `{domain_text}/{variant}` syntax (which bypasses the
/// dictionary on the second pass).
fn open_pen_edit_conflict_picker(app: &mut App, domain_text: &str, variant: &str, mode: OpenMode) {
    let is_no_open = matches!(mode, OpenMode::NoOpen);
    let cwd = display_cwd(&app.cwd);
    let domain = idea_to_domain_slug(domain_text);
    let path = variant_file_path(&cwd, &domain, variant);

    app.pen_edit_pending_conflict =
        Some((domain_text.to_string(), variant.to_string(), is_no_open));

    let next_new = next_free_variant_suffix(&cwd, &domain, variant);
    let items = vec![
        PickerItem {
            label: "덮어쓰기 (기존을 .bak.jsx로 백업)".to_string(),
            value: CONFLICT_PICK_OVERWRITE.to_string(),
            hint: format!("{domain}-{variant}.jsx → {domain}-{variant}.bak.jsx"),
            is_separator: false,
        },
        PickerItem {
            label: format!("새 파일로 ({domain}-{next_new}.jsx)"),
            value: CONFLICT_PICK_NEW.to_string(),
            hint: "기존 파일 보존".to_string(),
            is_separator: false,
        },
        PickerItem {
            label: "취소".to_string(),
            value: CONFLICT_PICK_CANCEL.to_string(),
            hint: "이번 호출 중단".to_string(),
            is_separator: false,
        },
    ];

    app.overlays.picker = Some(Picker {
        title: format!("⚠ {} 이미 존재", path.display()),
        items,
        selected: 0,
        scroll: 0,
        filter: String::new(),
        action: PickerAction::PenEditConflict,
    });
}

/// Picker dispatcher entry — pops the stashed conflict context and
/// executes the chosen action. `cmd_pen_edit{,_no_open}` is re-invoked
/// with explicit `{domain_text}/{variant}` syntax so the second pass
/// goes through `parse_idea`'s explicit-split branch (no dictionary
/// involvement) and lands deterministically.
pub(crate) fn apply_pen_edit_conflict_selection(app: &mut App, value: &str) {
    let Some((domain_text, variant, is_no_open)) = app.pen_edit_pending_conflict.take() else {
        app.push_system_msg(
            "ℹ pen-edit: conflict selection ignored — no /pen-edit invocation pending.".to_string(),
        );
        return;
    };
    let cwd = display_cwd(&app.cwd);
    let domain = idea_to_domain_slug(&domain_text);
    let target = variant_file_path(&cwd, &domain, &variant);

    match value {
        CONFLICT_PICK_CANCEL => {
            app.push_system_msg("✗ pen-edit: cancelled — existing file untouched.".to_string());
        }
        CONFLICT_PICK_OVERWRITE => match rotate_to_backup(&target) {
            Ok(bak) => {
                app.push_system_msg(format!(
                    "✓ pen-edit: backed up existing → {}; proceeding with overwrite.",
                    bak.display()
                ));
                let new_arg = format!("{domain_text}/{variant}");
                if is_no_open {
                    cmd_pen_edit_no_open(app, &new_arg);
                } else {
                    cmd_pen_edit(app, &new_arg);
                }
            }
            Err(err) => {
                app.push_system_msg(format!(
                    "✗ pen-edit: backup failed ({err}); existing file untouched."
                ));
            }
        },
        CONFLICT_PICK_NEW => {
            let next = next_free_variant_suffix(&cwd, &domain, &variant);
            app.push_system_msg(format!(
                "✓ pen-edit: saving as new variant `{next}` (기존 `{variant}` 보존)."
            ));
            let new_arg = format!("{domain_text}/{next}");
            if is_no_open {
                cmd_pen_edit_no_open(app, &new_arg);
            } else {
                cmd_pen_edit(app, &new_arg);
            }
        }
        other => {
            app.push_system_msg(format!(
                "ℹ pen-edit: unrecognised conflict choice {other:?} — no action."
            ));
        }
    }
}
