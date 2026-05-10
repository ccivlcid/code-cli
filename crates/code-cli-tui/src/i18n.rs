/// Get a localized string for the given key and language code.
/// Falls back to English if the language or key is not found.
pub fn t(key: &str, lang: &str) -> &'static str {
    match key {
        "picker.approve" | "msg.approve.changed" => {
            return if lang == "ko" {
                "승인 정책"
            } else {
                "Approval policy"
            };
        }
        "msg.perm_denied_hint" => {
            return if lang == "ko" {
                "{tool} 승인이 거부되었습니다. Shift+Tab으로 승인 정책을 변경하거나 /approve를 사용하세요."
            } else {
                "Approval denied for {tool}. Press Shift+Tab to change approval policy, or run /approve for options."
            };
        }
        "help.shortcut_perm_mode" => {
            return if lang == "ko" {
                "승인 정책 순환 (기본 확인 -> 파일 편집 허용 -> 읽기 전용 -> 전체 신뢰)"
            } else {
                "Cycle approval policy (ask first -> allow file edits -> read-only -> trust all)"
            };
        }
        "cmd.subagent" => {
            return "Run delegated sub-agents: /subagent [N] <task>";
        }
        "msg.swarm.usage_subagent" => {
            return "Usage: /subagent [N] <task>\nRuns 1-8 delegated sub-agents in the background. Example: /subagent 3 review the parser";
        }
        "msg.swarm.starting_subagent" => {
            return "Starting sub-agent task";
        }
        "msg.swarm.invalid_subagent_count" => {
            return "Sub-agent count must be between 1 and 8.";
        }
        _ => {}
    }
    match lang {
        "ko" => t_ko(key),
        _ => t_en(key),
    }
}

/// Get a localized slash command description by command name (without leading `/`).
pub fn cmd_desc(name: &str, lang: &str) -> &'static str {
    if name == "approve" {
        return if lang == "ko" {
            "승인 정책: bypass/accept-edits/default/plan"
        } else {
            "Approval policy: bypass/accept-edits/default/plan"
        };
    }
    if name == "auto" {
        return if lang == "ko" {
            "자율주행 모드: /auto <작업>"
        } else {
            "Autonomous mode: /auto <task>"
        };
    }
    let key = match name {
        "exit" => "cmd.exit",
        "clear" => "cmd.clear",
        "model" => "cmd.model",
        "provider" => "cmd.provider",
        "help" => "cmd.help",
        "compact" => "cmd.compact",
        "save" => "cmd.save",
        "sessions" => "cmd.sessions",
        "resume" => "cmd.resume",
        "approve" => "cmd.approve",
        "plan" => "cmd.plan",
        "run" => "cmd.run",
        "cancel-plan" => "cmd.cancel_plan",
        "replan" => "cmd.replan",
        "agents" => "cmd.agents",
        "status" => "cmd.status",
        "implement" => "cmd.implement",
        "jobs" => "cmd.jobs",
        "auto" => "cmd.auto",
        "cost" => "cmd.cost",
        "remember" => "cmd.remember",
        "forget" => "cmd.forget",
        "memory" => "cmd.memory",
        "swarm" => "cmd.swarm",
        "swarm-run" => "cmd.swarm_run",
        "subagent" => "cmd.subagent",
        "retry-subagents" => "cmd.retry_subagents",
        "theme" => "cmd.theme",
        "language" => "cmd.language",
        "cron" => "cmd.cron",
        "ralph" => "cmd.ralph",
        "skill" => "cmd.skill",
        "skills" => "cmd.skills",
        "hook" => "cmd.hook",
        "mcp" => "cmd.mcp",
        "init" => "cmd.init",
        "interview" => "cmd.interview",
        "prd" => "cmd.prd",
        "breakdown" => "cmd.breakdown",
        "pen-edit" => "cmd.pen_edit",
        "pen-edit-no-open" => "cmd.pen_edit_no_open",
        "whisper" => "cmd.whisper",
        "talk" => "cmd.talk",
        "paste" => "cmd.paste",
        "reindex" => "cmd.reindex",
        "debug" => "cmd.debug",
        "undo" => "cmd.undo",
        "undo-turn" => "cmd.undo_turn",
        "checkpoints" => "cmd.checkpoints",
        "verify" => "cmd.verify",
        "changes" => "cmd.changes",
        "stats" => "cmd.stats",
        "view" => "cmd.view",
        "pet" => "cmd.pet",
        _ => return t_en(name),
    };
    t(key, lang)
}

fn t_en(key: &str) -> &'static str {
    match key {
        "welcome.title" => "Welcome to code-cli",
        "welcome.type_message" => "Type a message and press Enter.",
        "welcome.type_slash" => {
            "/ commands  @ files  Ctrl+R history  Ctrl+F search  Ctrl+C twice to quit"
        }
        "welcome.provider" => "Provider",
        "welcome.model" => "Model",
        "welcome.directory" => "Directory",

        "cmd.exit" => "Exit code-cli",
        "cmd.clear" => "Clear chat history",
        "cmd.model" => "Show or change model",
        "cmd.provider" => "Show or change provider",
        "cmd.help" => "Show available commands",
        "cmd.compact" => "Summarize conversation (reduce tokens)",
        "cmd.save" => "Save current session to disk",
        "cmd.sessions" => "List saved sessions",
        "cmd.resume" => "Resume a saved session by ID",
        "cmd.approve" => "Approval policy: bypass/accept-edits/default/plan",
        "cmd.plan" => "Plan & execute a task with 3-agent consensus: /plan <task>",
        "cmd.run" => "Execute a synthesis queued by /plan --review",
        "cmd.cancel_plan" => "Discard a synthesis queued by /plan --review",
        "cmd.replan" => {
            "Discard the queued synthesis and re-plan with feedback: /replan <feedback>"
        }
        "msg.plan.usage" => {
            "Usage: /plan [--review] <task>\nSpawns 3 sub-agents that each draft a plan, then synthesizes and executes the unified plan. With --review, the synthesis is paused for /run, /cancel-plan, or /replan <feedback>."
        }
        "msg.replan.usage" => {
            "Usage: /replan <feedback>\nDiscards the queued synthesis and re-runs /plan --review with the original task plus your feedback."
        }
        "msg.replan.no_pending" => "No queued plan to replan. Run /plan --review <task> first.",
        "msg.replan.restarting" => {
            "Discarding queued synthesis and re-planning with feedback: {feedback}"
        }
        "cmd.agents" => "List the seed sub-agent roles available to the Agent tool",
        "cmd.status" => "Show task breakdown progress for one or all PRDs: /status [slug]",
        "cmd.implement" => "Implement a task from a /breakdown plan: /implement <slug> [task_id]",
        "msg.implement.usage" => {
            "Usage: /implement <slug> [task_id]\nReads .code-cli/plans/<slug>-tasks.md and queues an implementation turn for the chosen task. Omit <task_id> to pick the first task."
        }
        "msg.implement.starting" => "/implement: queueing turn for {task_id} from {plan}",
        "cmd.jobs" => "Show every background activity currently in flight",
        "msg.jobs.header" => "Active jobs:",
        "msg.jobs.none" => "No background activity in flight.",
        "msg.agents.header" => "Sub-agent roles (pass `role` to the Agent tool):",
        "msg.agents.footer" => {
            "Example: Agent({ prompt: \"...\", role: \"planner\" }). Omit `role` for a generic sub-agent."
        }
        "cmd.auto" => "Autonomous mode: /auto <task>",
        "cmd.cost" => "Show token usage for this session",
        "cmd.remember" => "Store a memory: /remember <key> <value>",
        "cmd.forget" => "Remove a memory: /forget <key>",
        "cmd.memory" => "List/manage project memories: /memory [set|forget|list]",
        "cmd.swarm" => "Preview swarm tasks before running",
        "cmd.swarm_run" => "Run reviewed swarm tasks",
        "cmd.subagent" => "Run delegated sub-agents: /subagent [N] <task>",
        "cmd.retry_subagents" => "Retry failed sub-agent tasks",
        "cmd.theme" => "Toggle dark/light theme",
        "cmd.language" => "Change response language",
        "cmd.cron" => "Manage scheduled tasks",
        "cmd.ralph" => "Autonomous loop until DONE: /ralph [--max N] <task>",
        "msg.ralph.usage" => {
            "Usage: /ralph [--max N] <task>\n       /ralph status\n       /ralph stop\nRalph keeps working across turns until the assistant outputs DONE on its own line."
        }
        "msg.ralph.continue" => {
            "[Ralph #{n}] Continue. Output 'DONE' when the task is fully complete."
        }
        "msg.ralph.done" => "\u{2713} Ralph loop finished after {n} iteration(s).",
        "msg.ralph.stopped" => "Ralph loop stopped.",
        "msg.ralph.max_reached" => {
            "Ralph stopped after reaching the safety cap ({n} turns). Review progress, then run /ralph again if more work remains."
        }
        "cmd.skill" => "Skills: /skill [list|enable <name>|disable <name>|reload]",
        "cmd.skills" => "Open the skill guide & registry overlay",
        "cmd.hook" => "Lifecycle hooks: /hook [list|reload|events]",
        "cmd.mcp" => "Open MCP server manager",
        "cmd.init" => "Analyze repo and write AGENTS.md",
        "cmd.interview" => "Socratic deep interview to crystallize a vague idea: /interview <idea>",
        "cmd.prd" => "Lean PRD writer with interactive Q&A and Graph context: /prd <idea>",
        "cmd.breakdown" => "Turn a PRD into a task list: /breakdown [slug | path]",
        "cmd.pen_edit" => {
            "Open pen-pwa dashboard and design a screen (smart auto-open): /pen-edit <description>"
        }
        "cmd.pen_edit_no_open" => {
            "Design a pen-pwa screen without auto-launching the Tauri dashboard: /pen-edit-no-open <description>"
        }
        "cmd.reindex" => "Force rebuild of code symbol index",
        "cmd.debug" => "Debug & fix a bug with 3-agent consensus: /debug <bug description>",
        "cmd.undo" => "Revert the most recent file Write/Edit",
        "cmd.undo_turn" => "Revert every edit from the most recent user turn",
        "cmd.checkpoints" => "List edits grouped by user turn",
        "cmd.verify" => "Run [verify].command from .code-cli/project.toml",
        "cmd.changes" => "View file changes with diffs",
        "cmd.stats" => "Show tool usage and graph efficiency for this session",
        "cmd.view" => "Open a file in a read-only overlay",
        "cmd.pet" => "Choose prompt mascot: cute, cool, hyper",
        "msg.debug.usage" => {
            "Usage: /debug <bug description>\nSpawns 3 sub-agents that each propose a hypothesis (cause + repro + fix), then verifies and applies the unified fix."
        }
        "msg.interview.usage" => {
            "Usage: /interview <vague idea>\nConducts a Socratic deep interview, scoring ambiguity each round, until a spec can be written to .code-cli/specs/deep-interview-{slug}.md."
        }
        "cmd.whisper" => "Queue a message for after the current response: /whisper <text>",
        "cmd.talk" => "Interrupt the current response and start a new turn: /talk <text>",
        "msg.whisper.usage" => {
            "Usage: /whisper <text>\nQueues <text> as the next user message. The current response keeps running and the whisper joins right after."
        }
        "msg.whisper.queued" => "Whisper queued",
        "msg.whisper.replaced" => "Whisper replaced previously queued message",
        "msg.whisper.scheduled" => "Whisper scheduled for the next idle turn",
        "msg.whisper.no_slash" => {
            "Whisper text cannot start with a slash. Run the slash command directly instead."
        }
        "msg.talk.usage" => {
            "Usage: /talk <text>\nInterrupts the running response and starts a new turn with <text>. Use /whisper to wait for the current response to finish."
        }
        "msg.talk.interrupted" => "Interrupted to handle /talk",
        "msg.talk.scheduled" => "Talk scheduled for the next idle turn",
        "msg.talk.no_slash" => {
            "Talk text cannot start with a slash. Run the slash command directly instead."
        }
        "cmd.paste" => {
            "Capture clipboard image and attach as @mention (Ctrl+V also works for image-only clipboards): /paste"
        }
        "msg.paste.captured" => "Clipboard image captured: {path}",
        "msg.paste.empty" => {
            "Clipboard does not contain an image (text paste already works via Ctrl+V)."
        }
        "msg.paste.failed" => "Clipboard capture failed",
        "msg.paste.no_args" => {
            "/paste does not take arguments. Run it on its own to capture the current clipboard image."
        }
        "msg.undo.first_hint" => {
            "Tip: this edit can be reverted with /undo (or /undo-turn for the whole turn)."
        }
        "msg.plan.awaiting_run" => {
            "Plan ready. Type /run to execute the synthesized plan, or /cancel-plan to discard."
        }
        "msg.run.no_pending" => "No plan synthesis is waiting. Run /plan --review <task> first.",
        "msg.run.executing" => "Executing the queued plan synthesis.",
        "msg.cancel_plan.no_pending" => "No queued plan to cancel.",
        "msg.cancel_plan.discarded" => {
            "Queued plan synthesis discarded. Run /plan again to re-plan."
        }

        "msg.chat_cleared" => "Chat and context cleared.",
        "msg.session_saved" => "Session saved.",
        "msg.session_save_failed" => "Failed to save session",
        "msg.session_resumed" => "Resumed session",
        "msg.messages_loaded" => "messages loaded",
        "msg.session_load_failed" => "Failed to load session",
        "msg.no_saved_sessions" => "No saved sessions found.",
        "msg.saved_sessions" => "Saved sessions",
        "msg.messages_short" => "msgs",
        "msg.use_resume_to_restore" => "Use /resume <id> to restore.",
        "msg.session_list_failed" => "Failed to list sessions",
        "msg.compacting" => "Compacting conversation...",
        "msg.compact_done" => "Conversation compacted.",
        "msg.tokens_saved" => "tokens saved",
        "msg.compact_failed" => "Compaction failed",
        "msg.compaction_skipped_changed" => {
            "Compaction skipped because the conversation changed while compacting."
        }
        "msg.response_in_progress" => {
            "A response is already in progress. Wait for it to finish or press Esc to stop it."
        }
        "msg.model_changed" => "Model changed to",
        "msg.provider_changed" => "Provider changed to",
        "msg.language_changed" => "Language changed to",
        "msg.approve_on" => "Tool auto-approve enabled.",
        "msg.approve_off" => "Tool auto-approve disabled.",
        "msg.approve_bypass" => "Bypass: all tools allowed without prompting.",
        "msg.approve_accept_edits" => "Accept Edits: file edits allowed, Bash requires approval.",
        "msg.approve_default" => "Default: all write tools require approval.",
        "msg.approve_plan" => "Plan: read-only tools only.",
        "msg.remembered" => "Remembered",
        "msg.forgot" => "Forgot",
        "msg.no_memory" => "No memory found for key",
        "msg.no_memories" => "No memories stored for this project.",
        "msg.unknown_cmd" => "Unknown command. Type /help for a list.",
        "msg.ctrl_c_hint" => {
            "Press Ctrl+C again to exit. (Ctrl+C cancels streaming/background work)"
        }
        "msg.swarm_complete" => "Swarm complete.",
        "msg.swarm_failed" => "Swarm failed",
        "msg.swarm_running" => "Swarm running...",
        "msg.background_busy" => "A background task is already running.",
        "msg.background_cancelled" => "Stopping background task...",
        "msg.background_stopped" => "Background task stopped unexpectedly.",
        "msg.progress" => "Progress",
        "msg.results" => "Results",
        "msg.scheduled" => "Scheduled",
        "msg.every" => "every",
        "msg.expires_in_7d" => "expires in 7d",
        "msg.no_scheduled_tasks" => "No scheduled tasks.",
        "msg.scheduled_tasks" => "Scheduled tasks",
        "msg.once" => "once",
        "msg.active" => "active",
        "msg.done" => "done",
        "msg.runs" => "runs",
        "msg.no_scheduler_active" => "No scheduler active.",
        "msg.removed_task" => "Removed task",
        "msg.task_not_found" => "Task not found",
        "msg.reindex_failed" => "Reindex failed",
        "msg.reindex_done" => "Reindex complete: {count} symbols indexed in {ms}ms.",
        "msg.cron" => "Cron",
        "msg.type_arg" => "Type argument and press Enter.",
        "msg.token_usage" => "Token usage this session",
        "msg.input" => "Input",
        "msg.output" => "Output",
        "msg.total" => "Total",
        "msg.tokens" => "Tokens",
        "msg.cost" => "Cost",

        "plan_pipeline.plan_provider" => "Plan provider",
        "plan_pipeline.plan_model" => "Plan model",
        "plan_pipeline.dev_provider" => "Development provider",
        "plan_pipeline.dev_model" => "Development model",
        "plan_pipeline.enable" => "Enable Plan Pipeline",
        "plan_pipeline.disable" => "Disable Plan Pipeline",
        "plan_pipeline.enabled" => "currently enabled",
        "plan_pipeline.disabled" => "currently disabled",
        "plan_pipeline.title_plan_provider" => "Plan Pipeline: Plan Provider",
        "plan_pipeline.title_plan_model" => "Plan Pipeline: Plan Model",
        "plan_pipeline.title_dev_provider" => "Plan Pipeline: Development Provider",
        "plan_pipeline.title_dev_model" => "Plan Pipeline: Development Model",

        "picker.model" => "Select Model",
        "picker.provider" => "Select Provider",
        "picker.language" => "Select Language",
        "picker.approve" => "Permission Mode",
        "picker.resume_session" => "Resume Session",
        "picker.command_palette" => "Command Palette",
        "picker.approve.bypass" => "Bypass \u{2014} trust all tools",
        "picker.approve.accept_edits" => "Accept Edits \u{2014} allow edits, ask for Bash",
        "picker.approve.default" => "Default \u{2014} ask for all write tools",
        "picker.approve.plan" => "Plan \u{2014} read-only tools only",

        "msg.settings_saved" => "settings saved",
        "msg.settings_save_failed" => "Failed to save settings",

        "msg.skill.no_skills" => {
            "No skills registered. Drop SKILL.md files under .code-cli/skills/ or ~/.code-cli/skills/."
        }
        "msg.skill.usage" => "Usage: /skill [list|enable <name>|disable <name>|reload]",
        "msg.skill.usage_enable" => "Usage: /skill enable <name>",
        "msg.skill.usage_disable" => "Usage: /skill disable <name>",
        "msg.skill.unknown" => "Unknown skill",
        "msg.skill.already_active" => "Skill already active",
        "msg.skill.enabled" => "Skill enabled",
        "msg.skill.disabled" => "Skill disabled",
        "msg.skill.not_active" => "Skill not active",
        "msg.skill.list_header" => "Skills",
        "msg.skill.loaded" => "loaded",
        "msg.skill.reloaded" => "Reloaded",
        "msg.skill.hooks" => "hooks",

        "msg.hook.usage" => "Usage: /hook [list|reload|events]",
        "msg.hook.no_hooks" => {
            "No hooks registered.\nConfigure via .code-cli/settings.json, .code-cli/hooks.toml,\nor a skill frontmatter `hooks:` block. See docs/HOOKS.md."
        }
        "msg.hook.list_header" => "Hooks",
        "msg.hook.registered" => "registered",
        "msg.hook.reloaded_none" => {
            "\u{2713} Hooks reloaded \u{2014} no registrations active.\nAdd hooks under .code-cli/settings.json or a skill frontmatter."
        }
        "msg.hook.reloaded" => "\u{2713} Hooks reloaded",
        "msg.hook.active" => "active",
        "msg.hook.events_header" => "Lifecycle events",
        "msg.hook.supported" => "supported",
        "msg.hook.registered_mark" => "\u{25CF} = registered",

        "msg.provider.unknown" => "Unknown provider",
        "msg.provider.available" => {
            "Available: claude/anthropic, chatgpt/openai, google/gemini, cursor, custom/glm"
        }
        "msg.provider.change_failed" => "Failed to change provider to",
        "msg.provider.list_header" => "Available provider",

        "msg.model.no_list" => "No model list for this provider. Use: /model <name>",

        "msg.memory.usage_remember" => "Usage: /remember <key> <value>",
        "msg.memory.usage_forget" => "Usage: /forget <key>",
        "msg.memory.save_failed" => "Failed to save memory",
        "msg.memory.invalid_key" => "Invalid memory key",
        "msg.memory.invalid_key_hint" => "Use 1-64 ASCII letters, numbers, '.', '_', or '-'.",
        "msg.memory.list_header" => "Project memories",

        "msg.locale.unknown_lang" => "Unknown language",
        "msg.locale.lang_available" => "Available",
        "msg.locale.theme_changed" => "Theme",

        "msg.cron.usage" => {
            "Usage:\n  /cron list \u{2014} show scheduled tasks\n  /cron remove <id> \u{2014} cancel a task"
        }
        "msg.cron.invalid_interval" => "Invalid interval. Use: 10s, 5m, 1h, 1d",
        "msg.cron.interval_too_short" => "Loop interval must be at least 10s.",
        "msg.cron.interval_too_long" => "Loop interval must be no more than 7d.",
        "msg.cron.lock_error" => "Could not read tool context for cron (lock contention).",

        "msg.swarm.usage" => {
            "Usage: /swarm task1; task2; task3\nSpawns up to 3 concurrent sub-agents, one task each."
        }
        "msg.swarm.no_tasks" => "No tasks found. Separate tasks with semicolons.",
        "msg.swarm.preview_header" => "Swarm task preview",
        "msg.swarm.preview_hint" => "Edit the command in the input box, then press Enter to run.",
        "msg.swarm.starting" => "Starting swarm",
        "msg.swarm.starting_note" => "this may take a while",
        "msg.swarm.usage_subagent" => {
            "Usage: /subagent [N] <task>\nRuns 1-8 delegated sub-agents in the background. Example: /subagent 3 review the parser"
        }
        "msg.swarm.starting_subagent" => "Starting sub-agent task",
        "msg.swarm.invalid_subagent_count" => "Sub-agent count must be between 1 and 8.",
        "msg.swarm.no_failed_retry" => "No failed sub-agent tasks to retry.",
        "msg.swarm.retrying_failed" => "Retrying failed sub-agent",

        "msg.perm_denied_hint" => {
            "Approval denied for {tool}. Press Shift+Tab to change approval policy, or run /approve for options."
        }
        "msg.perm_continued_readonly" => "Continuing read-only for {tool}.",
        "help.commands_header" => "Commands:",
        "help.shortcuts_header" => "Shortcuts:",
        "help.shortcut_palette" => "Open command palette",
        "help.shortcut_workspace" => "Toggle workspace panel",
        "help.shortcut_tool_output" => "Open latest tool output",
        "help.shortcut_history" => "Reverse-search input history",
        "help.shortcut_search" => "Search current conversation",
        "help.shortcut_export" => "Export tool output to file (in tool viewer)",
        "help.shortcut_clipboard" => "Copy tool output to clipboard (in tool viewer)",
        "help.shortcut_input_history" => "Previous/next input",
        "help.shortcut_workspace_tabs" => "Activity, Files, Checks, Context",
        "help.shortcut_workspace_cycle" => "Previous/next workspace tab",
        "help.shortcut_tool_collapse" => "Toggle tool details",
        "help.shortcut_perm_mode" => "Cycle permission mode (default → auto-edit → plan → bypass)",
        "help.shortcut_help" => "Open this help overlay",
        "help.mouse_header" => "Mouse:",
        "help.mouse_wheel" => "Scroll messages (and the workspace pane when hovered)",
        "help.mouse_drag" => "Left-drag: select text (auto-copies to clipboard on release)",
        "help.mouse_pill" => "Click the bottom pill to jump back to the latest message",

        "msg.mcp.error_prefix" => "MCP",

        "status.thinking" => "Thinking...",
        "status.message" => "Message",
        "status.command" => "Command",
        "status.normal" => "NORMAL",
        "status.insert" => "INSERT",

        _ => "",
    }
}

fn t_ko(key: &str) -> &'static str {
    match key {
        "welcome.title" => "code-cli에 오신 것을 환영합니다",
        "welcome.type_message" => "메시지를 입력하고 Enter를 누르세요.",
        "welcome.type_slash" => {
            "/ 명령  @ 파일  Ctrl+R 입력기록  Ctrl+F 대화검색  Ctrl+C 두 번 종료"
        }
        "welcome.provider" => "Provider",
        "welcome.model" => "Model",
        "welcome.directory" => "Directory",

        "cmd.exit" => "code-cli 종료",
        "cmd.clear" => "대화 기록 삭제",
        "cmd.model" => "모델 보기 또는 변경",
        "cmd.provider" => "Provider 보기 또는 변경",
        "cmd.help" => "명령 목록 표시",
        "cmd.compact" => "대화 요약 및 토큰 절약",
        "cmd.save" => "현재 세션 저장",
        "cmd.sessions" => "저장된 세션 목록",
        "cmd.resume" => "ID로 저장된 세션 재개",
        "cmd.approve" => "권한 모드: bypass/accept-edits/default/plan",
        "cmd.plan" => "3 에이전트 합의 계획·실행: /plan <task>",
        "cmd.run" => "/plan --review 로 대기 중인 합의 계획 실행",
        "cmd.cancel_plan" => "/plan --review 로 대기 중인 합의 계획 폐기",
        "cmd.replan" => "대기 중인 합의 계획을 폐기하고 피드백으로 재계획: /replan <피드백>",
        "msg.plan.usage" => {
            "사용법: /plan [--review] <task>\n3개 sub-agent가 각자 plan을 작성한 뒤 합의된 단일 plan을 실행합니다. --review 가 있으면 합의 후 자동 실행 없이 /run, /cancel-plan, 또는 /replan <피드백> 을 기다립니다."
        }
        "msg.replan.usage" => {
            "사용법: /replan <피드백>\n대기 중인 합의 계획을 폐기하고, 원래 task에 피드백을 더해 /plan --review 를 다시 실행합니다."
        }
        "msg.replan.no_pending" => {
            "재계획할 대기 중인 계획이 없습니다. 먼저 /plan --review <작업> 으로 계획을 만들어주세요."
        }
        "msg.replan.restarting" => {
            "대기 중이던 합의를 폐기하고 피드백으로 재계획합니다: {feedback}"
        }
        "cmd.agents" => "Agent 도구에서 사용 가능한 시드 sub-agent 역할 목록 보기",
        "cmd.status" => "PRD별 작업 분해 진행 상황 보기: /status [slug]",
        "cmd.implement" => {
            "/breakdown 산출물에서 task 하나 구현 트리거: /implement <slug> [task_id]"
        }
        "msg.implement.usage" => {
            "사용법: /implement <slug> [task_id]\n.code-cli/plans/<slug>-tasks.md 를 읽고 선택한 task에 대한 구현 턴을 큐에 등록합니다. <task_id> 생략 시 첫 번째 task를 선택합니다."
        }
        "msg.implement.starting" => "/implement: {plan} 의 {task_id} 구현 턴을 큐에 등록합니다",
        "cmd.jobs" => "현재 진행 중인 모든 백그라운드 작업 보기",
        "msg.jobs.header" => "진행 중인 작업:",
        "msg.jobs.none" => "진행 중인 백그라운드 작업이 없습니다.",
        "msg.agents.header" => "Sub-agent 역할 (Agent 도구의 `role` 파라미터로 전달):",
        "msg.agents.footer" => {
            "예: Agent({ prompt: \"...\", role: \"planner\" }). `role` 생략 시 일반 sub-agent 로 동작합니다."
        }
        "cmd.auto" => "Auto 모드: 확인 없이 도구 실행",
        "cmd.cost" => "이번 세션 토큰 사용량 표시",
        "cmd.remember" => "메모리 저장: /remember <key> <value>",
        "cmd.forget" => "메모리 삭제: /forget <key>",
        "cmd.memory" => "프로젝트 메모리 목록/관리: /memory [set|forget|list]",
        "cmd.swarm" => "Swarm 작업 미리보기",
        "cmd.swarm_run" => "검토한 Swarm 작업 실행",
        "cmd.subagent" => "위임 sub-agent 작업 실행",
        "cmd.retry_subagents" => "실패한 sub-agent 작업 재시도",
        "cmd.theme" => "dark/light 테마 전환",
        "cmd.language" => "응답 언어 변경",
        "cmd.cron" => "예약 작업 관리",
        "cmd.ralph" => "DONE까지 자율 반복: /ralph [--max N] <task>",
        "msg.ralph.usage" => {
            "사용법: /ralph [--max N] <task>\n       /ralph status\n       /ralph stop\nRalph는 assistant가 DONE을 단독 줄로 출력할 때까지 여러 턴에 걸쳐 계속 작업합니다."
        }
        "msg.ralph.continue" => "[Ralph #{n}] Continue. 작업이 완전히 끝나면 'DONE'을 출력하세요.",
        "msg.ralph.done" => "\u{2713} Ralph 루프 완료 ({n} 회)",
        "msg.ralph.stopped" => "Ralph 루프 중지됨.",
        "msg.ralph.max_reached" => {
            "Ralph가 안전 한도({n}턴)에 도달해 중지되었습니다. 진행 상황을 확인한 뒤 필요하면 /ralph를 다시 실행하세요."
        }
        "cmd.skill" => "Skills: /skill [list|enable <name>|disable <name>|reload]",
        "cmd.skills" => "스킬 가이드와 등록 목록 팝업 열기",
        "cmd.hook" => "라이프사이클 훅: /hook [list|reload|events]",
        "cmd.mcp" => "MCP 서버 관리자 열기",
        "cmd.init" => "저장소 분석 후 AGENTS.md 작성",
        "cmd.interview" => {
            "모호한 아이디어를 명세로 정제하는 소크라테스식 딥 인터뷰: /interview <아이디어>"
        }
        "cmd.prd" => "Lean PRD를 인터랙티브 Q&A + 그래프 컨텍스트로 작성: /prd <아이디어>",
        "cmd.breakdown" => "PRD를 작업 리스트로 분해: /breakdown [slug | 경로]",
        "cmd.pen_edit" => {
            "pen-pwa 대시보드를 열어 화면을 디자인 (스마트 자동 오픈): /pen-edit <설명>"
        }
        "cmd.pen_edit_no_open" => {
            "Tauri 대시보드 자동 실행 없이 pen-pwa 화면 디자인 (URL만 표시): /pen-edit-no-open <설명>"
        }
        "cmd.whisper" => "현재 응답이 끝난 뒤 합류할 메시지를 큐에 넣기: /whisper <메시지>",
        "cmd.talk" => "진행 중 응답을 중단하고 새 턴을 즉시 시작: /talk <메시지>",
        "msg.whisper.usage" => {
            "사용법: /whisper <메시지>\n<메시지>를 다음 사용자 입력으로 큐에 넣습니다. 현재 응답은 그대로 진행되며, 끝난 직후 큐된 메시지가 자동으로 이어집니다."
        }
        "msg.whisper.queued" => "Whisper가 큐에 들어갔습니다",
        "msg.whisper.replaced" => "이전 큐 메시지를 Whisper가 덮어썼습니다",
        "msg.whisper.scheduled" => "다음 유휴 턴에 Whisper가 자동 제출됩니다",
        "msg.whisper.no_slash" => {
            "Whisper 본문은 슬래시로 시작할 수 없습니다. 해당 슬래시 커맨드를 직접 실행하세요."
        }
        "msg.talk.usage" => {
            "사용법: /talk <메시지>\n진행 중 응답을 중단하고 <메시지>로 새 턴을 시작합니다. 응답이 끝나길 기다리려면 /whisper를 사용하세요."
        }
        "msg.talk.interrupted" => "/talk 처리를 위해 현재 응답을 중단했습니다",
        "msg.talk.scheduled" => "다음 유휴 턴에 Talk가 자동 제출됩니다",
        "msg.talk.no_slash" => {
            "Talk 본문은 슬래시로 시작할 수 없습니다. 해당 슬래시 커맨드를 직접 실행하세요."
        }
        "cmd.paste" => {
            "클립보드 이미지를 캡처해 @멘션으로 첨부 (이미지만 있는 클립보드는 Ctrl+V 로도 동일 동작): /paste"
        }
        "msg.paste.captured" => "클립보드 이미지를 캡처했습니다: {path}",
        "msg.paste.empty" => "클립보드에 이미지가 없습니다 (텍스트는 Ctrl+V로 이미 동작합니다).",
        "msg.paste.failed" => "클립보드 캡처 실패",
        "msg.paste.no_args" => {
            "/paste는 인자를 받지 않습니다. 인자 없이 실행해서 현재 클립보드 이미지를 캡처하세요."
        }
        "msg.undo.first_hint" => {
            "팁: 이 편집은 /undo 로 되돌릴 수 있습니다 (한 턴 전체는 /undo-turn)."
        }
        "msg.plan.awaiting_run" => {
            "계획 준비 완료. /run 을 입력하면 통합된 계획을 실행하고, /cancel-plan 으로 폐기할 수 있습니다."
        }
        "msg.run.no_pending" => {
            "대기 중인 계획 합의가 없습니다. 먼저 /plan --review <작업> 으로 계획을 만들어주세요."
        }
        "msg.run.executing" => "대기 중이던 계획 합의를 실행합니다.",
        "msg.cancel_plan.no_pending" => "취소할 대기 중인 계획이 없습니다.",
        "msg.cancel_plan.discarded" => {
            "대기 중이던 계획 합의를 폐기했습니다. 다시 계획하려면 /plan 을 실행하세요."
        }
        "cmd.reindex" => "코드 심볼 인덱스 강제 재구성",
        "cmd.debug" => "3 에이전트 합의 디버깅·수정: /debug <버그 설명>",
        "cmd.undo" => "최근 파일 Write/Edit 되돌리기",
        "cmd.undo_turn" => "최근 한 턴의 모든 편집 한꺼번에 되돌리기",
        "cmd.checkpoints" => "사용자 턴별로 묶인 편집 목록 보기",
        "cmd.verify" => ".code-cli/project.toml의 [verify].command 실행",
        "cmd.changes" => "AI 파일 수정 내역 보기 (diff)",
        "cmd.stats" => "이번 세션 도구 사용량과 그래프 효율 보기",
        "cmd.view" => "파일을 읽기 전용 오버레이로 열기",
        "cmd.pet" => "프롬프트 마스코트 선택: cute, cool, hyper",
        "msg.debug.usage" => {
            "사용법: /debug <버그 설명>\n3개 sub-agent가 각자 가설(원인 + 재현 + 픽스)을 제안한 뒤 검증하고 통합된 수정 사항을 적용합니다."
        }
        "msg.interview.usage" => {
            "사용법: /interview <모호한 아이디어>\n매 라운드 모호도를 점수화하는 소크라테스식 딥 인터뷰를 진행하며, 명세가 .code-cli/specs/deep-interview-{slug}.md에 작성될 수 있을 때까지 반복합니다."
        }

        "msg.chat_cleared" => "대화와 컨텍스트가 초기화되었습니다.",
        "msg.session_saved" => "세션이 저장되었습니다.",
        "msg.session_save_failed" => "세션 저장 실패",
        "msg.session_resumed" => "세션 재개",
        "msg.messages_loaded" => "메시지 로드됨",
        "msg.session_load_failed" => "세션 로드 실패",
        "msg.no_saved_sessions" => "저장된 세션이 없습니다.",
        "msg.saved_sessions" => "저장된 세션",
        "msg.messages_short" => "메시지",
        "msg.use_resume_to_restore" => "/resume <id>로 복원하세요.",
        "msg.session_list_failed" => "세션 목록 조회 실패",
        "msg.compacting" => "대화 정리 중...",
        "msg.compact_done" => "대화가 정리되었습니다.",
        "msg.tokens_saved" => "토큰 절약",
        "msg.compact_failed" => "정리 실패",
        "msg.compaction_skipped_changed" => "정리 중 대화가 변경되어 compact를 건너뛰었습니다.",
        "msg.response_in_progress" => "응답이 진행 중입니다. 완료를 기다리거나 Esc로 중지하세요.",
        "msg.model_changed" => "모델 변경됨:",
        "msg.provider_changed" => "Provider 변경됨:",
        "msg.language_changed" => "언어 변경됨:",
        "msg.approve_on" => "도구 자동 승인이 활성화되었습니다.",
        "msg.approve_off" => "도구 자동 승인이 비활성화되었습니다.",
        "msg.approve_bypass" => "Bypass: 모든 도구를 확인 없이 허용합니다.",
        "msg.approve_accept_edits" => "Accept Edits: 파일 편집 허용, Bash는 승인 필요.",
        "msg.approve_default" => "Default: 모든 쓰기 도구에 승인이 필요합니다.",
        "msg.approve_plan" => "Plan: 읽기 전용 도구만 허용합니다.",
        "msg.remembered" => "기억함",
        "msg.forgot" => "삭제함",
        "msg.no_memory" => "해당 키의 메모리가 없습니다",
        "msg.no_memories" => "이 프로젝트에 저장된 메모리가 없습니다.",
        "msg.unknown_cmd" => "알 수 없는 명령입니다. /help로 목록을 확인하세요.",
        "msg.ctrl_c_hint" => {
            "Ctrl+C를 한 번 더 누르면 종료합니다. 스트리밍/백그라운드 작업 중에는 취소합니다."
        }
        "msg.swarm_complete" => "Swarm 완료.",
        "msg.swarm_failed" => "Swarm 실패",
        "msg.swarm_running" => "Swarm 실행 중...",
        "msg.background_busy" => "백그라운드 작업이 이미 실행 중입니다.",
        "msg.background_cancelled" => "백그라운드 작업을 중지하는 중...",
        "msg.background_stopped" => "백그라운드 작업이 예기치 않게 중지되었습니다.",
        "msg.progress" => "진행",
        "msg.results" => "결과",
        "msg.scheduled" => "예약됨",
        "msg.every" => "매",
        "msg.expires_in_7d" => "7일 후 만료",
        "msg.no_scheduled_tasks" => "예약된 작업이 없습니다.",
        "msg.scheduled_tasks" => "예약된 작업",
        "msg.once" => "1회",
        "msg.active" => "활성",
        "msg.done" => "완료",
        "msg.runs" => "실행",
        "msg.no_scheduler_active" => "활성 스케줄러가 없습니다.",
        "msg.removed_task" => "작업 삭제됨",
        "msg.task_not_found" => "작업을 찾을 수 없습니다",
        "msg.cron" => "Cron",
        "msg.type_arg" => "인수를 입력하고 Enter를 누르세요.",
        "msg.token_usage" => "이번 세션 토큰 사용량",
        "msg.input" => "입력",
        "msg.output" => "출력",
        "msg.total" => "합계",
        "msg.tokens" => "토큰",
        "msg.cost" => "비용",
        "msg.reindex_failed" => "인덱스 재구성 실패",
        "msg.reindex_done" => "인덱스 재구성 완료: 심볼 {count}개, {ms}ms",
        "msg.settings_saved" => "설정이 저장되었습니다",
        "msg.settings_save_failed" => "설정 저장 실패",
        "msg.mcp.error_prefix" => "MCP",

        "msg.skill.no_skills" => {
            "등록된 스킬이 없습니다. .code-cli/skills/ 또는 ~/.code-cli/skills/ 아래에 SKILL.md를 추가하세요."
        }
        "msg.skill.usage" => "사용법: /skill [list|enable <name>|disable <name>|reload]",
        "msg.skill.usage_enable" => "사용법: /skill enable <name>",
        "msg.skill.usage_disable" => "사용법: /skill disable <name>",
        "msg.skill.unknown" => "알 수 없는 스킬",
        "msg.skill.already_active" => "스킬이 이미 활성 상태입니다",
        "msg.skill.enabled" => "스킬 활성화됨",
        "msg.skill.disabled" => "스킬 비활성화됨",
        "msg.skill.not_active" => "스킬이 활성 상태가 아닙니다",
        "msg.skill.list_header" => "스킬",
        "msg.skill.loaded" => "로드됨",
        "msg.skill.reloaded" => "다시 로드됨",
        "msg.skill.hooks" => "훅",

        "msg.hook.usage" => "사용법: /hook [list|reload|events]",
        "msg.hook.no_hooks" => {
            "등록된 훅이 없습니다.\n.code-cli/settings.json, .code-cli/hooks.toml 또는\n스킬 frontmatter `hooks:` 블록으로 설정하세요. docs/HOOKS.md 참고."
        }
        "msg.hook.list_header" => "훅",
        "msg.hook.registered" => "등록됨",
        "msg.hook.reloaded_none" => {
            "\u{2713} 훅 다시 로드 완료 — 활성 등록 없음.\n.code-cli/settings.json 또는 스킬 frontmatter에 훅을 추가하세요."
        }
        "msg.hook.reloaded" => "\u{2713} 훅 다시 로드됨",
        "msg.hook.active" => "활성",
        "msg.hook.events_header" => "라이프사이클 이벤트",
        "msg.hook.supported" => "지원",
        "msg.hook.registered_mark" => "\u{25CF} = 등록됨",

        "msg.provider.unknown" => "알 수 없는 Provider",
        "msg.provider.available" => {
            "사용 가능: claude/anthropic, chatgpt/openai, google/gemini, cursor, custom/glm"
        }
        "msg.provider.change_failed" => "Provider 변경 실패:",
        "msg.provider.list_header" => "사용 가능한 Provider",

        "msg.model.no_list" => "이 Provider에는 모델 목록이 없습니다. 사용법: /model <name>",

        "msg.memory.usage_remember" => "사용법: /remember <key> <value>",
        "msg.memory.usage_forget" => "사용법: /forget <key>",
        "msg.memory.save_failed" => "메모리 저장 실패",
        "msg.memory.invalid_key" => "유효하지 않은 메모리 키",
        "msg.memory.invalid_key_hint" => "1~64자 ASCII 영문, 숫자, '.', '_', '-' 만 사용하세요.",
        "msg.memory.list_header" => "프로젝트 메모리",

        "msg.locale.unknown_lang" => "알 수 없는 언어",
        "msg.locale.lang_available" => "사용 가능",
        "msg.locale.theme_changed" => "테마",

        "msg.cron.usage" => {
            "사용법:\n  /cron list \u{2014} 예약 작업 보기\n  /cron remove <id> \u{2014} 작업 취소"
        }
        "msg.cron.invalid_interval" => "유효하지 않은 interval. 사용: 10s, 5m, 1h, 1d",
        "msg.cron.interval_too_short" => "Loop interval은 최소 10초여야 합니다.",
        "msg.cron.interval_too_long" => "Loop interval은 최대 7일이어야 합니다.",
        "msg.cron.lock_error" => "cron의 도구 컨텍스트를 읽을 수 없습니다 (lock contention).",

        "msg.swarm.usage" => {
            "사용법: /swarm task1; task2; task3\n최대 3개의 sub-agent를 동시에 실행합니다."
        }
        "msg.swarm.no_tasks" => "작업이 없습니다. 세미콜론으로 작업을 구분하세요.",
        "msg.swarm.preview_header" => "Swarm 작업 미리보기",
        "msg.swarm.preview_hint" => "입력창의 명령을 수정한 뒤 Enter로 실행하세요.",
        "msg.swarm.starting" => "Swarm 시작",
        "msg.swarm.starting_note" => "시간이 걸릴 수 있습니다",
        "msg.swarm.usage_subagent" => {
            "사용법: /subagent <task>\n위임된 sub-agent 작업 하나를 백그라운드로 실행합니다."
        }
        "msg.swarm.starting_subagent" => "Sub-agent 작업 시작 중...",
        "msg.swarm.no_failed_retry" => "재시도할 실패한 sub-agent 작업이 없습니다.",
        "msg.swarm.retrying_failed" => "실패한 sub-agent 재시도",

        "plan_pipeline.plan_provider" => "계획 Provider",
        "plan_pipeline.plan_model" => "계획 모델",
        "plan_pipeline.dev_provider" => "개발 Provider",
        "plan_pipeline.dev_model" => "개발 모델",
        "plan_pipeline.enable" => "Plan Pipeline 활성화",
        "plan_pipeline.disable" => "Plan Pipeline 비활성화",
        "plan_pipeline.enabled" => "현재 활성화됨",
        "plan_pipeline.disabled" => "현재 비활성화됨",
        "plan_pipeline.title_plan_provider" => "Plan Pipeline: 계획 Provider",
        "plan_pipeline.title_plan_model" => "Plan Pipeline: 계획 모델",
        "plan_pipeline.title_dev_provider" => "Plan Pipeline: 개발 Provider",
        "plan_pipeline.title_dev_model" => "Plan Pipeline: 개발 모델",

        "picker.model" => "모델 선택",
        "picker.provider" => "Provider 선택",
        "picker.language" => "언어 선택",
        "picker.approve" => "권한 모드",
        "picker.resume_session" => "세션 재개",
        "picker.command_palette" => "명령 팔레트",
        "picker.approve.bypass" => "Bypass — 모든 도구 허용",
        "picker.approve.accept_edits" => "Accept Edits — 편집 허용, Bash는 확인",
        "picker.approve.default" => "Default — 모든 쓰기 도구에 확인",
        "picker.approve.plan" => "Plan — 읽기 전용 도구만",

        "msg.approve.changed" => "권한 모드",
        "msg.perm_denied_hint" => {
            "{tool} 권한이 거부되었습니다. Shift+Tab으로 권한 모드를 변경하거나 /approve 명령을 사용하세요."
        }
        "msg.perm_continued_readonly" => "{tool} 도구는 읽기 전용으로 계속 진행합니다.",
        "help.commands_header" => "명령:",
        "help.shortcuts_header" => "단축키:",
        "help.shortcut_palette" => "명령 팔레트 열기",
        "help.shortcut_workspace" => "워크스페이스 패널 토글",
        "help.shortcut_tool_output" => "최근 도구 출력 열기",
        "help.shortcut_history" => "입력 기록 역방향 검색",
        "help.shortcut_search" => "현재 대화 검색",
        "help.shortcut_export" => "도구 출력 파일로 저장 (도구 뷰어 안에서)",
        "help.shortcut_clipboard" => "도구 출력 클립보드 복사 (도구 뷰어 안에서)",
        "help.shortcut_input_history" => "이전/다음 입력",
        "help.shortcut_workspace_tabs" => "Activity, Files, Checks, Context",
        "help.shortcut_workspace_cycle" => "이전/다음 워크스페이스 탭",
        "help.shortcut_tool_collapse" => "도구 상세 토글",
        "help.shortcut_perm_mode" => "권한 모드 순환 (default → auto-edit → plan → bypass)",
        "help.shortcut_help" => "이 도움말 오버레이 열기",
        "help.mouse_header" => "마우스:",
        "help.mouse_wheel" => "메시지 스크롤 (워크스페이스 패널 위에선 패널 스크롤)",
        "help.mouse_drag" => "왼쪽 드래그: 텍스트 선택 (놓으면 자동 클립보드 복사)",
        "help.mouse_pill" => "하단 pill 클릭으로 최신 메시지로 점프",

        "status.thinking" => "생각 중...",
        "status.message" => "메시지",
        "status.command" => "명령",
        "status.normal" => "NORMAL",
        "status.insert" => "INSERT",

        _ => t_en(key),
    }
}

#[cfg(test)]
mod tests {
    use super::t;

    #[test]
    fn plan_pipeline_setup_labels_are_localized() {
        assert_eq!(t("plan_pipeline.plan_provider", "en"), "Plan provider");
        assert_eq!(t("plan_pipeline.plan_provider", "ko"), "계획 Provider");
        assert_eq!(t("plan_pipeline.dev_model", "ko"), "개발 모델");
    }
}
