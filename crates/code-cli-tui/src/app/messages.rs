//! Chat history and tool-output buffer mutators. All trimming logic lives
//! here so caps stay close together and `render_cache` invariants are visible
//! at a glance.

use super::{
    ChangeRecord, ChangesViewer, ChangesViewerMode, ChatMessage, FileViewer, ToolOutputRecord,
    ToolOutputViewer,
};
use crate::{App, FileActivity};
use code_cli_tools::edit_journal;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Hard cap on lines loaded into the `/view` overlay. Anything past this is
/// dropped with a `truncated` flag so the renderer can show a footer hint.
const FILE_VIEW_MAX_LINES: usize = 5000;
/// Safety cap on raw file size before we even attempt to read it. Keeps the
/// overlay responsive on accidentally-huge files (e.g. binary blobs).
const FILE_VIEW_MAX_BYTES: u64 = 8 * 1024 * 1024;

impl App {
    /// Push a system message to the chat display.
    pub(crate) fn push_system_msg(&mut self, content: String) {
        self.messages.push(ChatMessage {
            role: "system".to_string(),
            content,
        });
    }

    /// Trim messages to prevent unbounded memory growth. Keeps the most
    /// recent `MAX_DISPLAY_MESSAGES` and drops the matching prefix from
    /// `render_cache.lines` and `render_cache.line_heights` so cached lines
    /// stay aligned with `messages` indices.
    pub(crate) fn trim_messages(&mut self) {
        const MAX_DISPLAY_MESSAGES: usize = 500;
        if self.messages.len() > MAX_DISPLAY_MESSAGES {
            let drain_count = self.messages.len() - MAX_DISPLAY_MESSAGES;
            self.messages.drain(..drain_count);
            if self.render_cache.lines.len() > drain_count {
                self.render_cache.lines.drain(..drain_count);
            } else {
                self.render_cache.lines.clear();
            }
            if self.render_cache.tool_ids.len() > drain_count {
                self.render_cache.tool_ids.drain(..drain_count);
            } else {
                self.render_cache.tool_ids.clear();
            }
            if self.render_cache.change_targets.len() > drain_count {
                self.render_cache.change_targets.drain(..drain_count);
            } else {
                self.render_cache.change_targets.clear();
            }
            if self.render_cache.line_heights.len() > drain_count {
                self.render_cache.line_heights.drain(..drain_count);
            } else {
                self.render_cache.line_heights.clear();
            }
        }
    }

    pub(crate) fn push_tool_output(&mut self, output: ToolOutputRecord) {
        const MAX_TOOL_OUTPUTS: usize = 100;
        self.tool_outputs.push(output);
        if self.tool_outputs.len() > MAX_TOOL_OUTPUTS {
            let drain_count = self.tool_outputs.len() - MAX_TOOL_OUTPUTS;
            self.tool_outputs.drain(..drain_count);
            if let Some(viewer) = &mut self.overlays.tool_output_viewer {
                viewer.selected = viewer.selected.saturating_sub(drain_count);
                viewer.scroll = 0;
            }
        }
    }

    pub(crate) fn open_tool_output_viewer(&mut self) {
        if self.tool_outputs.is_empty() {
            self.push_system_msg("No tool output available yet.".to_string());
            return;
        }
        self.overlays.tool_output_viewer = Some(ToolOutputViewer {
            selected: self.tool_outputs.len() - 1,
            scroll: 0,
            search: String::new(),
            error_only: false,
        });
    }

    /// Open the tool-output viewer focused on the record whose
    /// `tool_use_id` matches `id`. Returns `true` when a matching record
    /// was found and the viewer opened, `false` otherwise. The match is
    /// deterministic — the bridge id is set when the record is built from
    /// a tool result — so two consecutive Bash calls with identical
    /// labels still resolve to the right record.
    pub(crate) fn open_tool_output_viewer_for(&mut self, id: &str) -> bool {
        let Some(index) = self
            .tool_outputs
            .iter()
            .rposition(|record| record.tool_use_id.as_deref() == Some(id))
        else {
            return false;
        };
        self.overlays.tool_output_viewer = Some(ToolOutputViewer {
            selected: index,
            scroll: 0,
            search: String::new(),
            error_only: false,
        });
        true
    }

    /// Materialise the on-disk edit journal into the `/changes` overlay.
    /// Empty history is reported via a system message rather than opening an
    /// empty overlay, matching the tool-output overlay behavior.
    pub(crate) fn open_changes_viewer(&mut self) {
        self.open_changes_viewer_matching(None);
    }

    pub(crate) fn open_changes_viewer_for(&mut self, path: &str, op: &str) -> bool {
        self.open_changes_viewer_matching(Some((path, op)))
    }

    fn open_changes_viewer_matching(&mut self, target: Option<(&str, &str)>) -> bool {
        let cwd = Path::new(&self.cwd);
        let mut records = journal_change_records(cwd);
        records.extend(external_workspace_change_records(
            cwd,
            &self.workspace.file_activity,
        ));
        if records.is_empty() {
            self.push_system_msg(
                "No file changes recorded yet. Native Edit/Write entries and detected external workspace diffs appear here after they run."
                    .to_string(),
            );
            return false;
        }
        let selected = target
            .and_then(|(path, op)| {
                records
                    .iter()
                    .rposition(|record| record.path == path && change_op_matches(&record.op, op))
            })
            .unwrap_or_else(|| records.len() - 1);
        self.overlays.changes_viewer = Some(ChangesViewer {
            records,
            selected,
            scroll: 0,
            mode: if target.is_some() {
                ChangesViewerMode::Detail
            } else {
                ChangesViewerMode::List
            },
        });
        true
    }
}

fn journal_change_records(cwd: &Path) -> Vec<ChangeRecord> {
    edit_journal::read_all(cwd)
        .into_iter()
        .map(|entry| {
            let added = line_count(&entry.after_content);
            let removed = entry.before_content.as_deref().map(line_count).unwrap_or(0);
            ChangeRecord {
                ts: entry.ts,
                op: entry.op,
                path: entry.path,
                before: entry.before_content,
                after: entry.after_content,
                added,
                removed,
            }
        })
        .collect()
}

fn external_workspace_change_records(cwd: &Path, files: &[FileActivity]) -> Vec<ChangeRecord> {
    let mut seen = HashSet::new();
    files
        .iter()
        .filter(|file| is_detected_external_change(file))
        .filter(|file| seen.insert(file.path.clone()))
        .filter_map(|file| external_change_record(cwd, &file.path))
        .collect()
}

fn is_detected_external_change(file: &FileActivity) -> bool {
    file.detail.as_deref() == Some("changed outside native file tools")
}

fn external_change_record(cwd: &Path, path: &str) -> Option<ChangeRecord> {
    let target = cwd.join(path);
    let after = read_text_if_present(&target)?;
    let before = git_head_text(cwd, path);
    if before.as_deref() == after.as_deref() {
        return None;
    }
    let deleted = after.is_none();
    let after_text = after.unwrap_or_default();
    let op = if deleted { "delete" } else { "external" };
    Some(ChangeRecord {
        ts: 0,
        op: op.to_string(),
        path: path.to_string(),
        added: line_count(&after_text),
        removed: before.as_deref().map(line_count).unwrap_or(0),
        before,
        after: after_text,
    })
}

fn read_text_if_present(path: &Path) -> Option<Option<String>> {
    if !path.exists() {
        return Some(None);
    }
    let bytes = std::fs::read(path).ok()?;
    if looks_binary(&bytes) {
        return None;
    }
    String::from_utf8(bytes).ok().map(Some)
}

fn git_head_text(cwd: &Path, path: &str) -> Option<String> {
    let rev = format!("HEAD:{path}");
    let output = Command::new("git")
        .arg("show")
        .arg(rev)
        .current_dir(cwd)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    if looks_binary(&output.stdout) {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn change_op_matches(record_op: &str, requested_op: &str) -> bool {
    record_op == requested_op || (record_op == "external" && requested_op == "modify")
}

fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count().max(1)
    }
}

impl App {
    /// Open the `/view <path>` overlay. Resolves the path against `cwd`,
    /// rejects binary or oversized files with a system message, and caps line
    /// count at [`FILE_VIEW_MAX_LINES`].
    pub(crate) fn open_file_viewer(&mut self, raw_path: &str) {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            self.push_system_msg("Usage: /view <path>".to_string());
            return;
        }
        let cwd = PathBuf::from(&self.cwd);
        let resolved = resolve_view_path(&cwd, trimmed);
        let display_path = display_view_path(&cwd, &resolved);

        let metadata = match std::fs::metadata(&resolved) {
            Ok(m) => m,
            Err(e) => {
                self.push_system_msg(format!("Cannot open {}: {}", display_path, e));
                return;
            }
        };
        if metadata.is_dir() {
            self.push_system_msg(format!("{} is a directory.", display_path));
            return;
        }
        if metadata.len() > FILE_VIEW_MAX_BYTES {
            self.push_system_msg(format!(
                "{} is too large to view ({} bytes, cap {}).",
                display_path,
                metadata.len(),
                FILE_VIEW_MAX_BYTES
            ));
            return;
        }
        let bytes = match std::fs::read(&resolved) {
            Ok(b) => b,
            Err(e) => {
                self.push_system_msg(format!("Failed to read {}: {}", display_path, e));
                return;
            }
        };
        if looks_binary(&bytes) {
            self.push_system_msg(format!(
                "{} appears to be binary; refusing to view.",
                display_path
            ));
            return;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let truncated = lines.len() > FILE_VIEW_MAX_LINES;
        if truncated {
            lines.truncate(FILE_VIEW_MAX_LINES);
        }
        self.overlays.file_viewer = Some(FileViewer {
            display_path,
            lines,
            truncated,
            scroll: 0,
            search: String::new(),
            search_active: false,
        });
    }
}

fn resolve_view_path(cwd: &Path, raw: &str) -> PathBuf {
    let stripped = normalize_view_path_arg(raw);
    let candidate = Path::new(stripped);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        cwd.join(candidate)
    }
}

fn normalize_view_path_arg(raw: &str) -> &str {
    let stripped = raw.trim().trim_matches('"').trim_matches('\'');
    if let Some(mention) = stripped.strip_prefix("@\"") {
        return mention.trim_end_matches('"');
    }
    if let Some(mention) = stripped.strip_prefix("@'") {
        return mention.trim_end_matches('\'');
    }
    stripped.strip_prefix('@').unwrap_or(stripped)
}

fn display_view_path(cwd: &Path, resolved: &Path) -> String {
    resolved
        .strip_prefix(cwd)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| resolved.to_string_lossy().into_owned())
}

/// Heuristic: any NUL byte in the first 8 KiB makes us treat the file as
/// binary. Mirrors what most pagers do.
fn looks_binary(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8 * 1024)];
    head.contains(&0)
}

#[cfg(test)]
mod view_tests {
    use super::*;

    fn fake_cwd() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from("C:\\fake_cwd")
        } else {
            PathBuf::from("/fake_cwd")
        }
    }

    #[test]
    fn looks_binary_detects_nul_byte_in_head() {
        assert!(looks_binary(b"hello\0world"));
    }

    #[test]
    fn looks_binary_accepts_pure_text() {
        assert!(!looks_binary(b"plain ascii\nwith newlines\n"));
    }

    #[test]
    fn resolve_view_path_joins_relative_to_cwd() {
        let cwd = fake_cwd();
        let resolved = resolve_view_path(&cwd, "src/lib.rs");
        assert_eq!(resolved, cwd.join("src/lib.rs"));
    }

    #[test]
    fn resolve_view_path_keeps_absolute_paths() {
        let absolute = fake_cwd().join("a.txt");
        let resolved = resolve_view_path(Path::new("/other/cwd"), absolute.to_str().unwrap());
        assert_eq!(resolved, absolute);
    }

    #[test]
    fn resolve_view_path_strips_surrounding_quotes() {
        let cwd = fake_cwd();
        let resolved = resolve_view_path(&cwd, "\"src/lib.rs\"");
        assert_eq!(resolved, cwd.join("src/lib.rs"));
    }

    #[test]
    fn resolve_view_path_accepts_bare_mentions() {
        let cwd = fake_cwd();
        let resolved = resolve_view_path(&cwd, "@AGENTS.md");
        assert_eq!(resolved, cwd.join("AGENTS.md"));
    }

    #[test]
    fn resolve_view_path_accepts_quoted_mentions() {
        let cwd = fake_cwd();
        let resolved = resolve_view_path(&cwd, "@\"docs/my file.md\"");
        assert_eq!(resolved, cwd.join("docs/my file.md"));
    }

    #[test]
    fn change_op_matches_external_modify_targets() {
        assert!(change_op_matches("external", "modify"));
        assert!(change_op_matches("edit", "edit"));
        assert!(!change_op_matches("delete", "modify"));
    }
}
