//! Plan Pipeline setup and two-stage submission flow.

use crate::{
    ActivityStatus, App, ChatMessage, Picker, PickerAction, PickerItem, PlanPipelineRuntime,
    PlanPipelineStage, Toast,
};
use code_cli_core::config::PlanPipelineConfig;
use code_cli_core::query::TurnEvent;
use code_cli_provider::ContentBlock;

use super::model::model_choices;
use super::provider_picker::{build_provider_picker_items, parse_picker_value};

pub(crate) fn open_plan_pipeline_setup(app: &mut App) {
    ensure_defaults(app);
    app.overlays.picker = Some(Picker {
        title: "Plan Pipeline Setup".to_string(),
        items: setup_items(app),
        selected: 0,
        scroll: 0,
        filter: String::new(),
        action: PickerAction::PlanPipelineMenu,
    });
}

pub(crate) fn apply_plan_pipeline_selection(app: &mut App, action: PickerAction, value: String) {
    match action {
        PickerAction::PlanPipelineMenu => apply_menu_selection(app, &value),
        PickerAction::PlanPipelineDesignProvider => apply_role_provider(app, true, &value),
        PickerAction::PlanPipelineDevelopmentProvider => apply_role_provider(app, false, &value),
        PickerAction::PlanPipelineDesignModel => apply_role_model(app, true, &value),
        PickerAction::PlanPipelineDevelopmentModel => apply_role_model(app, false, &value),
        _ => {}
    }
}

pub(crate) fn try_start_plan_pipeline(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    input: &str,
) -> bool {
    let permission_mode = current_permission_mode(app);
    if !should_route_to_plan_pipeline(permission_mode) {
        if app.plan_pipeline.is_some() {
            restore_plan_pipeline_runtime(app);
        }
        return false;
    }
    ensure_defaults(app);
    if !app.config.workflow.plan_pipeline.enabled {
        app.input_set(input.to_string());
        app.push_system_msg(
            "Plan Pipeline is not enabled yet. Select Plan provider/model and Development provider/model, or choose Enable Plan Pipeline.".to_string(),
        );
        open_plan_pipeline_setup(app);
        return true;
    }
    if is_develop_previous_plan_request(input)
        && let Some(plan_output) = last_assistant_message(app)
    {
        if app.plan_pipeline.is_some() {
            start_development_stage(app, event_rx, &plan_output);
        } else {
            start_development_only_from_previous_plan(app, event_rx, input, plan_output);
        }
        return true;
    }
    if app.plan_pipeline.is_some() {
        restore_plan_pipeline_runtime(app);
    }
    let config = app.config.workflow.plan_pipeline.clone();
    let (design_provider, design_mode, design_model) = role_fields(app, &config, true);
    let restore_permission_mode = current_permission_mode(app);
    let development_permission_mode =
        if restore_permission_mode == code_cli_tools::PermissionMode::Plan {
            code_cli_tools::PermissionMode::Default
        } else {
            restore_permission_mode
        };
    let runtime = PlanPipelineRuntime {
        original_prompt: input.to_string(),
        stage: PlanPipelineStage::Designing,
        restore_provider: app.engine.provider.clone(),
        restore_model: app.engine.model.clone(),
        restore_provider_name: app.provider_name.clone(),
        restore_provider_mode: app.provider_mode.clone(),
        restore_permission_mode,
        development_permission_mode,
    };
    app.plan_pipeline = Some(runtime);

    if let Err(err) = switch_runtime(app, &design_provider, &design_mode, &design_model) {
        app.plan_pipeline = None;
        app.input_set(input.to_string());
        app.push_system_msg(format!("Plan Pipeline plan provider failed: {err}"));
        return true;
    }
    let plan_model_label = if design_model.is_empty() {
        "provider-default".to_string()
    } else {
        design_model.clone()
    };
    app.push_system_msg(format!(
        "> Plan Pipeline: plan stage ({design_provider}/{design_mode}:{plan_model_label})"
    ));
    let response_lang = response_language(app.lang(), input);
    set_permission_mode(app, code_cli_tools::PermissionMode::Plan);
    submit_pipeline_prompt(
        app,
        event_rx,
        build_design_prompt(input, response_lang),
        plan_history_prompt(input),
        input.to_string(),
        "Plan Pipeline: plan stage",
    );
    true
}

pub(crate) fn maybe_continue_plan_pipeline(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    assistant_text: &str,
) {
    let Some(stage) = app.plan_pipeline.as_ref().map(|runtime| runtime.stage) else {
        return;
    };
    match stage {
        PlanPipelineStage::Designing => start_development_stage(app, event_rx, assistant_text),
        PlanPipelineStage::Developing => finish_pipeline(app),
    }
}

pub(crate) fn restore_plan_pipeline_runtime(app: &mut App) {
    let Some(runtime) = app.plan_pipeline.take() else {
        return;
    };
    app.engine
        .set_provider_model(runtime.restore_provider, runtime.restore_model);
    app.provider_name = runtime.restore_provider_name;
    app.provider_mode = runtime.restore_provider_mode;
    crate::sync_runtime_status_state(app);
    set_permission_mode(app, runtime.restore_permission_mode);
}

fn apply_menu_selection(app: &mut App, value: &str) {
    match value {
        "design_provider" => open_role_provider_picker(app, true),
        "design_model" => open_role_model_picker(app, true),
        "development_provider" => open_role_provider_picker(app, false),
        "development_model" => open_role_model_picker(app, false),
        "enable" => {
            app.config.workflow.plan_pipeline.enabled = true;
            save_config(app);
            app.toast = Some(Toast::new(
                "Plan Pipeline enabled".to_string(),
                std::time::Duration::from_secs(2),
            ));
        }
        "disable" => {
            app.config.workflow.plan_pipeline.enabled = false;
            save_config(app);
            app.toast = Some(Toast::new(
                "Plan Pipeline disabled".to_string(),
                std::time::Duration::from_secs(2),
            ));
        }
        _ => {}
    }
}

fn apply_role_provider(app: &mut App, design: bool, value: &str) {
    let (provider, mode) = parse_picker_value(value);
    let mode = mode
        .map(str::to_string)
        .unwrap_or_else(|| provider_mode(app, provider).to_string());
    let model = default_model_for(app, provider, &mode);
    let pipeline = &mut app.config.workflow.plan_pipeline;
    if design {
        pipeline.enabled = true;
        pipeline.design_provider = provider.to_string();
        pipeline.design_provider_mode = mode.clone();
        pipeline.design_model = model;
    } else {
        pipeline.enabled = true;
        pipeline.development_provider = provider.to_string();
        pipeline.development_provider_mode = mode;
        pipeline.development_model = model;
    }
    save_config(app);
    open_plan_pipeline_setup(app);
}

fn apply_role_model(app: &mut App, design: bool, value: &str) {
    let pipeline = &mut app.config.workflow.plan_pipeline;
    pipeline.enabled = true;
    if design {
        pipeline.design_model = value.to_string();
    } else {
        pipeline.development_model = value.to_string();
    }
    save_config(app);
    open_plan_pipeline_setup(app);
}

fn start_development_stage(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    design_output: &str,
) {
    let Some((original_prompt, development_permission_mode)) =
        app.plan_pipeline.as_ref().map(|runtime| {
            (
                runtime.original_prompt.clone(),
                runtime.development_permission_mode,
            )
        })
    else {
        return;
    };
    let config = app.config.workflow.plan_pipeline.clone();
    let (provider, mode, model) = role_fields(app, &config, false);
    if let Some(runtime) = app.plan_pipeline.as_mut() {
        runtime.stage = PlanPipelineStage::Developing;
    }
    if let Err(err) = switch_runtime(app, &provider, &mode, &model) {
        restore_plan_pipeline_runtime(app);
        app.push_system_msg(format!("Plan Pipeline development provider failed: {err}"));
        return;
    }
    set_permission_mode(app, development_permission_mode);
    let model_label = if model.is_empty() {
        "provider-default".to_string()
    } else {
        model.clone()
    };
    let display = format!("Plan Pipeline: development stage ({provider}/{mode}:{model_label})");
    app.push_system_msg(format!("> {display}"));
    let response_lang = response_language(app.lang(), &original_prompt);
    submit_pipeline_prompt(
        app,
        event_rx,
        build_development_prompt(&original_prompt, design_output, response_lang),
        development_history_prompt(&original_prompt),
        display,
        "Plan Pipeline: development stage",
    );
}

fn start_development_only_from_previous_plan(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    input: &str,
    plan_output: String,
) {
    let restore_permission_mode = current_permission_mode(app);
    let development_permission_mode =
        if restore_permission_mode == code_cli_tools::PermissionMode::Plan {
            code_cli_tools::PermissionMode::Default
        } else {
            restore_permission_mode
        };
    app.plan_pipeline = Some(PlanPipelineRuntime {
        original_prompt: input.to_string(),
        stage: PlanPipelineStage::Developing,
        restore_provider: app.engine.provider.clone(),
        restore_model: app.engine.model.clone(),
        restore_provider_name: app.provider_name.clone(),
        restore_provider_mode: app.provider_mode.clone(),
        restore_permission_mode,
        development_permission_mode,
    });
    start_development_stage(app, event_rx, &plan_output);
}

fn finish_pipeline(app: &mut App) {
    restore_plan_pipeline_runtime(app);
    app.toast = Some(Toast::new(
        "Plan Pipeline completed".to_string(),
        std::time::Duration::from_secs(2),
    ));
}

fn submit_pipeline_prompt(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    prompt: String,
    history_prompt: String,
    display: String,
    notice: &str,
) {
    let cwd = std::path::PathBuf::from(&app.cwd);
    let expanded = crate::mention_expand::expand_mentions(&prompt, &cwd);
    app.messages.push(ChatMessage {
        role: "user".to_string(),
        content: display,
    });
    app.workspace.begin_turn();
    app.is_streaming = true;
    app.stream_usage = None;
    app.turn_start = Some(std::time::Instant::now());
    app.set_turn_notice(
        ActivityStatus::Running,
        notice,
        "Running the selected role model",
        None,
    );
    app.jump_to_bottom();
    app.sync_skills_with_query(&prompt);
    let mut content = Vec::with_capacity(expanded.images.len() + 1);
    for image in &expanded.images {
        content.push(ContentBlock::image_base64(
            image.media_type.clone(),
            image.base64_data.clone(),
        ));
    }
    content.push(ContentBlock::Text {
        text: expanded.text,
    });
    let history_content = vec![ContentBlock::Text {
        text: history_prompt,
    }];
    let (erx, prx) = app
        .engine
        .submit_with_content_and_history(content, history_content);
    *event_rx = Some(erx);
    app.perm_rx = Some(prx);
}

fn switch_runtime(app: &mut App, provider: &str, mode: &str, model: &str) -> anyhow::Result<()> {
    let mut config = app.config.clone();
    let entry = config.provider.get_or_create(provider);
    entry.mode = mode.to_string();
    entry.model = model.to_string();
    let provider_runtime =
        code_cli_core::provider_factory::create_provider_from_config(&config, provider)?;
    app.engine
        .set_provider_model(provider_runtime, model.to_string());
    app.provider_name = provider.to_string();
    app.provider_mode = mode.to_string();
    crate::sync_runtime_status_state(app);
    if let Some(cron) = &app.cron {
        cron.update_provider_model(app.engine.provider.clone(), app.engine.model.clone());
    }
    Ok(())
}

fn set_permission_mode(app: &mut App, mode: code_cli_tools::PermissionMode) {
    let snapshot = if let Ok(mut ctx) = app.engine.tool_ctx.try_write() {
        ctx.permission_mode = mode;
        Some(ctx.clone())
    } else {
        None
    };
    if let (Some(cron), Some(snapshot)) = (&app.cron, snapshot) {
        cron.update_tool_context(snapshot);
    }
}

fn current_permission_mode(app: &App) -> code_cli_tools::PermissionMode {
    app.engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode)
        .unwrap_or(code_cli_tools::PermissionMode::Default)
}

fn should_route_to_plan_pipeline(mode: code_cli_tools::PermissionMode) -> bool {
    mode == code_cli_tools::PermissionMode::Plan
}

fn setup_items(app: &App) -> Vec<PickerItem> {
    let config = &app.config.workflow.plan_pipeline;
    vec![
        setup_item(
            crate::i18n::t("plan_pipeline.plan_provider", app.lang()),
            "design_provider",
            role_label(app, config, true),
        ),
        setup_item(
            crate::i18n::t("plan_pipeline.plan_model", app.lang()),
            "design_model",
            role_model_label(config, true),
        ),
        setup_item(
            crate::i18n::t("plan_pipeline.dev_provider", app.lang()),
            "development_provider",
            role_label(app, config, false),
        ),
        setup_item(
            crate::i18n::t("plan_pipeline.dev_model", app.lang()),
            "development_model",
            role_model_label(config, false),
        ),
        setup_item(
            crate::i18n::t("plan_pipeline.enable", app.lang()),
            "enable",
            enabled_hint(app, config),
        ),
        setup_item(
            crate::i18n::t("plan_pipeline.disable", app.lang()),
            "disable",
            enabled_hint(app, config),
        ),
    ]
}

fn setup_item(label: impl Into<String>, value: &str, hint: String) -> PickerItem {
    PickerItem {
        label: label.into(),
        value: value.to_string(),
        hint,
        is_separator: false,
    }
}

fn open_role_provider_picker(app: &mut App, design: bool) {
    app.overlays.picker = Some(Picker {
        title: if design {
            crate::i18n::t("plan_pipeline.title_plan_provider", app.lang()).to_string()
        } else {
            crate::i18n::t("plan_pipeline.title_dev_provider", app.lang()).to_string()
        },
        selected: 0,
        scroll: 0,
        filter: String::new(),
        items: build_provider_picker_items(app),
        action: if design {
            PickerAction::PlanPipelineDesignProvider
        } else {
            PickerAction::PlanPipelineDevelopmentProvider
        },
    });
}

fn open_role_model_picker(app: &mut App, design: bool) {
    let config = app.config.workflow.plan_pipeline.clone();
    let (provider, mode, current) = role_fields(app, &config, design);
    let mut models = app
        .model_list_cache
        .get(&provider)
        .filter(|cached| !cached.is_empty())
        .map(|cached| {
            cached
                .iter()
                .map(|id| (id.clone(), id.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| model_choices(&provider, &mode));
    if !current.is_empty() && !models.iter().any(|(id, _)| id == &current) {
        models.insert(0, (current.clone(), format!("Current ({current})")));
    }
    if models.is_empty() {
        app.push_system_msg("No model list is available for this Plan Pipeline role.".to_string());
        open_plan_pipeline_setup(app);
        return;
    }
    let selected = models
        .iter()
        .position(|(id, _)| id == &current)
        .unwrap_or(0);
    app.overlays.picker = Some(Picker {
        title: if design {
            crate::i18n::t("plan_pipeline.title_plan_model", app.lang()).to_string()
        } else {
            crate::i18n::t("plan_pipeline.title_dev_model", app.lang()).to_string()
        },
        selected,
        scroll: 0,
        filter: String::new(),
        items: models
            .into_iter()
            .map(|(id, label)| PickerItem {
                label,
                hint: if id.is_empty() {
                    "provider default".to_string()
                } else {
                    id.clone()
                },
                value: id,
                is_separator: false,
            })
            .collect(),
        action: if design {
            PickerAction::PlanPipelineDesignModel
        } else {
            PickerAction::PlanPipelineDevelopmentModel
        },
    });
}

fn ensure_defaults(app: &mut App) {
    let provider = app.provider_name.clone();
    let mode = app.provider_mode.clone();
    let model = app.engine.model.clone();
    let pipeline = &mut app.config.workflow.plan_pipeline;
    if pipeline.design_provider.is_empty() {
        pipeline.design_provider = provider.clone();
    }
    if pipeline.design_provider_mode.is_empty() {
        pipeline.design_provider_mode = mode.clone();
    }
    if pipeline.design_model.is_empty() {
        pipeline.design_model = model.clone();
    }
    if pipeline.development_provider.is_empty() {
        pipeline.development_provider = provider;
    }
    if pipeline.development_provider_mode.is_empty() {
        pipeline.development_provider_mode = mode;
    }
    if pipeline.development_model.is_empty() {
        pipeline.development_model = model;
    }
}

fn role_fields(app: &App, config: &PlanPipelineConfig, design: bool) -> (String, String, String) {
    let (provider, mode, model) = if design {
        (
            config.design_provider.as_str(),
            config.design_provider_mode.as_str(),
            config.design_model.as_str(),
        )
    } else {
        (
            config.development_provider.as_str(),
            config.development_provider_mode.as_str(),
            config.development_model.as_str(),
        )
    };
    let provider = if provider.is_empty() {
        app.provider_name.clone()
    } else {
        provider.to_string()
    };
    let mode = if mode.is_empty() {
        provider_mode(app, &provider).to_string()
    } else {
        mode.to_string()
    };
    let model = if model.is_empty() {
        app.config
            .provider
            .get(&provider)
            .map(|entry| entry.model.clone())
            .unwrap_or_default()
    } else {
        model.to_string()
    };
    (provider, mode, model)
}

fn provider_mode<'a>(app: &'a App, provider: &str) -> &'a str {
    app.config
        .provider
        .get(provider)
        .map(|entry| entry.mode.as_str())
        .unwrap_or("cli")
}

fn default_model_for(app: &App, provider: &str, mode: &str) -> String {
    let entry_model = app
        .config
        .provider
        .get(provider)
        .map(|entry| entry.model.clone())
        .unwrap_or_default();
    if !entry_model.is_empty() || mode == "cli" {
        return entry_model;
    }
    model_choices(provider, mode)
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| !id.is_empty())
        .unwrap_or_default()
}

fn role_label(app: &App, config: &PlanPipelineConfig, design: bool) -> String {
    let (provider, mode, _) = role_fields(app, config, design);
    format!("{provider}/{mode}")
}

fn role_model_label(config: &PlanPipelineConfig, design: bool) -> String {
    let model = if design {
        &config.design_model
    } else {
        &config.development_model
    };
    if model.is_empty() {
        "provider default".to_string()
    } else {
        model.clone()
    }
}

fn enabled_hint(app: &App, config: &PlanPipelineConfig) -> String {
    if config.enabled {
        crate::i18n::t("plan_pipeline.enabled", app.lang()).to_string()
    } else {
        crate::i18n::t("plan_pipeline.disabled", app.lang()).to_string()
    }
}

fn save_config(app: &mut App) {
    if let Err(err) = app.config.save() {
        app.push_system_msg(format!("Failed to save Plan Pipeline settings: {err}"));
    }
}

fn last_assistant_message(app: &App) -> Option<String> {
    app.messages
        .iter()
        .rev()
        .find(|message| message.role == "assistant" && !message.content.trim().is_empty())
        .map(|message| message.content.clone())
}

fn is_develop_previous_plan_request(input: &str) -> bool {
    let text = normalize_intent_text(input);
    if !contains_any(&text, DEVELOPMENT_FOLLOWUP_ACTIONS) {
        return false;
    }
    contains_any(&text, PREVIOUS_PLAN_REFERENCES) || is_short_development_followup(&text)
}

const PREVIOUS_PLAN_REFERENCES: &[&str] = &[
    "분석된",
    "분석내용",
    "분석결과",
    "분석한",
    "계획",
    "플랜",
    "설계",
    "위내용",
    "앞내용",
    "방금",
    "이내용",
    "그내용",
    "이대로",
    "그대로",
    "previous",
    "above",
    "plan",
    "analysis",
    "design",
];

const DEVELOPMENT_FOLLOWUP_ACTIONS: &[&str] = &[
    "개발",
    "구현",
    "진행",
    "실행",
    "적용",
    "반영",
    "처리",
    "만들",
    "작성",
    "수정",
    "build",
    "implement",
    "develop",
    "apply",
    "proceed",
    "execute",
    "continue",
];

fn normalize_intent_text(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .flat_map(char::to_lowercase)
        .collect()
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

fn is_short_development_followup(text: &str) -> bool {
    text.chars().count() <= 24 && contains_any(text, DEVELOPMENT_FOLLOWUP_ACTIONS)
}

fn plan_history_prompt(user_prompt: &str) -> String {
    format!(
        "Plan Pipeline plan-stage request:\n\
         {user_prompt}\n\n\
         [Internal plan-stage instructions omitted from persistent history.]"
    )
}

fn development_history_prompt(user_prompt: &str) -> String {
    format!(
        "Plan Pipeline development-stage request:\n\
         {user_prompt}\n\n\
         [Plan-stage output and internal development instructions omitted from persistent history.]"
    )
}

fn build_design_prompt(user_prompt: &str, response_lang: &'static str) -> String {
    format!(
        "You are the Plan Pipeline plan-stage model.\n\
         Respond only in {response_lang}.\n\
         Analyze the user request in read-only mode and produce a brief, practical plan.\n\
         Keep it fast: do not perform a full-repository analysis unless the user explicitly asks for it.\n\
         If the request is broad or vague, state the narrow assumption and propose the next concrete step.\n\
         Limit the answer to 6 bullets or fewer: goal, likely files/modules, steps, risks, verification.\n\
         Do not modify files. Do not run write/destructive commands.\n\n\
         User request:\n{user_prompt}"
    )
}

fn build_development_prompt(
    user_prompt: &str,
    design_output: &str,
    response_lang: &'static str,
) -> String {
    format!(
        "Respond only in {response_lang}.\n\n\
         User request:\n{user_prompt}\n\n\
         Plan-stage output:\n{design_output}\n\n\
         Now implement the request. Treat the plan as guidance, but correct it if it is wrong. \
         Keep the change scoped, avoid unnecessary exploration, and verify it."
    )
}

fn response_language(ui_lang: &str, user_prompt: &str) -> &'static str {
    if ui_lang == "ko" || contains_hangul(user_prompt) {
        "Korean"
    } else {
        "the user's language"
    }
}

fn contains_hangul(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{3130}'..='\u{318F}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_user_prompt_forces_korean_plan_prompt() {
        let prompt = build_design_prompt("분석", response_language("en", "분석"));

        assert!(prompt.contains("Respond only in Korean"));
        assert!(prompt.contains("Limit the answer to 6 bullets or fewer"));
    }

    #[test]
    fn development_prompt_preserves_korean_language_instruction() {
        let prompt = build_development_prompt("개발해줘", "계획", response_language("ko", "dev"));

        assert!(prompt.contains("Respond only in Korean"));
        assert!(prompt.contains("avoid unnecessary exploration"));
    }

    #[test]
    fn development_prompt_embeds_plan_output_without_persisting_it() {
        let plan_output = "PLAN_MARKER: edit parser.rs and run cargo check";
        let prompt = build_development_prompt("fix parser", plan_output, "the user's language");
        let history = development_history_prompt("fix parser");

        assert!(prompt.contains("User request:\nfix parser"));
        assert!(prompt.contains("Plan-stage output:\n"));
        assert!(prompt.contains(plan_output));
        assert!(!history.contains(plan_output));
        assert!(!history.contains("Plan-stage output:"));
    }

    #[test]
    fn plan_pipeline_history_prompts_omit_internal_instructions() {
        let plan_history = plan_history_prompt("build a parser");
        let dev_history = development_history_prompt("build a parser");

        assert!(plan_history.contains("Plan Pipeline plan-stage request"));
        assert!(dev_history.contains("Plan Pipeline development-stage request"));
        assert!(!plan_history.contains("You are the Plan Pipeline plan-stage model"));
        assert!(!dev_history.contains("Plan-stage output:"));
        assert!(dev_history.contains("omitted from persistent history"));
    }

    #[test]
    fn detects_develop_previous_plan_followup() {
        assert!(is_develop_previous_plan_request("분석된 내용 개발"));
        assert!(is_develop_previous_plan_request("분석내용으로 개발"));
        assert!(is_develop_previous_plan_request("분석 결과 구현"));
        assert!(is_develop_previous_plan_request("분석한 내용 실행"));
        assert!(is_develop_previous_plan_request(
            "분 석 된  내 용 으 로  개 발 해 줘"
        ));
        assert!(is_develop_previous_plan_request("이대로 진행해줘"));
        assert!(is_develop_previous_plan_request("implement the above plan"));
        assert!(is_develop_previous_plan_request("계획 구현"));
        assert!(!is_develop_previous_plan_request("분석"));
        assert!(!is_develop_previous_plan_request("계획만 세워줘"));
    }

    #[test]
    fn plan_pipeline_only_routes_in_plan_permission_mode() {
        assert!(should_route_to_plan_pipeline(
            code_cli_tools::PermissionMode::Plan
        ));
        assert!(!should_route_to_plan_pipeline(
            code_cli_tools::PermissionMode::Default
        ));
        assert!(!should_route_to_plan_pipeline(
            code_cli_tools::PermissionMode::Bypass
        ));
    }
}
