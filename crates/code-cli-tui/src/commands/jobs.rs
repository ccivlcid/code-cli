//! `/jobs` — snapshot of every background activity currently in flight.
//!
//! Walks the App's runtime indicators (streaming model turn, active tool,
//! background pipeline label, pen-edit prep, swarm, consensus, ralph loop,
//! plan pipeline, pending `/plan --review` synthesis) and prints one line
//! per active item. Read-only — purely a discovery aid so users can answer
//! "what is code-cli doing right now?" without watching the status bar.

use std::time::Duration;

use crate::{ConsensusKind, ConsensusStage, PlanPipelineStage, *};

pub(super) fn cmd_jobs(app: &mut App) {
    let lang = app.lang();
    let lines = collect_job_lines(app);
    if lines.is_empty() {
        app.push_system_msg(i18n::t("msg.jobs.none", lang).to_string());
        return;
    }
    let mut out = vec![i18n::t("msg.jobs.header", lang).to_string()];
    out.extend(lines.into_iter().map(|line| format!("  {line}")));
    app.push_system_msg(out.join("\n"));
}

fn collect_job_lines(app: &App) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if let Some(line) = streaming_line(app) {
        lines.push(line);
    }
    if let Some(line) = background_line(app) {
        lines.push(line);
    }
    if let Some(line) = pen_edit_line(app) {
        lines.push(line);
    }
    if let Some(line) = swarm_line(app) {
        lines.push(line);
    }
    if let Some(line) = consensus_line(app) {
        lines.push(line);
    }
    if let Some(line) = ralph_line(app) {
        lines.push(line);
    }
    if let Some(line) = plan_pipeline_line(app) {
        lines.push(line);
    }
    if let Some(line) = pending_synthesis_line(app) {
        lines.push(line);
    }
    lines
}

fn streaming_line(app: &App) -> Option<String> {
    if !app.is_streaming {
        return None;
    }
    let elapsed = app
        .turn_start
        .map(|started| format_short_duration(started.elapsed()))
        .unwrap_or_else(|| "—".to_string());
    let tool = app
        .active_tool
        .as_deref()
        .map(|name| format!(", tool: {name}"))
        .unwrap_or_default();
    Some(format!("● Model turn ({elapsed}{tool})"))
}

fn background_line(app: &App) -> Option<String> {
    let label = app.bg_tasks.general_label.trim();
    if label.is_empty() {
        return None;
    }
    Some(format!("● Background: {label}"))
}

fn pen_edit_line(app: &App) -> Option<String> {
    if app.bg_tasks.pen_event_rx.is_some() || app.bg_tasks.pen_prep_rx.is_some() {
        Some("● /pen-edit prep in flight".to_string())
    } else {
        None
    }
}

fn swarm_line(app: &App) -> Option<String> {
    let status = app.swarm_status.as_ref()?;
    Some(format!(
        "● Swarm: {}/{} tasks complete, {} failed",
        status.completed_tasks, status.total_tasks, status.failed_tasks
    ))
}

fn consensus_line(app: &App) -> Option<String> {
    let status = app.consensus_status.as_ref()?;
    Some(format!(
        "● Consensus ({}, stage {}): {} of {} done, {} failed",
        consensus_kind_label(status.kind),
        consensus_stage_label(status.stage),
        status.completed_agents,
        status.total_agents,
        status.failed_agents
    ))
}

fn consensus_kind_label(kind: ConsensusKind) -> &'static str {
    match kind {
        ConsensusKind::Plan => "plan",
        ConsensusKind::Debug => "debug",
    }
}

fn consensus_stage_label(stage: ConsensusStage) -> &'static str {
    match stage {
        ConsensusStage::Collecting => "collecting",
        ConsensusStage::Synthesizing => "synthesizing",
        ConsensusStage::Done => "done",
        ConsensusStage::Failed => "failed",
    }
}

fn plan_pipeline_stage_label(stage: PlanPipelineStage) -> &'static str {
    match stage {
        PlanPipelineStage::Designing => "designing",
        PlanPipelineStage::Developing => "developing",
    }
}

fn ralph_line(app: &App) -> Option<String> {
    if app.ralph_loop.is_some() {
        Some("● Ralph loop active (output 'DONE' to stop)".to_string())
    } else {
        None
    }
}

fn plan_pipeline_line(app: &App) -> Option<String> {
    let runtime = app.plan_pipeline.as_ref()?;
    Some(format!(
        "● Plan Pipeline: stage {}",
        plan_pipeline_stage_label(runtime.stage)
    ))
}

fn pending_synthesis_line(app: &App) -> Option<String> {
    if app.pending_consensus_synthesis.is_some() {
        Some(
            "● Pending plan synthesis — /run to execute, /cancel-plan to discard, /replan <feedback> to refine"
                .to_string(),
        )
    } else {
        None
    }
}

fn format_short_duration(d: Duration) -> String {
    let secs = d.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m{}s", secs / 60, secs % 60)
    } else {
        format!("{}h{}m", secs / 3600, (secs % 3600) / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_short_duration_under_a_minute_renders_seconds_only() {
        assert_eq!(format_short_duration(Duration::from_secs(0)), "0s");
        assert_eq!(format_short_duration(Duration::from_secs(45)), "45s");
        assert_eq!(format_short_duration(Duration::from_secs(59)), "59s");
    }

    #[test]
    fn format_short_duration_minutes_to_hours_render_compactly() {
        assert_eq!(format_short_duration(Duration::from_secs(60)), "1m0s");
        assert_eq!(format_short_duration(Duration::from_secs(125)), "2m5s");
        assert_eq!(format_short_duration(Duration::from_secs(3599)), "59m59s");
    }

    #[test]
    fn format_short_duration_hours_drop_seconds_to_avoid_clutter() {
        assert_eq!(format_short_duration(Duration::from_secs(3600)), "1h0m");
        assert_eq!(format_short_duration(Duration::from_secs(7322)), "2h2m");
    }

    #[test]
    fn consensus_kind_label_renders_all_variants_lowercase() {
        assert_eq!(consensus_kind_label(ConsensusKind::Plan), "plan");
        assert_eq!(consensus_kind_label(ConsensusKind::Debug), "debug");
    }

    #[test]
    fn consensus_stage_label_renders_all_variants_lowercase() {
        assert_eq!(
            consensus_stage_label(ConsensusStage::Collecting),
            "collecting"
        );
        assert_eq!(
            consensus_stage_label(ConsensusStage::Synthesizing),
            "synthesizing"
        );
        assert_eq!(consensus_stage_label(ConsensusStage::Done), "done");
        assert_eq!(consensus_stage_label(ConsensusStage::Failed), "failed");
    }

    #[test]
    fn plan_pipeline_stage_label_renders_all_variants_lowercase() {
        assert_eq!(
            plan_pipeline_stage_label(PlanPipelineStage::Designing),
            "designing"
        );
        assert_eq!(
            plan_pipeline_stage_label(PlanPipelineStage::Developing),
            "developing"
        );
    }
}
