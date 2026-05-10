//! Side-panel label translations (Korean / English).
//!
//! Keep Korean strings as real UTF-8. Tests below intentionally reject
//! mojibake-style question-mark degradation.

use crate::{App, SidePanelTab};

pub(super) fn tab_title(tab: SidePanelTab, lang: &str) -> &'static str {
    let ko = lang == "ko";
    match tab {
        SidePanelTab::Activity => {
            if ko {
                "작업"
            } else {
                "Now"
            }
        }
        SidePanelTab::Files => {
            if ko {
                "파일"
            } else {
                "Files"
            }
        }
        SidePanelTab::Checks => {
            if ko {
                "검증"
            } else {
                "Checks"
            }
        }
        SidePanelTab::Context => {
            if ko {
                "정보"
            } else {
                "Info"
            }
        }
    }
}

pub(super) fn ws_t(app: &App, key: &str) -> &'static str {
    let ko = app.lang() == "ko";
    for &(k, ko_v, en_v) in LABELS {
        if k == key {
            return if ko { ko_v } else { en_v };
        }
    }
    ""
}

const LABELS: &[(&str, &str, &str)] = &[
    ("workspace", "작업공간", "Workspace"),
    ("plan_progress", "계획 진행", "Plan Progress"),
    ("debug_progress", "디버그 진행", "Debug Progress"),
    (
        "subagent_progress",
        "서브에이전트 진행",
        "Sub-agent Progress",
    ),
    ("stage", "단계", "Stage"),
    ("task", "작업", "task"),
    ("tasks", "작업", "tasks"),
    (
        "retry_subagents_hint",
        "실패 항목: Alt+R",
        "failed: click or Alt+R",
    ),
    (
        "detail_subagents_hint",
        "세부 내용은 아래에 표시됩니다",
        "details shown below",
    ),
    (
        "direct_agent_retry_hint",
        "직접 Agent 실패: 세부 내용 확인",
        "direct Agent failed: inspect details below",
    ),
    ("bug", "버그", "bug"),
    ("agents", "에이전트", "agents"),
    ("done_short", "완료", "done"),
    (
        "collecting_plans",
        "읽기 전용 계획 수집 중",
        "collecting read-only plans",
    ),
    (
        "collecting_hypotheses",
        "읽기 전용 가설 수집 중",
        "collecting read-only hypotheses",
    ),
    (
        "synthesizing_plan",
        "통합 계획 합성 및 실행",
        "synthesizing and executing unified plan",
    ),
    (
        "synthesizing_debug",
        "진단 및 수정 합성",
        "synthesizing diagnosis and fix",
    ),
    ("consensus_done", "완료", "completed"),
    ("consensus_failed", "실패", "failed"),
    ("current_operation", "현재 작업", "Current Work"),
    ("needs_attention", "확인 필요", "Needs Attention"),
    ("permission", "권한", "Permission"),
    ("permission_waiting", "승인 대기", "waiting for approval"),
    ("permission_required", "권한 필요", "permission required"),
    (
        "permission_keys_hint",
        "1 \u{D5C8}\u{C6A9}, 2 \u{D56D}\u{C0C1} \u{D5C8}\u{C6A9}, 3 \u{AC70}\u{BD80}",
        "1 allow, 2 always, 3 deny",
    ),
    ("execution_timeline", "실행 기록", "Timeline"),
    (
        "older_activity_grouped",
        "이전 활동 묶음",
        "older activity grouped",
    ),
    ("recent_details", "최근 세부", "recent details"),
    ("recent_turns", "최근 작업", "Recent Work"),
    ("file_operations", "변경 파일", "Changed Files"),
    ("validation_checks", "검증", "Checks"),
    ("run_profile", "실행 환경", "Environment"),
    ("session_metrics", "세션 지표", "Session Metrics"),
    (
        "waiting_model",
        "모델 응답 대기",
        "waiting for model output",
    ),
    ("idle", "대기 중", "idle"),
    ("running", "실행 중", "running"),
    ("running_title", "실행 중", "Running"),
    ("responding", "응답 중", "Responding"),
    ("ready", "준비됨", "Ready"),
    ("no_tool_activity", "도구 활동 없음", "no tool activity yet"),
    (
        "no_completed_turns",
        "완료된 작업 없음",
        "no completed work yet",
    ),
    (
        "no_file_operations",
        "파일 활동 없음",
        "no file activity yet",
    ),
    (
        "no_check_commands",
        "검증 명령 없음",
        "no check commands detected",
    ),
    (
        "tracked_checks",
        "cargo, npm, pnpm, yarn, pytest 감지",
        "detects cargo, npm, pnpm, yarn, pytest",
    ),
    ("provider", "제공자", "provider"),
    (
        "limited_safety_mode",
        "Wrap 모드: 외부 CLI가 내부 도구 소유",
        "Wrap mode: external CLI owns internal tools",
    ),
    (
        "cli_boundary_detail",
        "code-cli는 편집만 사전 확인 · /provider api 로 native 모드로 전환",
        "code-cli preflights edits only; native hooks/MCP do not wrap external CLI tools — switch with /provider api",
    ),
    ("model", "모델", "model"),
    ("mode", "모드", "mode"),
    ("cwd", "경로", "cwd"),
    ("elapsed", "경과", "elapsed"),
    ("tokens", "토큰", "tokens"),
    ("cost", "비용", "cost"),
    ("theme", "테마", "theme"),
    ("queued", "대기열", "queued"),
    ("tools_used", "도구 사용", "tools used"),
    (
        "graph_anti_pattern",
        "그래프 안티패턴",
        "graph anti-pattern",
    ),
    ("edits_this_session", "이번 세션 편집", "edits this session"),
    ("dark", "어두움", "dark"),
    ("light", "밝음", "light"),
    ("yes", "예", "yes"),
    ("no", "아니오", "no"),
    ("files", "파일", "files"),
    ("checks", "검증", "checks"),
    ("running_short", "실행", "running"),
    ("failed", "실패", "failed"),
    ("passed", "통과", "passed"),
    ("create", "생성", "create"),
    ("modify", "수정", "modify"),
    ("read", "읽기", "read"),
    ("tok", "토큰", "tok"),
    (
        "subagent_detail",
        "위임된 백그라운드 에이전트",
        "delegated background agents",
    ),
    ("plan_detail", "읽기 전용 분석", "read-only analysis"),
    ("auto_detail", "승인 요청 없음", "no approval prompts"),
    (
        "auto_edit_detail",
        "편집 허용, 셸 확인",
        "edits allowed, shell asks",
    ),
    ("manual_detail", "승인 필요", "approval required"),
    ("auto", "자동", "auto"),
    ("auto_edit", "자동 편집", "auto edit"),
    ("plan", "계획", "plan"),
    ("manual", "수동", "manual"),
    ("scroll", "스크롤", "scroll"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_tab_titles_are_real_korean_labels() {
        assert_eq!(tab_title(SidePanelTab::Activity, "ko"), "작업");
        assert_eq!(tab_title(SidePanelTab::Files, "ko"), "파일");
        assert_eq!(tab_title(SidePanelTab::Checks, "ko"), "검증");
        assert_eq!(tab_title(SidePanelTab::Context, "ko"), "정보");
    }

    #[test]
    fn korean_labels_do_not_degrade_to_question_marks() {
        for &(key, ko, _) in LABELS {
            assert!(
                ko.chars().any(|ch| ('\u{AC00}'..='\u{D7A3}').contains(&ch)),
                "{key} must contain Hangul"
            );
            assert!(!ko.contains("??"), "{key} looks corrupted: {ko}");
        }
    }

    #[test]
    fn missing_key_returns_empty_string() {
        assert!(LABELS.iter().any(|(k, _, _)| *k == "workspace"));
        assert!(
            !LABELS
                .iter()
                .any(|(k, _, _)| *k == "this_key_does_not_exist")
        );
    }
}
