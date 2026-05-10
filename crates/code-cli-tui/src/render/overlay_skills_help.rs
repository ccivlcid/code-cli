//! `/skills` popup: skill authoring guide + live registry side-by-side.
//!
//! Designed as a single, scrollable Paragraph so the implementation stays
//! short and the user can PageUp/PageDown through the whole document.
//! Centered modal; width capped at 84 cols so it stays readable on wide
//! terminals; height grows with the available pane.
//!
//! Body copy is localized via `copy_for(app.lang())` so the same overlay
//! reads naturally in English or Korean — frontmatter samples and slash
//! command tokens stay verbatim because they are literal source text.

use crate::{App, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
};

use super::overlay_shared::centered_rect;

/// Maximum visible width in cells. Wider terminals leave horizontal margin
/// instead of stretching the modal — long lines hurt scan-ability.
const MAX_WIDTH: u16 = 84;
/// Maximum visible height in rows. Taller than `render_help_overlay` because
/// this overlay carries both a guide and a list.
const MAX_HEIGHT: u16 = 32;

/// Localized copy for the overlay. All `&'static str` so it composes cleanly
/// into ratatui `Span`s without extra allocations per frame.
struct SkillsCopy {
    title_prefix: &'static str,
    title_loaded: &'static str,
    title_active: &'static str,
    footer: &'static str,
    section_guide: &'static str,
    intro: &'static str,
    project_label: &'static str,
    user_label: &'static str,
    override_note: &'static str,
    yaml_intro: &'static str,
    code_desc_value: &'static str,
    code_body_note: &'static str,
    fm_header: &'static str,
    fm_required: &'static str,
    fm_optional: &'static str,
    fm_name_desc: &'static str,
    fm_description_desc: &'static str,
    fm_triggers_desc: &'static str,
    fm_tools_desc: &'static str,
    fm_hooks_desc: &'static str,
    activation_header: &'static str,
    activation_manual: &'static str,
    activation_oneshot: &'static str,
    activation_trigger_key: &'static str,
    activation_trigger_value: &'static str,
    section_registry: &'static str,
    empty_message: &'static str,
}

fn copy_for(lang: &str) -> SkillsCopy {
    if lang == "ko" {
        SkillsCopy {
            title_prefix: " 스킬 · 작성 가이드 & 등록 목록  (",
            title_loaded: "개 로드됨",
            title_active: "개 활성",
            footer: "  ●=활성  ○=비활성    PageUp/PageDown=스크롤    Esc=닫기",
            section_guide: "  ▍ 스킬 만드는 법",
            intro: "  다음 경로 중 하나에 SKILL.md 파일을 만드세요:",
            project_label: "    프로젝트: ",
            user_label: "    사용자:   ",
            override_note: "  같은 이름이 충돌하면 프로젝트 스킬이 사용자 스킬을 덮어씁니다.",
            yaml_intro: "  각 스킬은 YAML frontmatter가 있는 마크다운입니다:",
            code_desc_value: "description: 한 줄 요약",
            code_body_note: "본문 마크다운이 스킬 프롬프트가 됩니다.",
            fm_header: "  Frontmatter 필드:",
            fm_required: "필수",
            fm_optional: "선택",
            fm_name_desc: "스킬의 안정된 식별 이름",
            fm_description_desc: "모델에 노출되는 카탈로그 설명",
            fm_triggers_desc: "한 턴 동안 자동 활성화시킬 키워드",
            fm_tools_desc: "모델용 도구 사용 가이드",
            fm_hooks_desc: "엔진에 머지될 라이프사이클 훅",
            activation_header: "  활성화 방법:",
            activation_manual: "수동 활성화",
            activation_oneshot: "1회성 디스패치",
            activation_trigger_key: "프롬프트의 트리거 단어",
            activation_trigger_value: "해당 턴에 자동 활성화",
            section_registry: "  ▍ 등록된 스킬",
            empty_message: "    (등록된 스킬이 없습니다 — .code-cli/skills/<name>/SKILL.md 를 만들고 /skill reload 를 실행하세요)",
        }
    } else {
        SkillsCopy {
            title_prefix: " Skills · authoring guide & registry  (",
            title_loaded: " loaded",
            title_active: " active",
            footer: "  ●=active  ○=idle    PageUp/PageDown=scroll    Esc=close",
            section_guide: "  ▍ How to create a skill",
            intro: "  Create a SKILL.md file at one of:",
            project_label: "    project: ",
            user_label: "    user:    ",
            override_note: "  Project skills override user skills with the same name.",
            yaml_intro: "  Each skill is markdown with YAML frontmatter:",
            code_desc_value: "description: One-line summary",
            code_body_note: "Body markdown becomes the skill prompt.",
            fm_header: "  Frontmatter fields:",
            fm_required: "required",
            fm_optional: "optional",
            fm_name_desc: "Stable skill name",
            fm_description_desc: "Catalog blurb shown to the model",
            fm_triggers_desc: "Words that auto-activate this skill for a turn",
            fm_tools_desc: "Tool guidance for the model",
            fm_hooks_desc: "Lifecycle hooks merged into the engine",
            activation_header: "  Activation:",
            activation_manual: "Manual activation",
            activation_oneshot: "One-shot dispatch",
            activation_trigger_key: "trigger word in prompt",
            activation_trigger_value: "Auto-activate this skill for that turn",
            section_registry: "  ▍ Registered skills",
            empty_message: "    (no skills loaded — create one at .code-cli/skills/<name>/SKILL.md and run /skill reload)",
        }
    }
}

pub(crate) fn render_skills_help_overlay(f: &mut Frame, app: &App, messages_area: Rect) {
    let inner_w = messages_area.width.saturating_sub(2);
    let width = inner_w.min(MAX_WIDTH).max(36.min(inner_w));
    let inner_h = messages_area.height.saturating_sub(1);
    let height = inner_h.min(MAX_HEIGHT).max(10.min(inner_h));
    if width == 0 || height == 0 {
        return;
    }
    let area = centered_rect(messages_area, width, height);
    let bg = Color::Rgb(22, 24, 28);
    f.render_widget(Clear, area);

    let copy = copy_for(app.lang());
    let total_skills = app.skill_registry.len();
    let active_skills = app.active_skills.len();
    let title = format!(
        "{}{}{} · {}{}) ",
        copy.title_prefix, total_skills, copy.title_loaded, active_skills, copy.title_active,
    );

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(clr().accent).bg(bg))
        .title(Span::styled(
            title,
            Style::default()
                .fg(clr().accent)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);

    let inner = block.inner(area);
    f.render_widget(block.style(Style::default().bg(bg)), area);
    if inner.height < 2 || inner.width == 0 {
        return;
    }

    // Reserve the bottom row for a fixed footer so scroll never hides the
    // close hint.
    let body_h = inner.height.saturating_sub(1);
    let body_area = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: body_h,
    };
    let footer_area = Rect {
        x: inner.x,
        y: inner.y + body_h,
        width: inner.width,
        height: 1,
    };

    let lines = build_overlay_body(app, bg, &copy);
    let body = Paragraph::new(lines)
        .style(Style::default().bg(bg))
        .wrap(Wrap { trim: false })
        .scroll((
            clamp_scroll(app, body_area, app.overlays.skills_help_scroll),
            0,
        ));
    f.render_widget(body, body_area);

    let footer = Line::from(Span::styled(
        copy.footer,
        Style::default().fg(Color::Rgb(110, 110, 110)).bg(bg),
    ));
    f.render_widget(
        Paragraph::new(footer).style(Style::default().bg(bg)),
        footer_area,
    );
}

fn build_overlay_body(app: &App, bg: Color, copy: &SkillsCopy) -> Vec<Line<'static>> {
    let dim = Style::default().fg(clr().dim).bg(bg);
    let text = Style::default().fg(clr().text).bg(bg);
    let accent = Style::default()
        .fg(clr().accent)
        .bg(bg)
        .add_modifier(Modifier::BOLD);
    let code_bg = Color::Rgb(40, 40, 40);
    let code = Style::default().fg(Color::Rgb(220, 220, 220)).bg(code_bg);
    let code_border = Style::default().fg(Color::Rgb(160, 160, 160)).bg(code_bg);

    // ── Section 1: Authoring guide ─────────────────────────────────────────
    let mut lines: Vec<Line<'static>> = vec![
        Line::from(Span::styled(copy.section_guide, accent)),
        Line::from(""),
        Line::from(Span::styled(copy.intro, text)),
        Line::from(vec![
            Span::styled(copy.project_label, dim),
            Span::styled(".code-cli/skills/<name>/SKILL.md", text),
        ]),
        Line::from(vec![
            Span::styled(copy.user_label, dim),
            Span::styled("~/.code-cli/skills/<name>/SKILL.md", text),
        ]),
        Line::from(""),
        Line::from(Span::styled(copy.override_note, dim)),
        Line::from(""),
        Line::from(Span::styled(copy.yaml_intro, text)),
        Line::from(""),
    ];

    // Frontmatter sample. Field names and YAML syntax stay verbatim because
    // they are literal source text the user will copy-paste.
    push_code_line(&mut lines, "---", code, code_border);
    push_code_line(&mut lines, "name: my-skill", code, code_border);
    push_code_line(&mut lines, copy.code_desc_value, code, code_border);
    push_code_line(
        &mut lines,
        "triggers: [keyword1, keyword2]",
        code,
        code_border,
    );
    push_code_line(&mut lines, "---", code, code_border);
    push_code_line(&mut lines, "", code, code_border);
    push_code_line(&mut lines, "# My Skill", code, code_border);
    push_code_line(&mut lines, copy.code_body_note, code, code_border);

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(copy.fm_header, text)));
    push_field(
        &mut lines,
        "name",
        copy.fm_required,
        copy.fm_name_desc,
        text,
        dim,
    );
    push_field(
        &mut lines,
        "description",
        copy.fm_optional,
        copy.fm_description_desc,
        text,
        dim,
    );
    push_field(
        &mut lines,
        "triggers",
        copy.fm_optional,
        copy.fm_triggers_desc,
        text,
        dim,
    );
    push_field(
        &mut lines,
        "tools",
        copy.fm_optional,
        copy.fm_tools_desc,
        text,
        dim,
    );
    push_field(
        &mut lines,
        "hooks",
        copy.fm_optional,
        copy.fm_hooks_desc,
        text,
        dim,
    );

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(copy.activation_header, text)));
    push_kv(
        &mut lines,
        "/skill enable <name>",
        copy.activation_manual,
        text,
        dim,
    );
    push_kv(
        &mut lines,
        "/<skill-name>",
        copy.activation_oneshot,
        text,
        dim,
    );
    push_kv(
        &mut lines,
        copy.activation_trigger_key,
        copy.activation_trigger_value,
        text,
        dim,
    );

    lines.push(Line::from(""));
    lines.push(Line::from(""));

    // ── Section 2: Registry ────────────────────────────────────────────────
    lines.push(Line::from(Span::styled(
        format!(
            "{}  ({}{} · {}{})",
            copy.section_registry,
            app.skill_registry.len(),
            copy.title_loaded,
            app.active_skills.len(),
            copy.title_active,
        ),
        accent,
    )));
    lines.push(Line::from(""));

    if app.skill_registry.is_empty() {
        lines.push(Line::from(Span::styled(copy.empty_message, dim)));
    } else {
        let mut entries: Vec<(bool, String, String)> = app
            .skill_registry
            .all()
            .map(|s| {
                (
                    app.active_skills.contains(&s.meta.name),
                    s.meta.name.clone(),
                    if s.meta.description.trim().is_empty() {
                        "—".to_string()
                    } else {
                        s.meta.description.trim().to_string()
                    },
                )
            })
            .collect();
        // Active first, then alphabetical inside each bucket — gives the
        // user a stable, scan-friendly order even after /skill reload.
        entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (active, name, description) in entries {
            let bullet = if active { "●" } else { "○" };
            let bullet_style = if active {
                Style::default().fg(clr().success).bg(bg)
            } else {
                Style::default().fg(clr().dim).bg(bg)
            };
            let name_style = if active {
                Style::default()
                    .fg(clr().text)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(clr().text).bg(bg)
            };
            lines.push(Line::from(vec![
                Span::styled(format!("   {}  ", bullet), bullet_style),
                Span::styled(format!("{:<20}", name), name_style),
                Span::styled("  ", dim),
                Span::styled(description, dim),
            ]));
        }
    }

    lines
}

fn push_code_line(
    lines: &mut Vec<Line<'static>>,
    body: &str,
    body_style: Style,
    border_style: Style,
) {
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("│ ", border_style),
        Span::styled(format!("{:<70}", body), body_style),
    ]));
}

fn push_field(
    lines: &mut Vec<Line<'static>>,
    name: &str,
    requirement: &str,
    detail: &str,
    text: Style,
    dim: Style,
) {
    lines.push(Line::from(vec![
        Span::styled(format!("    {:<12}", name), text),
        Span::styled(format!("{:<10}", requirement), dim),
        Span::styled(detail.to_string(), dim),
    ]));
}

fn push_kv(lines: &mut Vec<Line<'static>>, key: &str, value: &str, text: Style, dim: Style) {
    lines.push(Line::from(vec![
        Span::styled(format!("    {:<24}", key), text),
        Span::styled(value.to_string(), dim),
    ]));
}

fn clamp_scroll(app: &App, body_area: Rect, requested: u16) -> u16 {
    if body_area.height == 0 || body_area.width == 0 {
        return 0;
    }
    let copy = copy_for(app.lang());
    let total = build_overlay_body(app, Color::Rgb(22, 24, 28), &copy).len() as u16;
    let max = total.saturating_sub(body_area.height);
    requested.min(max)
}

/// Cap the stored scroll value to the renderable maximum, so a window
/// resize can't leave the overlay scrolled past its own end.
pub(crate) fn skills_help_max_scroll(app: &App, body_height: u16) -> u16 {
    let copy = copy_for(app.lang());
    let total = build_overlay_body(app, Color::Rgb(22, 24, 28), &copy).len() as u16;
    total.saturating_sub(body_height)
}
