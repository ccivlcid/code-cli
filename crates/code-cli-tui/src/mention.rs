use crate::{App, Picker, PickerAction, PickerItem};
use std::path::Path;

const MAX_SCAN_DEPTH: usize = 4;
const MAX_MENTION_ITEMS: usize = 120;
const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".code-cli",
    ".idea",
    ".next",
    ".vscode",
    ".venv",
    "__pycache__",
    "build",
    "dist",
    "node_modules",
    "target",
    "venv",
];

#[derive(Clone, Eq, PartialEq)]
struct MentionCandidate {
    path: String,
    is_dir: bool,
}

pub(crate) fn open_mention_picker(app: &mut App) {
    let filter = active_mention_query(&app.input, app.cursor).unwrap_or_default();
    let items = mention_items(Path::new(&app.cwd), &filter);
    app.overlays.picker = Some(Picker {
        title: "@ Mentions".to_string(),
        items,
        selected: 0,
        scroll: 0,
        filter,
        action: PickerAction::InsertMention,
    });
}

pub(crate) fn refresh_mention_picker(picker: &mut Picker, cwd: &str) {
    picker.items = mention_items(Path::new(cwd), &picker.filter);
    picker.selected = 0;
    picker.scroll = 0;
}

pub(crate) fn apply_mention_selection(app: &mut App, value: &str) {
    if value.is_empty() {
        return;
    }
    let mention = mention_text(value);
    let (input, cursor) = replace_active_mention(&app.input, app.cursor, &mention);
    app.input = input;
    app.cursor = cursor;
}

fn mention_items(cwd: &Path, filter: &str) -> Vec<PickerItem> {
    let filter = filter.trim_start_matches('@').to_lowercase();
    let mut candidates = Vec::new();
    collect_candidates(cwd, cwd, 0, &filter, &mut candidates);
    candidates.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.path.cmp(&right.path))
    });
    candidates.truncate(MAX_MENTION_ITEMS);
    candidates
        .into_iter()
        .map(|candidate| PickerItem {
            label: format!("@{}", candidate.path),
            value: candidate.path,
            hint: if candidate.is_dir { "dir" } else { "file" }.to_string(),
            is_separator: false,
        })
        .collect()
}

fn collect_candidates(
    base: &Path,
    current: &Path,
    depth: usize,
    filter: &str,
    candidates: &mut Vec<MentionCandidate>,
) {
    if depth > MAX_SCAN_DEPTH || candidates.len() >= MAX_MENTION_ITEMS {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(current) else {
        return;
    };
    let mut entries = read_dir.filter_map(Result::ok).collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        if candidates.len() >= MAX_MENTION_ITEMS {
            break;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let is_dir = file_type.is_dir();
        if is_dir && is_ignored_dir(&path) {
            continue;
        }
        if let Some(display) = display_path(base, &path, is_dir)
            && mention_matches(&display, filter)
        {
            candidates.push(MentionCandidate {
                path: display,
                is_dir,
            });
        }
        if is_dir {
            collect_candidates(base, &path, depth + 1, filter, candidates);
        }
    }
}

fn is_ignored_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            IGNORED_DIRS
                .iter()
                .any(|ignored| ignored.eq_ignore_ascii_case(name))
        })
}

fn display_path(base: &Path, path: &Path, is_dir: bool) -> Option<String> {
    let rel = path.strip_prefix(base).ok()?;
    let mut display = rel
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    if is_dir && !display.ends_with('/') {
        display.push('/');
    }
    Some(display)
}

fn mention_matches(path: &str, filter: &str) -> bool {
    filter.is_empty() || path.to_lowercase().contains(filter)
}

fn mention_text(value: &str) -> String {
    if value.chars().any(char::is_whitespace) {
        format!("@\"{}\" ", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("@{} ", value)
    }
}

fn active_mention_query(input: &str, cursor: usize) -> Option<String> {
    let chars = input.chars().collect::<Vec<_>>();
    let (start, end) = active_mention_bounds(&chars, cursor)?;
    Some(chars[start + 1..end].iter().collect())
}

fn replace_active_mention(input: &str, cursor: usize, mention: &str) -> (String, usize) {
    let chars = input.chars().collect::<Vec<_>>();
    let cursor = cursor.min(chars.len());
    let Some((start, end)) = active_mention_bounds(&chars, cursor) else {
        let byte = char_to_byte(input, cursor);
        let mut output = input.to_string();
        output.insert_str(byte, mention);
        return (output, cursor + mention.chars().count());
    };
    let start_byte = char_to_byte(input, start);
    let end_byte = char_to_byte(input, end);
    let mut output = input.to_string();
    output.replace_range(start_byte..end_byte, mention);
    (output, start + mention.chars().count())
}

fn active_mention_bounds(chars: &[char], cursor: usize) -> Option<(usize, usize)> {
    let cursor = cursor.min(chars.len());
    let mut start = cursor;
    while start > 0 && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    (start < chars.len() && chars[start] == '@').then_some((start, cursor))
}

fn char_to_byte(input: &str, char_index: usize) -> usize {
    input
        .char_indices()
        .nth(char_index)
        .map(|(idx, _)| idx)
        .unwrap_or(input.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_active_mention_without_breaking_cjk_input() {
        let input = "한글 @mai";
        let cursor = input.chars().count();

        let (updated, cursor) = replace_active_mention(input, cursor, "@src/main.rs ");

        assert_eq!(updated, "한글 @src/main.rs ");
        assert_eq!(cursor, updated.chars().count());
    }

    #[test]
    fn inserts_mention_when_no_active_token_exists() {
        let input = "read ";
        let cursor = input.chars().count();

        let (updated, cursor) = replace_active_mention(input, cursor, "@Cargo.toml ");

        assert_eq!(updated, "read @Cargo.toml ");
        assert_eq!(cursor, updated.chars().count());
    }

    #[test]
    fn quotes_mentions_that_contain_spaces() {
        assert_eq!(
            mention_text("docs/my file.md"),
            "@\"docs/my file.md\" ".to_string()
        );
    }
}
