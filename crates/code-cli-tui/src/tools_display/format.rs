//! Tool-start line formatting + parsing.
//!
//! `format_tool_start` is called from the engine event stream to produce the
//! human-readable summary that appears next to the bullet (e.g. `Read
//! src/main.rs`, `Bash $ cargo check`). The matching parsers turn those
//! strings — once they reach the message log — back into structured
//! `ToolStartLine` / `ChangeLine` records the renderer can map onto rows.

use crate::SYM_BULLET;

/// Format tool start as a compact, scannable action row.
pub(crate) fn format_tool_start(name: &str, input: &serde_json::Value) -> String {
    let get_str = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("?");
    match name {
        "Edit" => {
            let is_create = input
                .get("old_string")
                .and_then(|v| v.as_str())
                .map(|s| s.is_empty())
                .unwrap_or(false);
            let verb = if is_create { "Create" } else { "Update" };
            format!("{}  {}", verb, short_path(get_str("file_path")))
        }
        "Read" => format!("Read  {}", short_path(get_str("file_path"))),
        "Write" => format!("Write {}", short_path(get_str("file_path"))),
        "Bash" => {
            let cmd = truncate_str(
                input
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("..."),
                58,
            );
            format!("Bash  $ {}", cmd)
        }
        "Glob" => format!("Glob({})", get_str("pattern")),
        "Grep" => format!("Grep(\"{}\")", truncate_str(get_str("pattern"), 40)),
        _ => {
            let p = extract_first_string_param(input);
            if p.is_empty() {
                name.to_string()
            } else {
                format!("{}({})", name, p)
            }
        }
    }
}

pub(crate) fn format_tool_start_line(tool_use_id: &str, detail: &str) -> String {
    format!("{} [tool-id:{}] {}", SYM_BULLET, tool_use_id, detail)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ToolStartLine<'a> {
    pub(crate) text: &'a str,
    pub(crate) tool_use_id: Option<&'a str>,
}

pub(crate) fn parse_tool_start_line(trimmed: &str) -> Option<ToolStartLine<'_>> {
    let payload = trimmed.strip_prefix(SYM_BULLET)?.trim();
    if let Some(rest) = payload.strip_prefix("[tool-id:")
        && let Some((tool_use_id, text)) = rest.split_once(']')
    {
        return Some(ToolStartLine {
            text: text.trim(),
            tool_use_id: Some(tool_use_id),
        });
    }
    Some(ToolStartLine {
        text: payload,
        tool_use_id: None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChangeLine<'a> {
    pub(crate) text: &'a str,
    pub(crate) op: Option<&'a str>,
    pub(crate) path: Option<&'a str>,
}

pub(crate) fn parse_file_change_line(trimmed: &str) -> Option<ChangeLine<'_>> {
    let payload = trimmed.strip_prefix("[file-change]")?;
    if let Some(rest) = payload.strip_prefix("[change:")
        && let Some((metadata, text)) = rest.split_once(']')
    {
        let (op, path) = metadata
            .split_once('|')
            .map(|(op, path)| (Some(op), Some(path)))
            .unwrap_or((None, None));
        return Some(ChangeLine {
            text: text.trim(),
            op,
            path,
        });
    }
    Some(ChangeLine {
        text: payload.trim(),
        op: None,
        path: None,
    })
}

/// Truncate a string to `max` chars, appending … if truncated.
pub(super) fn truncate_str(s: &str, max: usize) -> String {
    let short: String = s.chars().take(max).collect();
    if short.chars().count() < s.chars().count() {
        format!("{}…", short)
    } else {
        short
    }
}

/// Extract the first string value from a JSON object for generic tool display.
fn extract_first_string_param(input: &serde_json::Value) -> String {
    input
        .as_object()
        .and_then(|obj| obj.values().find_map(|v| v.as_str()))
        .map(|s| truncate_str(s, 40))
        .unwrap_or_default()
}

/// Shorten a file path: keep only the last 2 components.
pub(crate) fn short_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if parts.len() <= 2 {
        parts.join("/")
    } else {
        format!("…/{}", parts[parts.len() - 2..].join("/"))
    }
}

/// Format elapsed duration in human-readable form.
pub(crate) fn format_elapsed(d: std::time::Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{}ms", ms)
    } else {
        let secs = d.as_secs_f64();
        if secs < 60.0 {
            format!("{:.1}s", secs)
        } else {
            let mins = secs as u64 / 60;
            let rem = secs as u64 % 60;
            format!("{}m{}s", mins, rem)
        }
    }
}
