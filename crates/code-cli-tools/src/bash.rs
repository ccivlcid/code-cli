use crate::traits::{PermissionResult, Tool, ToolContext, ToolResult};
use async_trait::async_trait;

mod runner;

/// Executes shell commands with bounded output and process-tree cleanup.
pub struct BashTool;

#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &str {
        "Bash"
    }

    fn description(&self) -> &str {
        "Executes a given bash command and returns its output.\n\n\
         The working directory persists between commands, but shell state does not.\n\n\
         IMPORTANT: Avoid using this tool to run `find`, `grep`, `cat`, `head`, `tail`, `sed`, `awk`, or `echo` commands. \
         Instead, use the appropriate dedicated tool:\n\
         - File search: Use Glob (NOT find or ls)\n\
         - Content search: Use Grep (NOT grep or rg)\n\
         - Read files: Use Read (NOT cat/head/tail)\n\
         - Edit files: Use Edit (NOT sed/awk)\n\
         - Write files: Use Write (NOT echo >/cat <<EOF)\n\n\
         Instructions:\n\
         - Always quote file paths that contain spaces with double quotes\n\
         - Try to maintain your current working directory by using absolute paths\n\
         - You may specify an optional timeout in milliseconds (up to 600000ms / 10 minutes). Default: 120000ms (2 minutes).\n\
         - stdout + stderr are capped at 256KiB. Commands exceeding that cap are terminated.\n\
         - Timeout and output-cap cleanup terminate the process tree, not just the shell child.\n\
         - Keep each Bash call to one operation. Avoid pipes, redirection, fallbacks, or command chains when a dedicated tool or separate call will work.\n\
         - Avoid unnecessary `sleep` commands - just run commands directly\n\n\
         For git commands:\n\
         - Prefer creating a new commit rather than amending an existing commit\n\
         - Never skip hooks (--no-verify) or bypass signing unless the user explicitly asks\n\
         - Never run destructive operations (git reset --hard, git push --force) unless explicitly requested\n\
         - Before running destructive operations, consider whether there is a safer alternative"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The bash command to execute"
                },
                "timeout": {
                    "type": "number",
                    "description": "Timeout in milliseconds (default: 120000, max: 600000)"
                },
                "description": {
                    "type": "string",
                    "description": "Description of what the command does"
                }
            },
            "required": ["command"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let command = match input.get("command").and_then(|v| v.as_str()) {
            Some(cmd) => cmd,
            None => return ToolResult::error("Missing 'command' parameter"),
        };

        let _description = input.get("description").and_then(|v| v.as_str());
        let timeout_ms = input
            .get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(runner::DEFAULT_TIMEOUT_MS)
            .min(runner::MAX_TIMEOUT_MS);

        match runner::execute_command(command, &ctx.cwd, timeout_ms).await {
            Ok(output) => command_output_to_tool_result(output),
            Err(e) => ToolResult::error(format!("Command execution failed: {}", e)),
        }
    }

    async fn check_permissions(
        &self,
        input: &serde_json::Value,
        ctx: &ToolContext,
    ) -> PermissionResult {
        if ctx.permission_mode == crate::traits::PermissionMode::Bypass {
            return PermissionResult::Allow;
        }
        if ctx.permission_mode == crate::traits::PermissionMode::Plan {
            return PermissionResult::Deny {
                reason: "Bash execution blocked in plan mode".to_string(),
            };
        }
        if ctx.session_allowed.iter().any(|t| t == "Bash") {
            return PermissionResult::Allow;
        }
        if let Some(cmd) = input.get("command").and_then(|v| v.as_str())
            && let crate::permissions::CommandRisk::NeedsPermission(reason) =
                crate::permissions::classify_command(cmd)
        {
            return PermissionResult::Deny { reason };
        }
        PermissionResult::Allow
    }
}

fn command_output_to_tool_result(result: runner::CommandOutput) -> ToolResult {
    let mut output = join_command_output(&result.stdout, &result.stderr);
    append_failure_notices(&mut output, &result);
    // Mask credential-shaped substrings before the output flows back to the
    // model: shell output is a prime exfiltration surface for any secret the
    // user has in env vars or paths printed by their commands.
    output = crate::secret_scrub::scrub(&output);
    if result.timed_out || result.output_capped {
        ToolResult::error(output)
    } else if result.exit_code != 0 {
        output.push_str(&format!("\nExit code: {}", result.exit_code));
        ToolResult::error(output)
    } else {
        ToolResult::text(output)
    }
}

fn join_command_output(stdout: &str, stderr: &str) -> String {
    let mut output = String::new();
    if !stdout.is_empty() {
        output.push_str(stdout);
    }
    if !stderr.is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(stderr);
    }
    output
}

fn append_failure_notices(output: &mut String, result: &runner::CommandOutput) {
    if result.timed_out {
        append_notice(
            output,
            format!(
                "Command timed out after {}ms. Process tree was terminated. Captured partial output only.",
                result.timeout_ms
            ),
        );
    }
    if result.output_capped {
        append_notice(
            output,
            format!(
                "Command output exceeded {} bytes and was terminated. Captured partial output only.",
                runner::MAX_OUTPUT_BYTES
            ),
        );
    }
}

fn append_notice(output: &mut String, notice: String) {
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    output.push_str(&notice);
}
