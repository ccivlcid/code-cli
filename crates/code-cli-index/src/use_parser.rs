//! Use-statement parsing helpers.
//!
//! Extracts `ImportsFrom` edge targets from Rust `use` statements.
//!
//! Spike followup #2: strip string-literal regions before scanning.
//! Spike followup #3: balanced-brace extraction handles 3+ nesting levels.

// ── Public API ────────────────────────────────────────────────

/// Scan `source` (post-string-literal-stripping) for `use <path>;` statements
/// and return each path string. Handles arbitrarily-nested brace groups by
/// counting brace depth rather than relying on a fixed-depth regex.
pub(crate) fn extract_use_paths(source: &str) -> Vec<String> {
    static USE_KW: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = USE_KW.get_or_init(|| {
        regex::Regex::new(r"\buse\s+").unwrap_or_else(|_| unreachable!("invalid hardcoded regex"))
    });

    let bytes = source.as_bytes();
    let mut results = Vec::new();

    for m in re.find_iter(source) {
        let start = m.end();
        let mut buf = String::new();
        let mut depth: i32 = 0;
        let mut i = start;

        while i < bytes.len() {
            let ch = bytes[i] as char;
            match ch {
                '{' => {
                    depth += 1;
                    buf.push(ch);
                }
                '}' => {
                    depth -= 1;
                    buf.push(ch);
                }
                ';' if depth == 0 => break,
                '\n' | '\r' if depth == 0 => break,
                _ => buf.push(ch),
            }
            i += 1;
        }

        let path = buf.trim().to_string();
        if !path.is_empty() {
            results.push(path);
        }
    }

    results
}

/// Replace string-literal contents with spaces so `use` statements inside
/// string literals don't produce false-positive import edges.
pub(crate) fn strip_string_literals(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let bytes = content.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if i + 1 < len && bytes[i] == b'r' {
            if let Some(new_i) = try_strip_raw_string(content, bytes, &mut out, i) {
                i = new_i;
                continue;
            }
        }
        if bytes[i] == b'"' {
            i = strip_regular_string(bytes, &mut out, i, len);
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Recursively expand a `use` path that may contain brace groups.
pub(crate) fn expand_use_path(path: &str) -> Vec<String> {
    let path = path.trim();

    if let Some(brace_pos) = find_top_level_brace(path) {
        let prefix = path[..brace_pos].trim_end_matches(':').trim();
        let inner = &path[brace_pos + 1..];
        if let Some(close_pos) = find_matching_close(inner) {
            return expand_brace_group(prefix, &inner[..close_pos]);
        }
    }

    let path = path.find(" as ").map_or(path, |p| path[..p].trim());
    vec![path.to_string()]
}

// ── Private helpers ───────────────────────────────────────────

fn expand_brace_group(prefix: &str, items_str: &str) -> Vec<String> {
    let mut result = Vec::new();
    for item in split_top_level_commas(items_str) {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        if item == "self" {
            if !prefix.is_empty() {
                result.push(prefix.to_string());
            }
            continue;
        }
        let sub = if prefix.is_empty() {
            expand_use_path(item)
        } else {
            expand_use_path(&format!("{}::{}", prefix, item))
        };
        result.extend(sub);
    }
    result
}

fn try_strip_raw_string(content: &str, bytes: &[u8], out: &mut String, i: usize) -> Option<usize> {
    let hashes = count_hashes(bytes, i + 1);
    let quote_pos = i + 1 + hashes;
    if quote_pos >= bytes.len() || bytes[quote_pos] != b'"' {
        return None;
    }
    out.push_str(&content[i..=quote_pos]);
    let close_pat: String = std::iter::once('"')
        .chain(std::iter::repeat_n('#', hashes))
        .collect();
    let search_from = quote_pos + 1;
    let end = content[search_from..].find(&close_pat)?;
    let body_end = search_from + end;
    for ch in content[search_from..body_end].chars() {
        if ch == '\n' {
            out.push('\n');
        } else {
            out.push(' ');
        }
    }
    let close_end = body_end + close_pat.len();
    out.push_str(&content[body_end..close_end]);
    Some(close_end)
}

fn strip_regular_string(bytes: &[u8], out: &mut String, start: usize, len: usize) -> usize {
    out.push('"');
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' {
            out.push(' ');
            out.push(' ');
            i += 2;
        } else if bytes[i] == b'"' {
            out.push('"');
            i += 1;
            break;
        } else if bytes[i] == b'\n' {
            out.push('\n');
            i += 1;
        } else {
            out.push(' ');
            i += 1;
        }
    }
    i
}

fn count_hashes(bytes: &[u8], start: usize) -> usize {
    let mut n = 0;
    let mut pos = start;
    while pos < bytes.len() && bytes[pos] == b'#' {
        n += 1;
        pos += 1;
    }
    n
}

fn find_top_level_brace(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '{' if depth == 0 => return Some(i),
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn find_matching_close(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}
