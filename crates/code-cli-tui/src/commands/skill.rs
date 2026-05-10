//! Slash commands — skill registry: list/enable/disable/reload.
//!
//! 사용법:
//!   /skill                  → 등록된 스킬 목록 + 활성 상태
//!   /skill list             → 위와 동일
//!   /skill enable <name>    → 스킬 활성화
//!   /skill disable <name>   → 스킬 비활성화
//!   /skill reload           → 디스크에서 다시 스캔

use crate::*;

pub(super) fn cmd_skill(app: &mut App, arg: &str) {
    let arg = arg.trim();
    let mut parts = arg.splitn(2, ' ');
    let sub = parts.next().unwrap_or("").trim();
    let rest = parts.next().unwrap_or("").trim();

    match sub {
        "" | "list" => list_skills(app),
        "enable" => enable_skill(app, rest),
        "disable" => disable_skill(app, rest),
        "reload" => reload_skills(app),
        _ => {
            app.push_system_msg(i18n::t("msg.skill.usage", app.lang()).to_string());
        }
    }
}

fn list_skills(app: &mut App) {
    if app.skill_registry.is_empty() {
        app.push_system_msg(i18n::t("msg.skill.no_skills", app.lang()).to_string());
        return;
    }
    let mut lines: Vec<String> = app
        .skill_registry
        .all()
        .map(|s| {
            let mark = if app.active_skills.contains(&s.meta.name) {
                "●"
            } else {
                "○"
            };
            let desc = if s.meta.description.is_empty() {
                "—".to_string()
            } else {
                s.meta.description.clone()
            };
            format!("  {} {} — {}", mark, s.meta.name, desc)
        })
        .collect();
    lines.sort();
    app.push_system_msg(format!(
        "{} ({} {}, {} {}):\n{}",
        i18n::t("msg.skill.list_header", app.lang()),
        app.skill_registry.len(),
        i18n::t("msg.skill.loaded", app.lang()),
        app.active_skills.len(),
        i18n::t("msg.active", app.lang()),
        lines.join("\n")
    ));
}

fn enable_skill(app: &mut App, name: &str) {
    if name.is_empty() {
        app.push_system_msg(i18n::t("msg.skill.usage_enable", app.lang()).to_string());
        return;
    }
    let Some(body) = app.skill_registry.get(name).map(|skill| skill.body.clone()) else {
        app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.skill.unknown", app.lang()),
            name
        ));
        return;
    };
    if !app.active_skills.insert(name.to_string()) {
        app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.skill.already_active", app.lang()),
            name
        ));
        return;
    }
    // body는 sync_skills_to_engine이 system prompt에 합성하므로 직접 messages에 push할 필요 없음.
    let _ = body; // silence unused warning; lookup above was the existence check
    app.sync_skills_to_engine();
    app.push_system_msg(format!(
        "✓ {}: {}",
        i18n::t("msg.skill.enabled", app.lang()),
        name
    ));
}

fn disable_skill(app: &mut App, name: &str) {
    if name.is_empty() {
        app.push_system_msg(i18n::t("msg.skill.usage_disable", app.lang()).to_string());
        return;
    }
    if app.active_skills.remove(name) {
        app.sync_skills_to_engine();
        app.push_system_msg(format!(
            "✓ {}: {}",
            i18n::t("msg.skill.disabled", app.lang()),
            name
        ));
    } else {
        app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.skill.not_active", app.lang()),
            name
        ));
    }
}

/// `/<skill-name>` slash dispatch: expand the skill's body as a user message
/// (one-shot, similar to alias). Returns `true` if matched.
pub(super) fn try_dispatch_skill_as_command(app: &mut App, slash: &str) -> bool {
    let key = slash.trim_start_matches('/');
    let Some(skill) = app.skill_registry.get(key) else {
        return false;
    };
    let body = skill.body.clone();
    let name = skill.meta.name.clone();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!("Skill: /{} → {}", name, skill.source_path.display()),
    });
    app.pending_action = Some(PendingAction::SkillSubmit { name, body });
    true
}

/// `/skills` — popup overlay that pairs the skill authoring guide with the
/// currently loaded skill registry, so a user typing `/skills` once gets
/// both "how do I write one?" and "what's already loaded?" in a single view.
/// Closing keys (Esc) live in `event::dispatch_key`.
pub(super) fn cmd_skills_overlay(app: &mut App) {
    app.reload_skill_registry_from_disk();
    app.overlays.skills_help_scroll = 0;
    app.overlays.skills_help_visible = true;
}

fn reload_skills(app: &mut App) {
    let cwd = std::path::PathBuf::from(&app.cwd);
    app.skill_registry = code_cli_core::skills::SkillRegistry::load(&cwd);
    // 비활성화된 사라진 스킬은 active 셋에서 정리
    let alive: std::collections::HashSet<String> = app
        .skill_registry
        .all()
        .map(|s| s.meta.name.clone())
        .collect();
    app.active_skills.retain(|name| alive.contains(name));
    app.sync_skills_to_engine();
    // 스킬 frontmatter의 hooks도 같이 재로딩 — settings.json + skill 모두 다시 머지된다.
    let hook_count = app.engine.reload_hooks();
    app.push_system_msg(format!(
        "{} {} ({}: {}), {} {}.",
        i18n::t("msg.skill.reloaded", app.lang()),
        app.skill_registry.len(),
        i18n::t("msg.active", app.lang()),
        app.active_skills.len(),
        hook_count,
        i18n::t("msg.skill.hooks", app.lang()),
    ));
}
