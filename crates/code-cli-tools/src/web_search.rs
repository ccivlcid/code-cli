use crate::traits::{Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// WebSearch tool: searches the web via DuckDuckGo Lite and returns results.
pub struct WebSearchTool;

#[async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        "WebSearch"
    }

    fn description(&self) -> &str {
        "Search the web and return results. \
         Uses DuckDuckGo to find relevant pages. \
         Returns titles, URLs, and snippets for each result."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query"
                },
                "max_results": {
                    "type": "number",
                    "description": "Max number of results to return (default: 5, max: 10)"
                }
            },
            "required": ["query"]
        })
    }

    async fn call(&self, input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
        let query = match input.get("query").and_then(|v| v.as_str()) {
            Some(q) if !q.trim().is_empty() => q.trim().to_string(),
            Some(_) => return ToolResult::error("Search query cannot be empty"),
            None => return ToolResult::error("Missing 'query' parameter"),
        };

        let max_results = input
            .get("max_results")
            .and_then(|v| v.as_u64())
            .map(|n| n.min(10) as usize)
            .unwrap_or(5);

        match search_duckduckgo(&query, max_results).await {
            Ok(output) => ToolResult::text(output),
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
// Search implementation
// ---------------------------------------------------------------------------

/// URL-encodes a query string (encodes spaces as + and special chars as %XX).
fn url_encode(query: &str) -> String {
    let mut encoded = String::with_capacity(query.len() * 2);
    for byte in query.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            b => {
                encoded.push('%');
                encoded.push(HEX_CHARS[(b >> 4) as usize]);
                encoded.push(HEX_CHARS[(b & 0xF) as usize]);
            }
        }
    }
    encoded
}

const HEX_CHARS: &[char] = &[
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F',
];

async fn search_duckduckgo(query: &str, max_results: usize) -> Result<String, String> {
    let encoded_query = url_encode(query);
    let url = format!("https://lite.duckduckgo.com/lite/?q={}", encoded_query);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("code-cli/0.1.0")
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Search request failed with status {}",
            status.as_u16()
        ));
    }

    let html = response
        .text()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    let results = parse_duckduckgo_lite(&html, max_results);

    if results.is_empty() {
        return Ok(format!("No results found for: \"{}\"", query));
    }

    let mut output = format!("Web search results for: \"{}\"\n\n", query);
    for (i, result) in results.iter().enumerate() {
        output.push_str(&format!(
            "{}. {}\n   {}\n   {}\n\n",
            i + 1,
            result.title,
            result.url,
            result.snippet,
        ));
    }
    output.push_str(&format!(
        "[{} result{}]",
        results.len(),
        if results.len() == 1 { "" } else { "s" }
    ));

    Ok(output)
}

struct SearchResult {
    title: String,
    url: String,
    snippet: String,
}

/// Parse DuckDuckGo Lite HTML to extract search results.
///
/// DDG Lite returns a simple HTML table. Result links look like:
///   <a rel="nofollow" href="https://...">Title text</a>
/// Snippets appear in the next table cell after the link row.
fn parse_duckduckgo_lite(html: &str, max_results: usize) -> Vec<SearchResult> {
    let mut results = Vec::new();

    // Split on result link anchors. Each one starts a new result block.
    let link_marker = r#"<a rel="nofollow" href=""#;
    let parts: Vec<&str> = html.split(link_marker).collect();

    // parts[0] is the header before any results; skip it
    for part in parts.iter().skip(1) {
        if results.len() >= max_results {
            break;
        }

        // Extract URL: everything up to the next `"`
        let url = match part.find('"') {
            Some(end) => part[..end].to_string(),
            None => continue,
        };

        // Skip non-http URLs and DuckDuckGo internal links
        if !url.starts_with("http://") && !url.starts_with("https://") {
            continue;
        }
        if url.contains("duckduckgo.com") {
            continue;
        }

        // Extract title: text between `>` and `</a>`
        let title = match (part.find('>'), part.find("</a>")) {
            (Some(tag_end), Some(a_end)) if tag_end < a_end => {
                let raw = &part[tag_end + 1..a_end];
                collapse_whitespace(strip_tags(raw))
            }
            _ => continue,
        };

        if title.is_empty() {
            continue;
        }

        // Extract snippet: look for the next table cell content after this result link.
        // In DDG Lite the snippet appears in a <td class="result-snippet"> or similar td.
        let snippet = extract_snippet_after(part);

        results.push(SearchResult {
            title,
            url,
            snippet,
        });
    }

    results
}

/// Find the snippet text that follows a result link in DDG Lite HTML.
/// The snippet typically appears in the next `<td>` block after the link's row.
fn extract_snippet_after(fragment: &str) -> String {
    // Find the closing </a> first, then look for <td> content
    let after_link = match fragment.find("</a>") {
        Some(pos) => &fragment[pos + 4..],
        None => return String::new(),
    };

    // Look for content inside a <td> tag
    let td_start = after_link.find("<td");
    let text_start = after_link.find('>');

    let search_area = match (td_start, text_start) {
        (Some(td), Some(txt)) => {
            // Use whichever comes first and pick up content after its `>`
            let start = td.min(txt);
            &after_link[start..]
        }
        (Some(pos), None) | (None, Some(pos)) => &after_link[pos..],
        (None, None) => return String::new(),
    };

    // Advance past the first `>` to get the inner content
    let content_start = match search_area.find('>') {
        Some(pos) => &search_area[pos + 1..],
        None => return String::new(),
    };

    // Take up to the next `</td>` or `<tr` boundary
    let end = content_start
        .find("</td>")
        .or_else(|| content_start.find("<tr"))
        .unwrap_or(200.min(content_start.len()));

    let raw = &content_start[..end];
    let snippet = collapse_whitespace(strip_tags(raw));

    // Trim to a reasonable length for display
    if snippet.chars().count() > 200 {
        let truncated: String = snippet.chars().take(200).collect();
        format!("{}...", truncated)
    } else {
        snippet
    }
}

/// Strip HTML tags from a string slice.
fn strip_tags(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(ch),
            _ => {}
        }
    }
    result
}

/// Collapse runs of whitespace (including newlines) into single spaces and trim.
fn collapse_whitespace(s: String) -> String {
    let mut result = String::with_capacity(s.len());
    let mut prev_space = true; // start true to trim leading whitespace
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                result.push(' ');
                prev_space = true;
            }
        } else {
            result.push(ch);
            prev_space = false;
        }
    }
    // Trim trailing space
    if result.ends_with(' ') {
        result.pop();
    }
    result
}
