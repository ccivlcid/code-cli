use crate::traits::{AskUserPrompt, Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// AskUserQuestion — allows the LLM to ask the user a question.
///
/// In --print mode, this tool returns an error (no interactive input).
/// In TUI mode, the question is displayed and execution pauses until
/// the user responds. In API server mode, it returns a "pending" response.
///
/// Implementation: The tool returns a special marker in the result
/// that the TUI recognizes and handles interactively.
pub struct AskUserTool;

#[async_trait]
impl Tool for AskUserTool {
    fn name(&self) -> &str {
        "AskUser"
    }

    fn description(&self) -> &str {
        "Ask the user a question and wait for their response. \
         Use this when you need clarification or a decision from the user."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "question": {
                    "type": "string",
                    "description": "The question to ask the user"
                },
                "options": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional list of choices for the user (if applicable)"
                }
            },
            "required": ["question"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let question = match input.get("question").and_then(|v| v.as_str()) {
            Some(q) => q,
            None => return ToolResult::error("Missing 'question' parameter"),
        };

        let options = input
            .get("options")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
            .unwrap_or_default();

        let Some(ask_user_tx) = &ctx.ask_user_tx else {
            return ToolResult::error(
                "AskUser requires an interactive TUI session, but no user-answer channel is available.",
            );
        };

        let (response_tx, response_rx) = tokio::sync::oneshot::channel();
        let prompt = AskUserPrompt {
            question: question.to_string(),
            options: options.iter().map(|option| option.to_string()).collect(),
            response_tx,
        };
        if ask_user_tx.send(prompt).is_err() {
            return ToolResult::error("AskUser prompt could not be delivered to the UI.");
        }

        match response_rx.await {
            Ok(answer) if !answer.trim().is_empty() => ToolResult::text(format!(
                "User answered AskUser question.\n\nQuestion:\n{}\n\nAnswer:\n{}",
                question,
                answer.trim()
            )),
            Ok(_) => ToolResult::error("User submitted an empty AskUser answer."),
            Err(_) => ToolResult::error("AskUser prompt was cancelled before the user answered."),
        }
    }

    fn is_read_only(&self) -> bool {
        true
    }
    fn is_concurrency_safe(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::ApprovalMode;
    use crate::traits::PermissionMode;

    fn ctx(ask_user_tx: Option<tokio::sync::mpsc::UnboundedSender<AskUserPrompt>>) -> ToolContext {
        ToolContext {
            cwd: std::env::current_dir().unwrap(),
            session_id: "test".to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx,
        }
    }

    #[tokio::test]
    async fn ask_user_waits_for_interactive_answer() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let call = tokio::spawn(async move {
            AskUserTool
                .call(
                    serde_json::json!({
                        "question": "Choose a track",
                        "options": ["A", "B"]
                    }),
                    &ctx(Some(tx)),
                )
                .await
        });

        let prompt = rx.recv().await.expect("prompt");
        assert_eq!(prompt.question, "Choose a track");
        assert_eq!(prompt.options, vec!["A".to_string(), "B".to_string()]);
        prompt.response_tx.send("B".to_string()).unwrap();

        let result = call.await.unwrap();
        assert!(!result.is_error());
        assert!(result.content().contains("Answer:\nB"));
    }

    #[tokio::test]
    async fn ask_user_errors_without_interactive_channel() {
        let result = AskUserTool
            .call(serde_json::json!({"question": "Proceed?"}), &ctx(None))
            .await;

        assert!(result.is_error());
        assert!(result.content().contains("interactive TUI session"));
    }
}
