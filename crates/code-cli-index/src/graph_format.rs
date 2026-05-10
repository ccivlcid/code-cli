//! Formatting helpers for [`crate::graph::Graph::format_for_prompt`].
//!
//! Kept in a separate file so `graph.rs` stays under 500 lines.

use crate::types::{CodeNode, PolicyNode};

/// Split the total budget between policy and code partitions per Decision D.
pub(super) fn split_budget(
    total: usize,
    code_floor: usize,
    policy_empty: bool,
    code_empty: bool,
) -> (usize, usize) {
    if policy_empty && code_empty {
        return (0, 0);
    }
    if policy_empty {
        return (0, total);
    }
    if code_empty {
        return (total, 0);
    }
    // Both kinds present: code gets at least code_floor.
    let code_reserved = code_floor.min(total);
    let policy_budget = total.saturating_sub(code_reserved);
    (policy_budget, total.saturating_sub(policy_budget))
}

/// Numeric rank for priority strings (higher = more important).
pub(super) fn priority_rank(priority: &str) -> u8 {
    match priority {
        "high" => 2,
        "medium" => 1,
        _ => 0,
    }
}

/// Emit formatted policy node entries into `output`, up to `budget` chars.
pub(super) fn emit_policy_nodes(nodes: &[&PolicyNode], budget: usize, output: &mut String) {
    let mut remaining = budget;
    for node in nodes {
        if remaining == 0 {
            break;
        }
        let header = format!(
            "\n## {} (policy, tags: {})\n",
            node.id,
            node.tags.join(", ")
        );
        let header_chars = header.chars().count();
        if header_chars >= remaining {
            break;
        }
        remaining -= header_chars;
        output.push_str(&header);

        if let Some(summary) = &node.summary {
            let line = format!("{}\n", summary);
            append_truncated(output, &line, &mut remaining);
        }
    }
}

/// Emit formatted code node entries into `output`, up to `budget` chars.
pub(super) fn emit_code_nodes(nodes: &[&CodeNode], budget: usize, output: &mut String) {
    let mut remaining = budget;
    for node in nodes {
        if remaining == 0 {
            break;
        }
        let header = format!(
            "\n## {}::{} ({:?}, {}:{})\n",
            node.parent_module, node.name, node.kind, node.path, node.line,
        );
        let header_chars = header.chars().count();
        if header_chars >= remaining {
            break;
        }
        remaining -= header_chars;
        output.push_str(&header);

        let sig = format!("    {}\n", node.signature);
        append_truncated(output, &sig, &mut remaining);
    }
}

/// Append `text` to `output`, truncating at a char boundary if needed.
///
/// `remaining` is a *char* budget (not byte budget). This correctly handles
/// multi-byte UTF-8 text (e.g. Korean) without splitting characters. When the
/// budget is exhausted mid-text, `\n...(truncated)\n` is emitted as a marker.
pub(super) fn append_truncated(output: &mut String, text: &str, remaining: &mut usize) {
    let char_count = text.chars().count();
    if char_count <= *remaining {
        output.push_str(text);
        *remaining = remaining.saturating_sub(char_count);
    } else {
        // Truncate at char boundary — never split a UTF-8 character.
        let truncated: String = text.chars().take(*remaining).collect();
        output.push_str(&truncated);
        output.push_str("\n...(truncated)\n");
        *remaining = 0;
    }
}

pub(super) fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "the"
            | "and"
            | "for"
            | "with"
            | "from"
            | "this"
            | "that"
            | "are"
            | "was"
            | "not"
            | "can"
            | "use"
            | "let"
            | "mut"
            | "pub"
            | "fn"
            | "struct"
            | "enum"
            | "impl"
            | "mod"
            | "type"
            | "const"
            | "static"
            | "where"
            | "self"
            | "super"
            | "crate"
            | "true"
            | "false"
            | "return"
            | "match"
            | "else"
            | "if"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "in"
            | "as"
            | "ref"
            | "box"
            | "move"
            | "async"
            | "await"
            | "trait"
            | "dyn"
            | "extern"
            | "unsafe"
            | "new"
    )
}
