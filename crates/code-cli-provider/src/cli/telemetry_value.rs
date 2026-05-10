use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::telemetry::ExternalToolStart;

pub(super) fn build_external_tool_start(
    json: &serde_json::Value,
    item: &serde_json::Value,
) -> Option<ExternalToolStart> {
    let name = external_tool_name(json, item)?;
    let input = external_tool_input(&name, json, item);
    let id = external_tool_id(json, item, &name, &input);
    Some(ExternalToolStart { id, name, input })
}

pub(super) fn external_tool_content(json: &serde_json::Value, item: &serde_json::Value) -> String {
    let stdout = content_field_any(item, &["stdout", "output"]);
    let stderr = content_field_any(item, &["stderr"]);
    let output = content_field_any(
        item,
        &["aggregated_output", "content", "result", "response", "text"],
    );
    if stderr.is_none()
        && output.is_none()
        && let Some(stdout) = stdout.as_deref()
    {
        return stdout.trim().to_string();
    }
    let mut parts = Vec::new();
    push_labeled_text(&mut parts, "stdout", stdout);
    push_labeled_text(&mut parts, "stderr", stderr);
    push_labeled_text(&mut parts, "output", output);
    if parts.is_empty() {
        push_labeled_text(
            &mut parts,
            "output",
            content_field_any(json, &["output", "result", "response"]),
        );
    }
    parts.join("\n")
}

pub(super) fn external_tool_summary(
    json: &serde_json::Value,
    item: &serde_json::Value,
    content: &str,
) -> String {
    if let Some(exit_code) = number_field_any(item, &["exit_code", "exitCode"]) {
        return format!("exit code {exit_code}: {}", first_summary_line(content));
    }
    if let Some(status) =
        text_field_any(item, &["status"]).or_else(|| text_field_any(json, &["status"]))
    {
        if is_success_status(&status) {
            return first_summary_line(content);
        }
        return format!("{status}: {}", first_summary_line(content));
    }
    first_summary_line(content)
}

pub(super) fn external_tool_is_error(json: &serde_json::Value, item: &serde_json::Value) -> bool {
    bool_field_any(item, &["is_error", "isError"])
        .or_else(|| bool_field_any(json, &["is_error", "isError"]))
        .unwrap_or(false)
        || number_field_any(item, &["exit_code", "exitCode"]).is_some_and(|code| code != 0)
        || text_field_any(item, &["status"])
            .map(|status| status.contains("error") || status.contains("fail"))
            .unwrap_or(false)
}

fn external_tool_name(json: &serde_json::Value, item: &serde_json::Value) -> Option<String> {
    if command_text(json, item).is_some() {
        return Some("Bash".to_string());
    }
    if has_shell_result_fields(json) || has_shell_result_fields(item) {
        return Some("Bash".to_string());
    }
    let kind = tool_kind(item).or_else(|| tool_kind(json))?;
    Some(normalize_tool_name(&kind))
}

fn external_tool_input(
    name: &str,
    json: &serde_json::Value,
    item: &serde_json::Value,
) -> serde_json::Value {
    let mut input = serde_json::Map::new();
    if name == "Bash" {
        insert_if_some(&mut input, "command", command_text(json, item));
    } else {
        insert_if_some(&mut input, "file_path", path_text(json, item));
    }
    insert_if_some(&mut input, "pattern", pattern_text(json, item));
    if input.is_empty() {
        return fallback_input(json, item);
    }
    serde_json::Value::Object(input)
}

fn external_tool_id(
    json: &serde_json::Value,
    item: &serde_json::Value,
    name: &str,
    input: &serde_json::Value,
) -> String {
    text_field_any(json, &["call_id", "tool_call_id", "id"])
        .or_else(|| text_field_any(item, &["call_id", "tool_call_id", "id"]))
        .unwrap_or_else(|| stable_tool_id(name, &input.to_string()))
}

pub(super) fn normalize_tool_name(kind: &str) -> String {
    match kind {
        kind if kind.contains("read") => "Read".to_string(),
        kind if kind.contains("grep") || kind.contains("search") => "Grep".to_string(),
        kind if kind.contains("glob") || kind.contains("list") => "Glob".to_string(),
        kind if kind.contains("write") || kind.contains("edit") || kind.contains("patch") => {
            "Edit".to_string()
        }
        kind if kind.contains("shell") || kind.contains("command") || kind.contains("exec") => {
            "Bash".to_string()
        }
        _ => kind.to_string(),
    }
}

fn has_shell_result_fields(value: &serde_json::Value) -> bool {
    value.get("stdout").is_some()
        || value.get("stderr").is_some()
        || value.get("exit_code").is_some()
        || value.get("exitCode").is_some()
}

fn is_success_status(status: &str) -> bool {
    matches!(
        status.to_ascii_lowercase().as_str(),
        "success" | "succeeded" | "completed" | "complete" | "ok"
    )
}

pub(super) fn tool_kind(value: &serde_json::Value) -> Option<String> {
    text_field_any(value, &["tool_name", "name", "type"]).map(|kind| kind.to_ascii_lowercase())
}

pub(super) fn command_text(json: &serde_json::Value, item: &serde_json::Value) -> Option<String> {
    text_or_array_field(item, "command")
        .or_else(|| text_or_array_field(json, "command"))
        .or_else(|| text_or_array_field(item, "cmd"))
        .or_else(|| text_or_array_field(json, "cmd"))
        .or_else(|| nested_text_field(item, &["input", "command"]))
        .or_else(|| nested_text_field(json, &["input", "command"]))
        .or_else(|| nested_text_field(item, &["args", "command"]))
        .or_else(|| nested_text_field(json, &["args", "command"]))
        .or_else(|| nested_text_field(item, &["arguments", "command"]))
        .or_else(|| nested_text_field(json, &["arguments", "command"]))
}

pub(super) fn path_text(json: &serde_json::Value, item: &serde_json::Value) -> Option<String> {
    text_field_any(item, &["file_path", "path", "file"])
        .or_else(|| text_field_any(json, &["file_path", "path", "file"]))
        .or_else(|| nested_text_field(item, &["input", "file_path"]))
        .or_else(|| nested_text_field(json, &["input", "file_path"]))
        .or_else(|| nested_text_field(item, &["args", "file_path"]))
        .or_else(|| nested_text_field(json, &["args", "file_path"]))
        .or_else(|| nested_text_field(item, &["args", "path"]))
        .or_else(|| nested_text_field(json, &["args", "path"]))
        .or_else(|| nested_text_field(item, &["arguments", "file_path"]))
        .or_else(|| nested_text_field(json, &["arguments", "file_path"]))
}

pub(super) fn pattern_text(json: &serde_json::Value, item: &serde_json::Value) -> Option<String> {
    text_field_any(item, &["pattern", "query"])
        .or_else(|| text_field_any(json, &["pattern", "query"]))
        .or_else(|| nested_text_field(item, &["input", "pattern"]))
        .or_else(|| nested_text_field(json, &["input", "pattern"]))
        .or_else(|| nested_text_field(item, &["args", "pattern"]))
        .or_else(|| nested_text_field(json, &["args", "pattern"]))
        .or_else(|| nested_text_field(item, &["arguments", "pattern"]))
        .or_else(|| nested_text_field(json, &["arguments", "pattern"]))
}

pub(super) fn text_field_any(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(json_text_value))
}

pub(super) fn content_field_any(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(json_content_value))
}

pub(super) fn number_field_any(value: &serde_json::Value, keys: &[&str]) -> Option<i64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(|value| value.as_i64()))
}

pub(super) fn bool_field_any(value: &serde_json::Value, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(|value| value.as_bool()))
}

pub(super) fn find_nested_key<'a>(
    value: &'a serde_json::Value,
    keys: &[&str],
) -> Option<&'a serde_json::Value> {
    if let Some(found) = keys.iter().find_map(|key| value.get(*key)) {
        return Some(found);
    }
    match value {
        serde_json::Value::Object(object) => object
            .values()
            .find_map(|nested| find_nested_key(nested, keys)),
        serde_json::Value::Array(items) => items
            .iter()
            .find_map(|nested| find_nested_key(nested, keys)),
        _ => None,
    }
}

pub(super) fn fallback_input(
    json: &serde_json::Value,
    item: &serde_json::Value,
) -> serde_json::Value {
    item.get("input")
        .or_else(|| item.get("args"))
        .or_else(|| item.get("arguments"))
        .or_else(|| json.get("input"))
        .or_else(|| json.get("args"))
        .or_else(|| json.get("arguments"))
        .cloned()
        .unwrap_or_else(|| serde_json::Value::Object(Default::default()))
}

pub(super) fn insert_if_some(
    map: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    value: Option<String>,
) {
    if let Some(value) = value {
        map.insert(key.to_string(), serde_json::Value::String(value));
    }
}

pub(super) fn push_labeled_text(parts: &mut Vec<String>, label: &str, text: Option<String>) {
    if let Some(text) = text
        && !text.trim().is_empty()
    {
        parts.push(format!("{label}: {}", text.trim()));
    }
}

pub(super) fn first_summary_line(content: &str) -> String {
    let mut iter = content.lines().filter(|line| !line.trim().is_empty());
    let Some(first) = iter.next() else {
        return "completed".to_string();
    };
    let first = first.trim();
    // Many CLI errors put the actual reason on the line(s) AFTER a header
    // (`rg: regex parse error:` → next line has the pattern, the line after
    // that has `error: <reason>`). Truncating at the first line throws the
    // reason away. When the first line ends in `:` it's almost always such
    // a header, so we keep stitching more non-empty lines until we either
    // run out, hit a line that doesn't look like a continuation, or fill
    // the 200-char budget. Lines are joined with ` | ` so the result still
    // fits on a single status row in the message list.
    let mut buf = first.to_string();
    if first.ends_with(':') {
        for line in iter.take(3) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            buf.push_str(" | ");
            buf.push_str(trimmed);
            if buf.chars().count() >= 200 {
                break;
            }
        }
    }
    truncate_chars(&buf, 200)
}

pub(super) fn stable_tool_id(name: &str, seed: &str) -> String {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    seed.hash(&mut hasher);
    format!("codex-tool-{:x}", hasher.finish())
}

fn text_or_array_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value.get(key).and_then(json_text_value)
}

fn nested_text_field(value: &serde_json::Value, path: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    json_text_value(current)
}

fn json_text_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Array(parts) => {
            let joined = parts
                .iter()
                .filter_map(json_text_value)
                .collect::<Vec<_>>()
                .join(" ");
            (!joined.is_empty()).then_some(joined)
        }
        _ => None,
    }
}

fn json_content_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) if !text.is_empty() => Some(text.clone()),
        serde_json::Value::Array(parts) => {
            let joined = parts
                .iter()
                .filter_map(json_content_value)
                .collect::<Vec<_>>()
                .join("\n");
            (!joined.is_empty()).then_some(joined)
        }
        serde_json::Value::Object(object) => object
            .get("text")
            .or_else(|| object.get("content"))
            .and_then(json_content_value)
            .or_else(|| Some(value.to_string())),
        serde_json::Value::Bool(_) | serde_json::Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::first_summary_line;

    /// Simple single-line error stays unchanged — no ` | ` continuation.
    #[test]
    fn single_line_error_passes_through_verbatim() {
        assert_eq!(first_summary_line("nope: not found"), "nope: not found");
    }

    /// Regression: ripgrep prints the failure reason on the line(s) AFTER
    /// "rg: regex parse error:". The previous truncation at the first
    /// non-empty line dropped the reason, leaving the user with a header
    /// and no diagnostic — `(rg: regex parse error:)` and nothing more.
    #[test]
    fn header_colon_pulls_in_following_lines_so_real_reason_is_visible() {
        let ripgrep_output =
            "rg: regex parse error:\n    foo[\n       ^\nerror: unclosed character class\n";
        let summary = first_summary_line(ripgrep_output);
        assert!(
            summary.contains("rg: regex parse error:"),
            "header should remain: {summary}"
        );
        assert!(
            summary.contains("unclosed character class"),
            "actual error must survive truncation: {summary}"
        );
    }

    /// Empty / whitespace-only content falls back to the "completed"
    /// sentinel so the summary is never empty.
    #[test]
    fn empty_content_falls_back_to_completed() {
        assert_eq!(first_summary_line(""), "completed");
        assert_eq!(first_summary_line("   \n\n\t"), "completed");
    }
}
