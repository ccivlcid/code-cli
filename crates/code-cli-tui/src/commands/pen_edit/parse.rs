//! Pure parsing & inference helpers for `/pen-edit` and `/pen-edit-no-open`.
//!
//! Everything here is environment-free or env-read-only: no `App` access,
//! no async, no I/O. Keeping the inference logic out of `mod.rs` lets the
//! orchestration there stay focused on tokio plumbing and message wiring.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenMode {
    Auto,
    NoOpen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenDecision {
    Open,
    SkipExplicit,
    SkipEnv,
    SkipHeadless,
}

/// Sizing-rule discriminator. Round 10 stopped *constructing* these
/// variants from code-cli (the keyword inferer is gone — user always
/// answers admin vs business inside the model conversation), but the
/// type stays useful: it lets `prompt::screen_rules` keep the
/// per-variant text explicit for the model to apply, and it lets
/// future entry points (e.g., a `--admin` CLI flag, or a
/// `project_config.pen_edit.default_screen`) plug back in without a
/// signature churn. Tests still construct both variants to pin those
/// rule strings.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScreenType {
    Admin,
    Business,
}

impl ScreenType {
    pub(super) fn label(self) -> &'static str {
        match self {
            ScreenType::Admin => "admin",
            ScreenType::Business => "business",
        }
    }
}

/// `None` is "unspecified" — surfaced as a literal string both in the
/// header line and the model prompt, where it triggers the
/// "ASK FIRST" hard rule.
pub(super) fn screen_label(screen: Option<ScreenType>) -> &'static str {
    match screen {
        Some(s) => s.label(),
        None => "unspecified",
    }
}

/// Which transport the model uses to drive the dashboard.
///
/// API providers run code-cli's native tool loop and see the in-process
/// `Pen` tool. Managed CLI providers (Claude/Codex/Gemini CLI) run their
/// own tool loop and don't see code-cli-native tools, so we hand them
/// localhost HTTP curl recipes instead. Both still drive the same
/// `pen-server` and produce identical real-time canvas updates; the CLI
/// path just adds an HTTP roundtrip per call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProviderMode {
    Api,
    Cli,
}

pub(super) fn detect_provider_mode(raw: &str) -> ProviderMode {
    if raw.eq_ignore_ascii_case("cli") {
        ProviderMode::Cli
    } else {
        ProviderMode::Api
    }
}

pub(super) fn resolve_open_decision(mode: OpenMode) -> OpenDecision {
    let env_no_open = std::env::var("CODE_CLI_PEN_NO_OPEN").is_ok();
    let headless = is_headless();
    decide_open_mode(mode, env_no_open, headless)
}

/// Pure helper exercised by tests. Splits "what we read from the
/// environment" from "what decision flows from those reads" so each
/// branch is verifiable without mutating real env vars.
pub(super) fn decide_open_mode(mode: OpenMode, env_no_open: bool, headless: bool) -> OpenDecision {
    match mode {
        OpenMode::NoOpen => OpenDecision::SkipExplicit,
        OpenMode::Auto => {
            if env_no_open {
                OpenDecision::SkipEnv
            } else if headless {
                OpenDecision::SkipHeadless
            } else {
                OpenDecision::Open
            }
        }
    }
}

pub(super) fn is_headless() -> bool {
    if std::env::var("SSH_CONNECTION").is_ok() || std::env::var("SSH_TTY").is_ok() {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        let has_x11 = std::env::var("DISPLAY").is_ok();
        let has_wayland = std::env::var("WAYLAND_DISPLAY").is_ok();
        if !has_x11 && !has_wayland {
            return true;
        }
    }
    // SSH is the cross-OS headless signal. Windows RDP / X-forwarded
    // sessions reach this branch and are treated as interactive: the
    // Tauri webview opens normally over the remote display.
    false
}

/// Outcome of [`parse_idea`] — splits the user's free-text idea into a
/// `domain` (which becomes the folder slug) and a `variant` (which
/// becomes the file suffix `{domain}-{variant}.jsx`).
///
/// Same domain + different variant share a folder; different domains get
/// distinct folders. So
/// `/pen-edit 공지화면 리스트` and `/pen-edit 공지화면 상세` produce
/// `design-{notice-hash}/design-{notice-hash}-list.jsx` and
/// `design-{notice-hash}-detail.jsx` side-by-side, while
/// `/pen-edit 회원가입` lands in its own folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedIdea {
    /// Text used to derive the folder slug via [`idea_to_domain_slug`].
    /// With variant keywords stripped — so iterations on the same domain
    /// (`공지화면 리스트` vs `공지화면 상세`) collapse onto one folder.
    pub domain_text: String,
    /// Canonical variant slug (`list` / `detail` / `popup` / `create` /
    /// `edit` / `search` / project-defined). `None` means the input
    /// gave no signal at all (no explicit `/`-syntax, no dictionary
    /// keyword, no project extra) — the caller MUST ask the user
    /// before proceeding instead of silently defaulting. Round 11
    /// removed the silent default to `list`.
    pub variant: Option<String>,
    /// Whether the variant came from explicit user syntax (`/` or ` :`)
    /// rather than dictionary inference. Reserved for future UX (e.g.,
    /// header line "(variant: list — auto-detected)" vs explicit).
    #[allow(dead_code)]
    pub explicit: bool,
}

/// Built-in dictionary of variant keywords. Kept tiny on purpose:
/// 6 canonical variants × Korean + English aliases. Project configs
/// extend this via `[pen_edit.variants]` in `.code-cli/project.toml`
/// without recompiling.
///
/// Order matters for substring matching — longer / more specific
/// keywords come first so `상세화면` wins over `상세` when both could
/// match the same input.
const BUILTIN_VARIANT_DICT: &[(&str, &str)] = &[
    // detail
    ("상세화면", "detail"),
    ("상세", "detail"),
    ("detail", "detail"),
    // popup
    ("팝업", "popup"),
    ("popup", "popup"),
    ("모달", "popup"),
    ("modal", "popup"),
    // create
    ("신규등록", "create"),
    ("등록", "create"),
    ("작성", "create"),
    ("create", "create"),
    // edit
    ("수정", "edit"),
    ("편집", "edit"),
    ("edit", "edit"),
    // search
    ("검색", "search"),
    ("search", "search"),
    // list (last so others win when they're more specific — e.g.,
    // `목록 검색` should resolve to `search`, not `list`).
    ("리스트", "list"),
    ("목록", "list"),
    ("list", "list"),
];

/// Split user's idea text into (domain, variant). See [`ParsedIdea`].
///
/// Resolution order:
/// 1. Explicit slash syntax `domain/variant` (right-most `/` wins).
/// 2. Explicit colon syntax `domain :variant` (right-most ` :` wins).
/// 3. Dictionary scan: project `extra` first (so teams override
///    built-ins), then [`BUILTIN_VARIANT_DICT`]. The longest matching
///    keyword wins so `상세화면` beats `상세` when both fire.
/// 4. Otherwise `variant = None` — caller must ask the user.
///    Round 11 removed the silent default to `list` per the project's
///    "추론하지 말고 사용자에게 물어보기" rule.
///
/// `extra` is a borrowed map of project-defined keyword → canonical
/// slug, normally `app.engine.project_config.pen_edit.variants`.
pub(super) fn parse_idea(input: &str, extra: &HashMap<String, String>) -> ParsedIdea {
    let raw = input.trim().to_string();

    if let Some((domain_text, variant)) = explicit_split(&raw) {
        let variant = slugify_variant(&variant);
        return ParsedIdea {
            domain_text,
            variant: (!variant.is_empty()).then_some(variant),
            explicit: true,
        };
    }

    if let Some((canonical, matched_kw)) = scan_variant_dict(&raw, extra) {
        let stripped = strip_keyword_ci(&raw, &matched_kw).trim().to_string();
        let domain_text = if stripped.is_empty() {
            raw.clone()
        } else {
            stripped
        };
        return ParsedIdea {
            domain_text,
            variant: Some(canonical),
            explicit: false,
        };
    }

    ParsedIdea {
        domain_text: raw,
        variant: None,
        explicit: false,
    }
}

/// Try `domain/variant` first, then `domain :variant`. Right-most
/// separator wins so a domain containing a literal `/` still parses
/// (rare in Korean, but harmless to support).
fn explicit_split(input: &str) -> Option<(String, String)> {
    if let Some(pos) = input.rfind('/') {
        let (d, v) = input.split_at(pos);
        let v = v.strip_prefix('/').unwrap_or(v);
        let d = d.trim();
        let v = v.trim();
        if !d.is_empty() && !v.is_empty() {
            return Some((d.to_string(), v.to_string()));
        }
    }
    if let Some(pos) = input.rfind(" :") {
        let (d, v) = input.split_at(pos);
        let v = v.strip_prefix(" :").unwrap_or(v);
        let d = d.trim();
        let v = v.trim();
        if !d.is_empty() && !v.is_empty() {
            return Some((d.to_string(), v.to_string()));
        }
    }
    None
}

/// Scan the input for the longest matching variant keyword. Returns
/// `(canonical_slug, matched_keyword_as_in_dict)`. Project `extra`
/// entries are consulted first so teams can override built-in
/// behavior; ties still resolve to the longest keyword.
fn scan_variant_dict(input: &str, extra: &HashMap<String, String>) -> Option<(String, String)> {
    let lower = input.to_lowercase();
    let mut best: Option<(usize, String, String)> = None; // (kw_chars, canonical, matched_kw)

    for (kw, canonical) in extra.iter() {
        consider_match(&lower, kw, canonical, &mut best);
    }
    for (kw, canonical) in BUILTIN_VARIANT_DICT {
        consider_match(&lower, kw, canonical, &mut best);
    }
    best.map(|(_, canonical, kw)| (canonical, kw))
}

fn consider_match(
    lowered_input: &str,
    kw: &str,
    canonical: &str,
    best: &mut Option<(usize, String, String)>,
) {
    let lkw = kw.to_lowercase();
    if lkw.is_empty() || !lowered_input.contains(&lkw) {
        return;
    }
    let kw_chars = lkw.chars().count();
    let better = match best {
        Some((cur_chars, _, _)) => kw_chars > *cur_chars,
        None => true,
    };
    if better {
        *best = Some((kw_chars, canonical.to_string(), kw.to_string()));
    }
}

/// Strip the first case-insensitive occurrence of `kw` from `raw`.
/// `to_lowercase()` is byte-length-preserving for the inputs `/pen-edit`
/// accepts (Korean has no case mapping; ASCII case mapping stays
/// 1-byte → 1-byte), so byte indices line up between `raw` and `lower`.
fn strip_keyword_ci(raw: &str, kw: &str) -> String {
    let lower = raw.to_lowercase();
    let lkw = kw.to_lowercase();
    if lkw.is_empty() {
        return raw.to_string();
    }
    let Some(start) = lower.find(&lkw) else {
        return raw.to_string();
    };
    let end = start + lkw.len();
    let mut out = String::with_capacity(raw.len() - lkw.len());
    out.push_str(&raw[..start]);
    out.push_str(&raw[end..]);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Convert an explicit-syntax variant token into a filesystem-safe
/// slug. Lowercases ASCII, replaces whitespace and punctuation with
/// `-`, and keeps Hangul (and other non-ASCII letters) intact so
/// `/pen-edit 공지화면/통계` produces a `..-통계.jsx` path. Empty
/// input returns "" so the caller can fall back to the default.
fn slugify_variant(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in s.trim().chars().take(40) {
        if ch.is_alphanumeric() {
            for c in ch.to_lowercase() {
                out.push(c);
            }
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub(super) fn idea_to_domain_slug(idea: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in idea.trim().chars().take(80) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if !trimmed.is_empty() {
        return trimmed;
    }
    let cleaned = idea.trim();
    if cleaned.is_empty() {
        return "design".to_string();
    }
    // Non-ASCII inputs (Korean/Chinese/Japanese) and pure-symbol
    // inputs would otherwise all collapse onto the literal slug
    // "design", which means consecutive `/pen-edit 공지사항` and
    // `/pen-edit 메뉴` runs overwrite the same `design.jsx` file.
    // Append a deterministic short hash (djb2, lower 32 bits as hex)
    // so each distinct idea gets its own folder while staying
    // reproducible across runs of the same input.
    let h: u64 = cleaned.bytes().fold(5381u64, |acc, b| {
        acc.wrapping_mul(33).wrapping_add(b as u64)
    });
    format!("design-{:08x}", h as u32)
}

pub(super) fn display_cwd(raw: &str) -> String {
    if raw.is_empty() {
        ".".to_string()
    } else {
        raw.to_string()
    }
}
