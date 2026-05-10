use crate::traits::{Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// Grep search tool — in-process, no external `rg` required.
pub struct GrepTool;

#[async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &str {
        "Grep"
    }

    fn description(&self) -> &str {
        "A powerful search tool built on ripgrep.\n\n\
         Usage:\n\
         - If the pattern looks like a Rust symbol (function/struct/trait/impl name), prefer GraphQuery — it returns the definition site with one hop of context, while Grep returns every textual mention.\n\
         - Use Grep for free-text search: error messages, log strings, comments, code patterns, content inside non-Rust files.\n\
         - ALWAYS use Grep for search tasks. NEVER invoke `grep` or `rg` as a Bash command.\n\
         - Supports full regex syntax (e.g., \"log.*Error\", \"function\\\\s+\\\\w+\")\n\
         - Filter files with glob parameter (e.g., \"*.js\", \"**/*.tsx\") or type parameter (e.g., \"js\", \"py\")\n\
         - Output modes: \"content\" shows matching lines, \"files_with_matches\" shows only file paths (default), \"count\" shows match counts\n\
         - Use Agent tool for open-ended searches requiring multiple rounds\n\
         - Pattern syntax: Uses ripgrep (not grep) — literal braces need escaping\n\
         - Multiline matching: By default patterns match within single lines only. For cross-line patterns, use multiline: true"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "The regex pattern to search for"
                },
                "path": {
                    "type": "string",
                    "description": "Directory or file to search in (defaults to cwd)"
                },
                "glob": {
                    "type": "string",
                    "description": "File glob filter e.g. '*.rs', '*.{ts,tsx}'"
                },
                "output_mode": {
                    "type": "string",
                    "enum": ["content", "files_with_matches", "count"],
                    "description": "Output mode: 'files_with_matches' (default), 'content', or 'count'"
                },
                "-A": {
                    "type": "number",
                    "description": "Lines to show after each match (content mode only)"
                },
                "-B": {
                    "type": "number",
                    "description": "Lines to show before each match (content mode only)"
                },
                "-C": {
                    "type": "number",
                    "description": "Context lines before and after each match (content mode only)"
                },
                "context": {
                    "type": "number",
                    "description": "Alias for -C"
                },
                "-i": {
                    "type": "boolean",
                    "description": "Case insensitive search"
                },
                "-n": {
                    "type": "boolean",
                    "description": "Show line numbers in content mode (default: true)"
                },
                "type": {
                    "type": "string",
                    "description": "File type filter: js, ts, py, rust, go, java, c, cpp, rb, php, sh, html, css, json, yaml, toml, md, xml, sql"
                },
                "head_limit": {
                    "type": "number",
                    "description": "Max entries to return (default: 250)"
                },
                "offset": {
                    "type": "number",
                    "description": "Skip first N entries before applying head_limit"
                },
                "multiline": {
                    "type": "boolean",
                    "description": "Enable multiline mode (dot matches newline, patterns can span lines)"
                }
            },
            "required": ["pattern"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let pattern = match input.get("pattern").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return ToolResult::error("Missing 'pattern' parameter"),
        };

        let search_path = input
            .get("path")
            .and_then(|v| v.as_str())
            .map(|p| {
                let path = std::path::Path::new(p);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    ctx.cwd.join(p)
                }
            })
            .unwrap_or_else(|| ctx.cwd.clone());
        let search_path = match crate::traits::validate_file_path(&search_path, &ctx.cwd) {
            Ok(path) => path,
            Err(e) => return ToolResult::error(e),
        };

        let glob_filter = input
            .get("glob")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let type_filter = input
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let output_mode = input
            .get("output_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("files_with_matches")
            .to_string();

        // Context lines: -C / context override individual -A / -B
        let context_both = input
            .get("-C")
            .and_then(|v| v.as_u64())
            .or_else(|| input.get("context").and_then(|v| v.as_u64()))
            .map(|n| n as usize);

        let after = context_both.unwrap_or_else(|| {
            input
                .get("-A")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or(0)
        });

        let before = context_both.unwrap_or_else(|| {
            input
                .get("-B")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or(0)
        });

        let case_insensitive = input.get("-i").and_then(|v| v.as_bool()).unwrap_or(false);

        // -n defaults to true in content mode
        let show_line_numbers = input.get("-n").and_then(|v| v.as_bool()).unwrap_or(true);

        let head_limit = input
            .get("head_limit")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(250);

        let offset = input
            .get("offset")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(0);

        let multiline = input
            .get("multiline")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let cwd = ctx.cwd.clone();

        let result = tokio::task::spawn_blocking(move || {
            search_files(SearchParams {
                pattern,
                search_path,
                glob_filter,
                type_filter,
                output_mode,
                after_context: after,
                before_context: before,
                case_insensitive,
                show_line_numbers,
                head_limit,
                offset,
                multiline,
                cwd,
            })
        })
        .await
        .unwrap_or_else(|e| Err(format!("Search task failed: {}", e)));

        match result {
            Ok(output) => {
                if output.is_empty() {
                    ToolResult::text("No matches found.")
                } else {
                    ToolResult::text(output)
                }
            }
            Err(e) => ToolResult::error(e),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
    fn is_read_only(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// Search parameters bundle
// ---------------------------------------------------------------------------

struct SearchParams {
    pattern: String,
    search_path: std::path::PathBuf,
    glob_filter: String,
    type_filter: String,
    output_mode: String,
    after_context: usize,
    before_context: usize,
    case_insensitive: bool,
    show_line_numbers: bool,
    head_limit: usize,
    offset: usize,
    multiline: bool,
    cwd: std::path::PathBuf,
}

// ---------------------------------------------------------------------------
// Output mode enum
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputMode {
    FilesWithMatches,
    Content,
    Count,
}

impl OutputMode {
    fn from_str(s: &str) -> Self {
        match s {
            "content" => OutputMode::Content,
            "count" => OutputMode::Count,
            _ => OutputMode::FilesWithMatches,
        }
    }
}

// ---------------------------------------------------------------------------
// Main search entry point
// ---------------------------------------------------------------------------

fn search_files(params: SearchParams) -> Result<String, String> {
    use grep_regex::RegexMatcherBuilder;

    let mode = OutputMode::from_str(&params.output_mode);

    // Build matcher
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(params.case_insensitive)
        .multi_line(params.multiline)
        .dot_matches_new_line(params.multiline)
        .build(&params.pattern)
        .map_err(|e| format!("Invalid regex pattern: {}", e))?;

    // Build glob matcher from explicit glob or type filter
    let effective_glob = resolve_glob(&params.glob_filter, &params.type_filter);
    let glob_matcher = build_glob_matcher(&effective_glob)?;

    // Collect files to search, sorted by modification time (newest first)
    let files = collect_files(&params.search_path, glob_matcher.as_ref())?;

    // Dispatch by output mode
    match mode {
        OutputMode::FilesWithMatches => search_files_with_matches(&matcher, &files, &params),
        OutputMode::Content => search_content(&matcher, &files, &params),
        OutputMode::Count => search_count(&matcher, &files, &params),
    }
}

// ---------------------------------------------------------------------------
// files_with_matches mode
// ---------------------------------------------------------------------------

fn search_files_with_matches(
    matcher: &grep_regex::RegexMatcher,
    files: &[std::path::PathBuf],
    params: &SearchParams,
) -> Result<String, String> {
    use grep_searcher::SearcherBuilder;
    use grep_searcher::sinks::UTF8;

    let mut matching_files: Vec<std::path::PathBuf> = Vec::new();

    for file_path in files {
        let mut found = false;

        SearcherBuilder::new()
            .line_number(false)
            .build()
            .search_path(
                matcher,
                file_path,
                UTF8(|_line_num, _line| {
                    found = true;
                    // Stop after first match
                    Ok(false)
                }),
            )
            .map_err(|e| format!("Search error in {}: {}", file_path.display(), e))?;

        if found {
            matching_files.push(file_path.clone());
        }
    }

    // Apply offset + head_limit
    let entries: Vec<String> = matching_files
        .iter()
        .skip(params.offset)
        .take(params.head_limit)
        .map(|p| display_path(p, &params.cwd))
        .collect();

    Ok(entries.join("\n"))
}

// ---------------------------------------------------------------------------
// content mode — with context line support
// ---------------------------------------------------------------------------

/// A collected output line from content-mode search.
struct ContentLine {
    /// Display prefix: "file:line:" or "file:" or "file:-" (context)
    prefix: String,
    text: String,
}

fn search_content(
    matcher: &grep_regex::RegexMatcher,
    files: &[std::path::PathBuf],
    params: &SearchParams,
) -> Result<String, String> {
    use grep_searcher::{SearcherBuilder, Sink, SinkContext, SinkMatch};

    let mut all_lines: Vec<ContentLine> = Vec::new();

    for file_path in files {
        if all_lines.len() >= params.offset + params.head_limit {
            break;
        }

        let display = display_path(file_path, &params.cwd);
        let show_line_nums = params.show_line_numbers;

        struct ContentSink<'a> {
            display: &'a str,
            show_line_nums: bool,
            lines: &'a mut Vec<ContentLine>,
            limit: usize,
        }

        impl<'a> Sink for ContentSink<'a> {
            type Error = std::io::Error;

            fn matched(
                &mut self,
                _searcher: &grep_searcher::Searcher,
                mat: &SinkMatch<'_>,
            ) -> Result<bool, Self::Error> {
                if self.lines.len() >= self.limit {
                    return Ok(false);
                }
                let text = String::from_utf8_lossy(mat.bytes()).into_owned();
                let text = text
                    .trim_end_matches('\n')
                    .trim_end_matches('\r')
                    .to_string();
                let prefix = if self.show_line_nums {
                    if let Some(ln) = mat.line_number() {
                        format!("{}:{}:", self.display, ln)
                    } else {
                        format!("{}:", self.display)
                    }
                } else {
                    format!("{}:", self.display)
                };
                self.lines.push(ContentLine { prefix, text });
                Ok(self.lines.len() < self.limit)
            }

            fn context(
                &mut self,
                _searcher: &grep_searcher::Searcher,
                ctx: &SinkContext<'_>,
            ) -> Result<bool, Self::Error> {
                if self.lines.len() >= self.limit {
                    return Ok(false);
                }
                let text = String::from_utf8_lossy(ctx.bytes()).into_owned();
                let text = text
                    .trim_end_matches('\n')
                    .trim_end_matches('\r')
                    .to_string();
                let prefix = if self.show_line_nums {
                    if let Some(ln) = ctx.line_number() {
                        format!("{}-{}-", self.display, ln)
                    } else {
                        format!("{}-", self.display)
                    }
                } else {
                    format!("{}-", self.display)
                };
                self.lines.push(ContentLine { prefix, text });
                Ok(self.lines.len() < self.limit)
            }
        }

        let sink = ContentSink {
            display: &display,
            show_line_nums,
            lines: &mut all_lines,
            limit: params.offset + params.head_limit,
        };

        SearcherBuilder::new()
            .line_number(true)
            .after_context(params.after_context)
            .before_context(params.before_context)
            .build()
            .search_path(matcher, file_path, sink)
            .map_err(|e| format!("Search error in {}: {}", file_path.display(), e))?;
    }

    let result: Vec<String> = all_lines
        .into_iter()
        .skip(params.offset)
        .take(params.head_limit)
        .map(|cl| format!("{}{}", cl.prefix, cl.text))
        .collect();

    Ok(result.join("\n"))
}

// ---------------------------------------------------------------------------
// count mode
// ---------------------------------------------------------------------------

fn search_count(
    matcher: &grep_regex::RegexMatcher,
    files: &[std::path::PathBuf],
    params: &SearchParams,
) -> Result<String, String> {
    use grep_searcher::SearcherBuilder;
    use grep_searcher::sinks::UTF8;

    let mut counts: Vec<(String, usize)> = Vec::new();

    for file_path in files {
        let mut count: usize = 0;

        SearcherBuilder::new()
            .line_number(false)
            .build()
            .search_path(
                matcher,
                file_path,
                UTF8(|_line_num, _line| {
                    count += 1;
                    Ok(true)
                }),
            )
            .map_err(|e| format!("Search error in {}: {}", file_path.display(), e))?;

        if count > 0 {
            counts.push((display_path(file_path, &params.cwd), count));
        }
    }

    let result: Vec<String> = counts
        .into_iter()
        .skip(params.offset)
        .take(params.head_limit)
        .map(|(path, cnt)| format!("{}:{}", path, cnt))
        .collect();

    Ok(result.join("\n"))
}

// ---------------------------------------------------------------------------
// File collection — sorted by mtime, newest first
// ---------------------------------------------------------------------------

fn collect_files(
    search_path: &std::path::Path,
    glob_matcher: Option<&globset::GlobMatcher>,
) -> Result<Vec<std::path::PathBuf>, String> {
    if search_path.is_file() {
        // Single-file search: ignore glob filter (user specified the file explicitly)
        return Ok(vec![search_path.to_path_buf()]);
    }

    let walker = walkdir::WalkDir::new(search_path)
        .follow_links(false)
        .max_depth(20)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_hidden_or_ignored(e));

    let mut files: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();

    for entry in walker.filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }

        // Glob filter (match against filename or relative path)
        if let Some(gm) = glob_matcher {
            let rel = entry
                .path()
                .strip_prefix(search_path)
                .unwrap_or(entry.path());
            // Try matching the full relative path AND just the filename
            let matched = gm.is_match(rel)
                || entry
                    .path()
                    .file_name()
                    .map(|n| gm.is_match(std::path::Path::new(n)))
                    .unwrap_or(false);
            if !matched {
                continue;
            }
        }

        if is_likely_binary(entry.path()) {
            continue;
        }

        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);

        files.push((entry.path().to_path_buf(), mtime));
    }

    // Sort newest-first (matching OMC Grep tool spec)
    files.sort_by(|a, b| b.1.cmp(&a.1));

    Ok(files.into_iter().map(|(p, _)| p).collect())
}

// ---------------------------------------------------------------------------
// Glob helpers
// ---------------------------------------------------------------------------

/// Merge explicit glob and type-based glob into a single pattern string.
/// The explicit `glob` parameter takes precedence; `type` is used as fallback.
fn resolve_glob(glob_filter: &str, type_filter: &str) -> String {
    if !glob_filter.is_empty() {
        return glob_filter.to_string();
    }
    type_to_glob(type_filter).unwrap_or_default().to_string()
}

/// Map a file type name to a glob pattern. Returns `None` for unknown types.
fn type_to_glob(type_name: &str) -> Option<&'static str> {
    match type_name {
        "js" => Some("*.{js,jsx,mjs,cjs}"),
        "ts" => Some("*.{ts,tsx,mts,cts}"),
        "py" => Some("*.{py,pyi}"),
        "rust" => Some("*.rs"),
        "go" => Some("*.go"),
        "java" => Some("*.java"),
        "c" => Some("*.{c,h}"),
        "cpp" => Some("*.{cpp,cxx,cc,hpp,hxx,hh}"),
        "rb" => Some("*.rb"),
        "php" => Some("*.php"),
        "sh" => Some("*.{sh,bash,zsh}"),
        "html" => Some("*.{html,htm}"),
        "css" => Some("*.{css,scss,sass,less}"),
        "json" => Some("*.json"),
        "yaml" => Some("*.{yaml,yml}"),
        "toml" => Some("*.toml"),
        "md" => Some("*.{md,markdown}"),
        "xml" => Some("*.xml"),
        "sql" => Some("*.sql"),
        _ => None,
    }
}

fn build_glob_matcher(pattern: &str) -> Result<Option<globset::GlobMatcher>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    let matcher = globset::GlobBuilder::new(pattern)
        .literal_separator(false)
        .build()
        .map_err(|e| format!("Invalid glob pattern '{}': {}", pattern, e))?
        .compile_matcher();
    Ok(Some(matcher))
}

// ---------------------------------------------------------------------------
// Path display helper — show relative to cwd when possible
// ---------------------------------------------------------------------------

fn display_path(path: &std::path::Path, cwd: &std::path::Path) -> String {
    path.strip_prefix(cwd).unwrap_or(path).display().to_string()
}

// ---------------------------------------------------------------------------
// Directory / file filters
// ---------------------------------------------------------------------------

/// Returns `true` for hidden directories and commonly ignored directories.
fn is_hidden_or_ignored(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();

    if name.starts_with('.') && name != "." {
        return true;
    }

    matches!(
        name.as_ref(),
        "node_modules"
            | "target"
            | "dist"
            | "build"
            | "__pycache__"
            | "vendor"
            | ".git"
            | ".hg"
            | ".svn"
    )
}

/// Extension-based binary file detection.
fn is_likely_binary(path: &std::path::Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    matches!(
        ext.as_str(),
        "exe"
            | "dll"
            | "so"
            | "dylib"
            | "o"
            | "a"
            | "lib"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "bmp"
            | "ico"
            | "webp"
            | "mp3"
            | "mp4"
            | "avi"
            | "mov"
            | "mkv"
            | "flac"
            | "wav"
            | "zip"
            | "tar"
            | "gz"
            | "bz2"
            | "xz"
            | "7z"
            | "rar"
            | "pdf"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "eot"
            | "pyc"
            | "pyo"
            | "class"
            | "jar"
            | "lock"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("code-cli-grep-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn explicit_dot_directory_search_root_is_not_filtered() {
        let root = temp_dir();
        let dot_dir = root.join(".code-cli");
        std::fs::create_dir_all(&dot_dir).unwrap();
        let file = dot_dir.join("config.toml");
        std::fs::write(&file, "needle").unwrap();

        let files = collect_files(&dot_dir, None).unwrap();

        assert_eq!(files, vec![file]);
        let _ = std::fs::remove_dir_all(root);
    }
}
