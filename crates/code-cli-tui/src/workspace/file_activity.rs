//! Tool-input → file activity translation, edit previews, and file summaries.
//!
//! Pure functions; no state. Called by `state.rs` when recording tool
//! starts/results to populate the Files tab in the side panel.

use super::types::{ActivityStatus, FileAction, FileActivity};

pub(super) fn file_activity_from_tool(
    name: &str,
    input: &serde_json::Value,
) -> Option<FileActivity> {
    let path = |key: &str| {
        input
            .get(key)
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
    };

    let file = match name {
        "Read" => path("file_path").map(|path| make_file_activity(FileAction::Read, path)),
        "Edit" => path("file_path").map(|path| {
            let old = input.get("old_string").and_then(|value| value.as_str());
            let new = input.get("new_string").and_then(|value| value.as_str());
            let action = input
                .get("old_string")
                .and_then(|value| value.as_str())
                .map(|old| {
                    if old.is_empty() {
                        FileAction::Create
                    } else {
                        FileAction::Modify
                    }
                })
                .unwrap_or(FileAction::Modify);
            let mut file = make_file_activity(action, path);
            file.lines_removed = old.map(line_count).unwrap_or(0);
            file.lines_added = new.map(line_count).unwrap_or(0);
            file.preview = edit_preview(old.unwrap_or(""), new.unwrap_or(""));
            file
        }),
        "Write" => path("file_path").map(|path| {
            let content = input
                .get("content")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let mut file = make_file_activity(FileAction::Create, path);
            file.lines_added = line_count(content);
            file.preview = first_content_line(content).map(|line| format!("+ {line}"));
            file
        }),
        "Grep" => path("path")
            .or_else(|| path("pattern"))
            .map(|path| make_file_activity(FileAction::Search, path)),
        "Glob" => path("pattern").map(|path| make_file_activity(FileAction::Search, path)),
        _ => path("path")
            .or_else(|| path("file_path"))
            .map(|path| make_file_activity(FileAction::Other, path)),
    }?;
    Some(file)
}

pub(super) fn tool_input_fingerprint(input: &serde_json::Value) -> String {
    serde_json::to_string(input).unwrap_or_else(|_| input.to_string())
}

pub(super) fn summarize_files(files: &[FileActivity]) -> String {
    let created = files
        .iter()
        .filter(|file| file.action == FileAction::Create)
        .count();
    let modified = files
        .iter()
        .filter(|file| file.action == FileAction::Modify)
        .count();
    let read = files
        .iter()
        .filter(|file| file.action == FileAction::Read)
        .count();
    let searched = files
        .iter()
        .filter(|file| file.action == FileAction::Search)
        .count();

    let mut parts = Vec::new();
    if created > 0 {
        parts.push(format!("created {created}"));
    }
    if modified > 0 {
        parts.push(format!("modified {modified}"));
    }
    if read > 0 {
        parts.push(format!("read {read}"));
    }
    if searched > 0 {
        parts.push(format!("searched {searched}"));
    }
    parts.join(", ")
}

fn make_file_activity(action: FileAction, path: String) -> FileActivity {
    FileActivity {
        tool_use_id: None,
        path,
        action,
        count: 1,
        last_status: ActivityStatus::Running,
        lines_added: 0,
        lines_removed: 0,
        preview: None,
        detail: None,
    }
}

fn edit_preview(old: &str, new: &str) -> Option<String> {
    if let Some(line) = first_content_line(new) {
        return Some(format!("+ {line}"));
    }
    first_content_line(old).map(|line| format!("- {line}"))
}

fn first_content_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| truncate_chars(line, 96))
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count().max(1)
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    let mut short = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max {
            short.push_str("...");
            return short;
        }
        short.push(ch);
    }
    short
}
