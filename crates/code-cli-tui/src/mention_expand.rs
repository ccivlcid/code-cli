//! Submit-time `@file` mention expansion.
//!
//! When the user types `@path/to/file.rs` in their message, we read the file
//! at submit time and prepend a "Referenced files:" context block so the
//! model sees the file contents as well as the original prompt. Directories
//! get a shallow listing rather than recursive embedding.
//!
//! Image extensions (png/jpg/jpeg/gif/webp) get a separate path: instead of
//! being embedded as text, the file bytes are base64-encoded and returned as
//! an [`ImageAttachment`] so the submit pipeline can route them through the
//! provider's vision content blocks.
//!
//! The original prompt — including the literal `@path` tokens — is preserved
//! verbatim after the context block, so the user's intent stays visible.

use base64::Engine;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Maximum bytes of file content embedded for a single file mention.
const PER_FILE_CAP: usize = 50 * 1024;
/// Maximum total bytes of embedded content across all mentions in one submit.
const TOTAL_CAP: usize = 200 * 1024;
/// Maximum directory listing entries (shallow walk).
const DIR_MAX_ENTRIES: usize = 20;
/// Maximum directory walk depth.
const DIR_MAX_DEPTH: usize = 2;
/// Bytes scanned for binary detection (NUL byte heuristic).
const BINARY_PROBE_BYTES: usize = 8 * 1024;
/// Per-image raw byte cap (5 MB).
const PER_IMAGE_CAP: usize = 5 * 1024 * 1024;
/// Total raw image bytes across all mentions in one submit (20 MB).
const TOTAL_IMAGE_CAP: usize = 20 * 1024 * 1024;

/// Image attachment extracted from an `@<path>` mention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAttachment {
    /// IANA media type, e.g. `image/png`.
    pub media_type: String,
    /// Base64-encoded image bytes (no `data:` URL prefix).
    pub base64_data: String,
    /// Original `@path` token as typed by the user.
    pub original_path: String,
    /// Raw byte length of the source image (pre-base64).
    pub raw_bytes: u64,
}

/// Result of expanding `@<path>` mentions in a user submission.
#[derive(Debug, Clone)]
pub struct ExpandedSubmission {
    /// Expanded prompt text — includes the "Referenced files:" header for any
    /// non-image file mentions plus the original input verbatim.
    pub text: String,
    /// Image attachments that the submit pipeline should add as image content
    /// blocks before the text block.
    pub images: Vec<ImageAttachment>,
}

/// Expand `@<path>` tokens in `input` into a "Referenced files:" context
/// block prepended to the original prompt, plus a list of image attachments
/// for any image-extension mentions. Returns the input unchanged when no
/// resolvable mentions are present.
pub(crate) fn expand_mentions(input: &str, cwd: &Path) -> ExpandedSubmission {
    let mentions = collect_mentions(input);
    if mentions.is_empty() {
        return ExpandedSubmission {
            text: input.to_string(),
            images: Vec::new(),
        };
    }
    let mut blocks: Vec<EmbedBlock> = Vec::new();
    let mut images: Vec<ImageAttachment> = Vec::new();
    let mut total_image_bytes: u64 = 0;
    for mention in &mentions {
        let resolved = resolve_path(cwd, mention);
        if let Some(media_type) = image_media_type(&resolved) {
            match build_image_block(mention, &resolved, media_type, &mut total_image_bytes) {
                ImageOutcome::Attached(attachment) => images.push(attachment),
                ImageOutcome::TextNote(note) => blocks.push(note),
                ImageOutcome::Skipped => continue,
            }
            continue;
        }
        match build_block(mention, &resolved) {
            Some(block) => blocks.push(block),
            None => {
                // Path doesn't exist or could not be classified — leave the
                // literal `@path` in the prompt and skip embedding.
                continue;
            }
        }
    }
    if blocks.is_empty() && images.is_empty() {
        return ExpandedSubmission {
            text: input.to_string(),
            images: Vec::new(),
        };
    }
    let text = if blocks.is_empty() {
        input.to_string()
    } else {
        let blocks = enforce_total_cap(blocks, TOTAL_CAP);
        let mut header = String::from("Referenced files:\n\n");
        for block in &blocks {
            header.push_str(&block.body);
            if !header.ends_with('\n') {
                header.push('\n');
            }
            header.push('\n');
        }
        header.push_str(input);
        header
    };
    ExpandedSubmission { text, images }
}

#[derive(Debug)]
struct EmbedBlock {
    /// Pre-formatted markdown block ready to drop into the context section.
    body: String,
    /// Approximate byte cost of the embedded content (used for total-cap
    /// enforcement). Listings have a small fixed cost; files use their byte
    /// length post-truncation.
    cost: usize,
}

fn build_block(mention: &str, resolved: &Path) -> Option<EmbedBlock> {
    let metadata = std::fs::metadata(resolved).ok()?;
    if metadata.is_dir() {
        return Some(build_dir_block(mention, resolved));
    }
    if metadata.is_file() {
        return Some(build_file_block(mention, resolved, metadata.len()));
    }
    None
}

fn build_file_block(mention: &str, path: &Path, total_bytes: u64) -> EmbedBlock {
    let lang = language_hint(path);
    match read_file_capped(path, PER_FILE_CAP) {
        Ok(ReadOutcome::Text {
            contents,
            truncated,
        }) => {
            let mut out = String::new();
            out.push_str(&format!("## {}\n", mention));
            if let Some(lang) = lang {
                out.push_str(&format!("```{}\n", lang));
            } else {
                out.push_str("```\n");
            }
            out.push_str(&contents);
            if !contents.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("```");
            if truncated {
                out.push_str(&format!(
                    "\n[... truncated, file is {} bytes total ...]",
                    total_bytes
                ));
            }
            EmbedBlock {
                cost: contents.len(),
                body: out,
            }
        }
        Ok(ReadOutcome::Binary) => EmbedBlock {
            cost: 0,
            body: format!(
                "## {}\n(binary file, {} bytes — not embedded)",
                mention, total_bytes
            ),
        },
        Err(reason) => EmbedBlock {
            cost: 0,
            body: format!("## {}\n(could not read: {})", mention, reason),
        },
    }
}

fn build_dir_block(mention: &str, path: &Path) -> EmbedBlock {
    let mut entries: Vec<DirEntry> = Vec::new();
    let mention_with_slash = if mention.ends_with('/') {
        mention.to_string()
    } else {
        format!("{}/", mention)
    };
    walk_dir(path, 0, &mut entries);
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.rel.cmp(&b.rel)));
    let mut out = String::new();
    out.push_str(&format!("## {}\n", mention_with_slash));
    if entries.is_empty() {
        out.push_str("(empty directory)");
    } else {
        for entry in entries.iter().take(DIR_MAX_ENTRIES) {
            if entry.is_dir {
                out.push_str(&format!("- {}/\n", entry.rel));
            } else {
                out.push_str(&format!("- {} ({})\n", entry.rel, format_size(entry.bytes)));
            }
        }
        if entries.len() > DIR_MAX_ENTRIES {
            out.push_str(&format!(
                "- ... ({} more entries)\n",
                entries.len() - DIR_MAX_ENTRIES
            ));
        }
    }
    EmbedBlock {
        cost: out.len(),
        body: out,
    }
}

struct DirEntry {
    rel: String,
    is_dir: bool,
    bytes: u64,
}

/// Result of attempting to attach an image at a mention.
enum ImageOutcome {
    /// Image read and base64-encoded successfully.
    Attached(ImageAttachment),
    /// Image too large or unreadable; emit a text note instead.
    TextNote(EmbedBlock),
    /// Path no longer exists; skip silently (literal `@token` stays in prompt).
    Skipped,
}

fn image_media_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    })
}

fn build_image_block(
    mention: &str,
    resolved: &Path,
    media_type: &'static str,
    total_image_bytes: &mut u64,
) -> ImageOutcome {
    let metadata = match std::fs::metadata(resolved) {
        Ok(m) => m,
        Err(_) => return ImageOutcome::Skipped,
    };
    if !metadata.is_file() {
        return ImageOutcome::Skipped;
    }
    let raw_bytes = metadata.len();
    if raw_bytes as usize > PER_IMAGE_CAP {
        let mb = raw_bytes as f64 / (1024.0 * 1024.0);
        return ImageOutcome::TextNote(EmbedBlock {
            cost: 0,
            body: format!(
                "## {}\n(image too large, {:.1} MB — not embedded)",
                mention, mb
            ),
        });
    }
    let projected = total_image_bytes.saturating_add(raw_bytes);
    if projected as usize > TOTAL_IMAGE_CAP {
        let mb = raw_bytes as f64 / (1024.0 * 1024.0);
        return ImageOutcome::TextNote(EmbedBlock {
            cost: 0,
            body: format!(
                "## {}\n(image skipped, would exceed total image cap — {:.1} MB raw)",
                mention, mb
            ),
        });
    }
    let bytes = match std::fs::read(resolved) {
        Ok(b) => b,
        Err(reason) => {
            return ImageOutcome::TextNote(EmbedBlock {
                cost: 0,
                body: format!("## {}\n(could not read image: {})", mention, reason),
            });
        }
    };
    let base64_data = base64::engine::general_purpose::STANDARD.encode(&bytes);
    *total_image_bytes = projected;
    ImageOutcome::Attached(ImageAttachment {
        media_type: media_type.to_string(),
        base64_data,
        original_path: mention.to_string(),
        raw_bytes,
    })
}

fn walk_dir(root: &Path, depth: usize, out: &mut Vec<DirEntry>) {
    if depth >= DIR_MAX_DEPTH {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(root) else {
        return;
    };
    let mut children = Vec::new();
    for entry in read_dir.flatten() {
        children.push(entry);
        if children.len() >= DIR_MAX_ENTRIES * 4 {
            break;
        }
    }
    children.sort_by_key(|e| e.path());
    for entry in children {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        // Strict canonicalisation: skip entries that escape `root`. Mirrors
        // the previous components-join shape because the `to_canonical_rel`
        // helper produces the same forward-slash form for paths walked from
        // a directory tree (no `.` / `..` components in the iterator).
        let Some(rel) = code_cli_index::path::to_canonical_rel(&path, root) else {
            continue;
        };
        if file_type.is_dir() {
            // Walk one level deeper. We surface the dir entry itself and
            // emit nested files too so the listing reflects depth-2 layout.
            out.push(DirEntry {
                rel: rel.clone(),
                is_dir: true,
                bytes: 0,
            });
            let mut nested: Vec<DirEntry> = Vec::new();
            walk_dir(&path, depth + 1, &mut nested);
            for nested_entry in nested {
                let nested_rel = format!("{}/{}", rel, nested_entry.rel);
                out.push(DirEntry {
                    rel: nested_rel,
                    is_dir: nested_entry.is_dir,
                    bytes: nested_entry.bytes,
                });
            }
        } else {
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(DirEntry {
                rel,
                is_dir: false,
                bytes,
            });
        }
        if out.len() >= DIR_MAX_ENTRIES * 4 {
            break;
        }
    }
}

enum ReadOutcome {
    Text { contents: String, truncated: bool },
    Binary,
}

fn read_file_capped(path: &Path, cap: usize) -> Result<ReadOutcome, String> {
    let mut bytes = read_prefix(path, cap.saturating_add(1))?;
    let probe_len = bytes.len().min(BINARY_PROBE_BYTES);
    if bytes[..probe_len].contains(&0u8) {
        return Ok(ReadOutcome::Binary);
    }
    let truncated = bytes.len() > cap;
    if truncated {
        bytes.truncate(cap);
    }
    let slice = &bytes[..];
    let contents = match std::str::from_utf8(slice) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(slice).into_owned(),
    };
    Ok(ReadOutcome::Text {
        contents,
        truncated,
    })
}

fn read_prefix(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut reader = file.take(max_bytes as u64);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn enforce_total_cap(mut blocks: Vec<EmbedBlock>, cap: usize) -> Vec<EmbedBlock> {
    let total: usize = blocks.iter().map(|b| b.cost).sum();
    if total <= cap || blocks.is_empty() {
        return blocks;
    }
    // Drop largest blocks one at a time and replace with a notice until under cap.
    while blocks.iter().map(|b| b.cost).sum::<usize>() > cap {
        let Some((idx, _)) = blocks.iter().enumerate().max_by_key(|(_, b)| b.cost) else {
            break;
        };
        if blocks[idx].cost == 0 {
            break;
        }
        let replacement = EmbedBlock {
            cost: 0,
            body: format!(
                "{}\n[... omitted to fit context cap ({} bytes) ...]",
                first_line(&blocks[idx].body),
                blocks[idx].cost
            ),
        };
        blocks[idx] = replacement;
    }
    blocks
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text)
}

fn collect_mentions(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' {
            let prev_ok = i == 0 || chars[i - 1].is_whitespace();
            if prev_ok && let Some((mention, end)) = parse_mention(&chars, i) {
                if !out.contains(&mention) {
                    out.push(mention);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Parse a mention starting at index `i` (where `chars[i] == '@'`). Returns
/// `(mention_text, next_index_after_mention)`. Supports both bare paths and
/// quoted paths (e.g. `@"docs/my file.md"`).
fn parse_mention(chars: &[char], i: usize) -> Option<(String, usize)> {
    let after_at = i + 1;
    if after_at >= chars.len() {
        return None;
    }
    if chars[after_at] == '"' {
        // Quoted form: capture until next unescaped `"`
        let mut j = after_at + 1;
        let mut value = String::new();
        let mut prev_escape = false;
        while j < chars.len() {
            let c = chars[j];
            if prev_escape {
                value.push(c);
                prev_escape = false;
            } else if c == '\\' {
                prev_escape = true;
            } else if c == '"' {
                if value.is_empty() {
                    return None;
                }
                return Some((value, j + 1));
            } else {
                value.push(c);
            }
            j += 1;
        }
        return None;
    }
    // Bare form: capture until whitespace or end-of-input. Strip trailing
    // punctuation that's almost certainly not part of the path.
    let mut j = after_at;
    while j < chars.len() && !chars[j].is_whitespace() {
        j += 1;
    }
    let mut end = j;
    while end > after_at {
        let last = chars[end - 1];
        if matches!(last, ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']') {
            end -= 1;
        } else {
            break;
        }
    }
    if end == after_at {
        return None;
    }
    let value: String = chars[after_at..end].iter().collect();
    Some((value, end))
}

fn resolve_path(cwd: &Path, mention: &str) -> PathBuf {
    let raw = Path::new(mention);
    if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        cwd.join(raw)
    }
}

fn language_hint(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "ts",
        "js" | "jsx" | "mjs" | "cjs" => "js",
        "py" => "python",
        "rb" => "ruby",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "cs" => "csharp",
        "md" | "markdown" => "md",
        "sh" | "bash" | "zsh" => "bash",
        "ps1" => "powershell",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "json" => "json",
        "xml" => "xml",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "scss",
        "sql" => "sql",
        "lua" => "lua",
        "php" => "php",
        _ => return None,
    })
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Render a single-line indicator that lists attached images for the chat
/// scrollback. The indicator is prepended with a newline so callers can
/// append it directly after the user's text.
pub(crate) fn format_image_indicator(images: &[ImageAttachment]) -> String {
    if images.is_empty() {
        return String::new();
    }
    let pieces: Vec<String> = images
        .iter()
        .map(|att| format!("{} ({})", att.original_path, format_size(att.raw_bytes)))
        .collect();
    let label = if images.len() == 1 {
        "1 image".to_string()
    } else {
        format!("{} images", images.len())
    };
    format!("\n[image attached: {} — {}]", label, pieces.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_root() -> PathBuf {
        let path = std::env::temp_dir().join(format!("code-cli-mention-{}", uuid_like()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn uuid_like() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{:x}-{}", nanos, std::process::id())
    }

    fn write_file(root: &Path, rel: &str, contents: &[u8]) -> PathBuf {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(contents).unwrap();
        path
    }

    #[test]
    fn collects_unique_mentions_in_order() {
        let mentions = collect_mentions("read @a.rs and @b.rs and @a.rs again");
        assert_eq!(mentions, vec!["a.rs", "b.rs"]);
    }

    #[test]
    fn ignores_at_inside_word() {
        let mentions = collect_mentions("email me at user@example.com");
        assert!(mentions.is_empty());
    }

    #[test]
    fn collects_quoted_mention_with_spaces() {
        let mentions = collect_mentions("see @\"docs/my file.md\" please");
        assert_eq!(mentions, vec!["docs/my file.md"]);
    }

    #[test]
    fn strips_trailing_punctuation_from_mention() {
        let mentions = collect_mentions("look at @src/lib.rs, then continue");
        assert_eq!(mentions, vec!["src/lib.rs"]);
    }

    #[test]
    fn embeds_small_file_under_cap() {
        let root = temp_root();
        write_file(&root, "hello.rs", b"fn main() {}\n");
        let prompt = "review @hello.rs please";
        let expanded = expand_mentions(prompt, &root).text;
        assert!(expanded.contains("Referenced files:"));
        assert!(expanded.contains("## hello.rs"));
        assert!(expanded.contains("```rust"));
        assert!(expanded.contains("fn main() {}"));
        // Original prompt is preserved verbatim after the context block.
        assert!(expanded.ends_with(prompt));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn truncates_file_over_cap() {
        let root = temp_root();
        let big = vec![b'a'; PER_FILE_CAP + 4096];
        write_file(&root, "big.txt", &big);
        let expanded = expand_mentions("read @big.txt", &root).text;
        assert!(expanded.contains("truncated"));
        assert!(expanded.contains("bytes total"));
        assert!(!expanded.contains(&"a".repeat(PER_FILE_CAP + 1)));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn lists_directory_shallow() {
        let root = temp_root();
        write_file(&root, "src/a.rs", b"// a");
        write_file(&root, "src/b.rs", b"// b");
        write_file(&root, "src/sub/c.rs", b"// c");
        let expanded = expand_mentions("scan @src", &root).text;
        assert!(expanded.contains("## src/"));
        assert!(expanded.contains("a.rs"));
        assert!(expanded.contains("b.rs"));
        // Depth-2 walk surfaces nested files too.
        assert!(expanded.contains("sub/c.rs") || expanded.contains("sub/"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn missing_path_keeps_literal_token() {
        let root = temp_root();
        let prompt = "no such @does/not/exist.rs anywhere";
        let expanded = expand_mentions(prompt, &root);
        // No referenced-files block is emitted.
        assert!(!expanded.text.contains("Referenced files:"));
        // Original prompt is preserved unchanged.
        assert_eq!(expanded.text, prompt);
        assert!(expanded.images.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn binary_file_is_skipped_with_note() {
        let root = temp_root();
        let mut data = vec![0u8; 32];
        data[3] = 0; // explicit NUL byte to trigger detection
        write_file(&root, "blob.bin", &data);
        let expanded = expand_mentions("inspect @blob.bin", &root).text;
        assert!(expanded.contains("binary file"));
        assert!(!expanded.contains("```"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn enforces_total_cap_across_mentions() {
        let root = temp_root();
        // Five files each at the per-file cap together exceed the 200 KB
        // total cap (5 * 50 KB = 250 KB).
        let big = vec![b'x'; PER_FILE_CAP];
        for name in ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] {
            write_file(&root, name, &big);
        }
        let expanded = expand_mentions(
            "merge @a.txt and @b.txt and @c.txt and @d.txt and @e.txt",
            &root,
        )
        .text;
        assert!(
            expanded.contains("omitted to fit context cap"),
            "expected omission notice in expanded output"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn no_mentions_returns_input_verbatim() {
        let prompt = "plain text without mentions";
        let expanded = expand_mentions(prompt, Path::new("."));
        assert_eq!(expanded.text, prompt);
        assert!(expanded.images.is_empty());
    }

    #[test]
    fn original_prompt_text_preserved_with_at_token() {
        let root = temp_root();
        write_file(&root, "main.rs", b"fn main() {}\n");
        let prompt = "Hello @main.rs world";
        let expanded = expand_mentions(prompt, &root).text;
        // The literal `@main.rs` token must remain visible in the suffix.
        assert!(expanded.ends_with(prompt));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn image_mention_returns_attachment_not_text_block() {
        let root = temp_root();
        // Minimal PNG-ish bytes; content doesn't have to be a real image —
        // expand_mentions trusts the extension.
        let raw = b"\x89PNG\r\n\x1a\nfake-pixels".to_vec();
        write_file(&root, "shot.png", &raw);
        let expanded = expand_mentions("look at @shot.png please", &root);
        assert_eq!(expanded.images.len(), 1);
        let attachment = &expanded.images[0];
        assert_eq!(attachment.media_type, "image/png");
        assert_eq!(attachment.original_path, "shot.png");
        assert_eq!(attachment.raw_bytes as usize, raw.len());
        // Round-trip the base64 to confirm fidelity.
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&attachment.base64_data)
            .expect("decode base64");
        assert_eq!(decoded, raw);
        // No "Referenced files:" block when only images are mentioned.
        assert!(!expanded.text.contains("Referenced files:"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn image_too_large_falls_back_to_text_note() {
        let root = temp_root();
        // 5 MB + 1 byte trips the per-image cap.
        let big = vec![0u8; PER_IMAGE_CAP + 1];
        write_file(&root, "huge.jpg", &big);
        let expanded = expand_mentions("look at @huge.jpg", &root);
        assert!(
            expanded.images.is_empty(),
            "oversized image should not be attached"
        );
        assert!(expanded.text.contains("image too large"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn mixed_text_and_image_mentions_split_correctly() {
        let root = temp_root();
        write_file(&root, "code.rs", b"fn main() {}\n");
        write_file(&root, "diagram.gif", b"GIF87a-fake");
        let expanded = expand_mentions("compare @code.rs vs @diagram.gif", &root);
        // Text file embeds in the Referenced-files block.
        assert!(expanded.text.contains("Referenced files:"));
        assert!(expanded.text.contains("## code.rs"));
        // Image file becomes an attachment instead.
        assert_eq!(expanded.images.len(), 1);
        assert_eq!(expanded.images[0].media_type, "image/gif");
        assert_eq!(expanded.images[0].original_path, "diagram.gif");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn total_image_cap_skips_later_images() {
        let root = temp_root();
        // Six images of 4 MB each: total 24 MB. After 5 we hit 20 MB cap.
        // The sixth must be rejected with a note.
        let raw = vec![0u8; 4 * 1024 * 1024];
        for name in ["a.png", "b.png", "c.png", "d.png", "e.png", "f.png"] {
            write_file(&root, name, &raw);
        }
        let prompt = "see @a.png @b.png @c.png @d.png @e.png @f.png";
        let expanded = expand_mentions(prompt, &root);
        assert_eq!(
            expanded.images.len(),
            5,
            "only first five 4 MB images fit under 20 MB total cap"
        );
        assert!(
            expanded.text.contains("would exceed total image cap"),
            "expected total-cap fallback note in text body"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn jpeg_extension_maps_to_image_jpeg() {
        let root = temp_root();
        write_file(&root, "pic.jpeg", b"jpeg-bytes");
        write_file(&root, "snap.jpg", b"jpg-bytes");
        let expanded = expand_mentions("look @pic.jpeg and @snap.jpg", &root);
        assert_eq!(expanded.images.len(), 2);
        assert!(
            expanded
                .images
                .iter()
                .all(|att| att.media_type == "image/jpeg")
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
