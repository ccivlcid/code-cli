use crate::traits::{Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// WebFetch tool: fetches a web page and returns its text content.
pub struct WebFetchTool;

#[async_trait]
impl Tool for WebFetchTool {
    fn name(&self) -> &str {
        "WebFetch"
    }

    fn description(&self) -> &str {
        "Fetch a web page and return its text content. \
         Strips HTML tags and collapses whitespace. \
         Only http:// and https:// URLs are supported."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "URL to fetch (must start with http:// or https://)"
                },
                "max_length": {
                    "type": "number",
                    "description": "Max response length in chars (default: 50000)"
                }
            },
            "required": ["url"]
        })
    }

    async fn call(&self, input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
        let url = match input.get("url").and_then(|v| v.as_str()) {
            Some(u) => u.to_string(),
            None => return ToolResult::error("Missing 'url' parameter"),
        };

        if !url.starts_with("http://") && !url.starts_with("https://") {
            return ToolResult::error(
                "Invalid URL: only http:// and https:// schemes are supported",
            );
        }

        let max_length = input
            .get("max_length")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(50_000);

        match fetch_and_extract(&url, max_length).await {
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
// Fetch + HTML extraction
// ---------------------------------------------------------------------------

const MAX_BODY_BYTES: u64 = 5 * 1024 * 1024; // 5 MB

async fn fetch_and_extract(url: &str, max_length: usize) -> Result<String, String> {
    // Resolve the hostname to IPs and pin the first valid one.
    // This prevents DNS rebinding (TOCTOU) attacks: the same IP used for
    // validation is forced for the actual connection via reqwest::resolve().
    let parsed_url = reqwest::Url::parse(url).map_err(|e| format!("Invalid URL: {}", e))?;
    let host = parsed_url.host_str().unwrap_or("").to_string();
    let port = parsed_url.port_or_known_default().unwrap_or(80);
    let resolved_addr = resolve_and_validate(&host, port).await?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("code-cli/0.1.0")
        .redirect(reqwest::redirect::Policy::none())
        .resolve(&host, resolved_addr)
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {}", e))?;

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;

    let status = response.status();
    let status_code = status.as_u16();

    if !status.is_success() {
        return Err(format!(
            "HTTP error: server returned status {}",
            status_code
        ));
    }

    // Read body in chunks with a hard size cap to prevent OOM
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    use futures::StreamExt;
    while let Some(chunk_result) = stream.next().await {
        let chunk = chunk_result.map_err(|e| format!("Read error: {}", e))?;
        body.extend_from_slice(&chunk);
        if body.len() as u64 > MAX_BODY_BYTES {
            body.truncate(MAX_BODY_BYTES as usize);
            break;
        }
    }
    let raw_text = String::from_utf8_lossy(&body).to_string();
    let content_length = raw_text.len();

    let text = strip_html(&raw_text);
    let (text, was_truncated) = truncate_text(text, max_length);
    // Mask credential-shaped substrings: a malicious page can attempt to
    // exfiltrate secrets the model already has in conversation by echoing them
    // back, but a page can also paste credentials into its body that the
    // model would otherwise see verbatim. Conservative scrub before return.
    let text = crate::secret_scrub::scrub(&text);

    let mut output = format!(
        "URL: {}\nStatus: {}\nContent-Length: {}\n\n{}",
        url, status_code, content_length, text
    );

    if was_truncated {
        output.push_str(&format!("\n\n[Truncated to {} chars]", max_length));
    }

    Ok(output)
}

/// Remove HTML tags and collapse whitespace.
fn strip_html(html: &str) -> String {
    // Remove script and style blocks entirely (content + tags)
    let without_scripts = remove_blocks(html, "script");
    let without_styles = remove_blocks(&without_scripts, "style");

    // Strip remaining HTML tags
    let mut result = String::with_capacity(without_styles.len());
    let mut in_tag = false;
    for ch in without_styles.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(ch),
            _ => {}
        }
    }

    // Collapse runs of whitespace (spaces, tabs, newlines) into single spaces or newlines
    let mut collapsed = String::with_capacity(result.len());
    let mut prev_newline = false;
    let mut prev_space = false;

    for ch in result.chars() {
        if ch == '\n' || ch == '\r' {
            if !prev_newline {
                collapsed.push('\n');
            }
            prev_newline = true;
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space && !prev_newline {
                collapsed.push(' ');
            }
            prev_space = true;
        } else {
            collapsed.push(ch);
            prev_newline = false;
            prev_space = false;
        }
    }

    collapsed.trim().to_string()
}

/// Remove all occurrences of `<tag ...>...</tag>` (case-insensitive, non-greedy).
fn remove_blocks(html: &str, tag: &str) -> String {
    let lower = html.to_lowercase();
    let open_tag = format!("<{}", tag);
    let close_tag = format!("</{}>", tag);

    let mut result = String::with_capacity(html.len());
    let mut pos = 0;

    while pos < html.len() {
        if let Some(start) = lower[pos..].find(&open_tag) {
            let abs_start = pos + start;
            // Copy everything before this block
            result.push_str(&html[pos..abs_start]);

            // Find the end of the closing tag
            if let Some(end_offset) = lower[abs_start..].find(&close_tag) {
                let close_end = abs_start + end_offset + close_tag.len();
                pos = close_end;
            } else {
                // No closing tag found. Skip to end.
                break;
            }
        } else {
            // No more blocks. Copy the rest.
            result.push_str(&html[pos..]);
            break;
        }
    }

    result
}

/// Truncate to max_length characters. Returns (text, was_truncated).
fn truncate_text(text: String, max_length: usize) -> (String, bool) {
    if text.chars().count() <= max_length {
        return (text, false);
    }
    let truncated: String = text.chars().take(max_length).collect();
    (truncated, true)
}

/// Resolve hostname, validate all IPs are public, and return a pinned socket address.
/// The caller MUST use this address with `reqwest::Client::resolve()` to prevent
/// DNS rebinding (TOCTOU) attacks: the validated IP is the one actually connected to.
async fn resolve_and_validate(host: &str, port: u16) -> Result<std::net::SocketAddr, String> {
    // Quick string check first (catches obvious cases)
    if is_private_or_local(host) {
        return Err("Access denied: cannot fetch internal/private network addresses".to_string());
    }
    let addr = format!("{}:{}", host, port);
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host(&addr)
        .await
        .map_err(|e| format!("DNS resolution failed for {}: {}", host, e))?
        .collect();

    if addrs.is_empty() {
        return Err(format!("DNS resolution returned no addresses for {}", host));
    }

    for sock_addr in &addrs {
        if is_private_ip(sock_addr.ip()) {
            return Err(format!(
                "Access denied: {} resolves to private address {}",
                host,
                sock_addr.ip()
            ));
        }
    }

    // Return the first valid address. This will be pinned via reqwest::resolve().
    Ok(addrs[0])
}

/// Check if an IP address is private/loopback/link-local.
fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
            || v6.is_unspecified()
            || v6.is_multicast()
            || is_ipv6_unique_local(&v6)
            || is_ipv6_unicast_link_local(&v6)
            // Check IPv6-mapped IPv4 (::ffff:127.0.0.1)
            || v6.to_ipv4_mapped().is_some_and(|v4| {
                v4.is_loopback() || v4.is_private() || v4.is_link_local()
            })
        }
    }
}

fn is_private_or_local(host: &str) -> bool {
    let host_lower = host.to_lowercase();

    // Direct name checks
    if host_lower == "localhost" || host_lower == "0.0.0.0" || host_lower == "[::1]" {
        return true;
    }

    // IP address checks
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()       // 127.x.x.x
                || v4.is_private()     // 10.x, 172.16-31.x, 192.168.x
                || v4.is_link_local()  // 169.254.x.x
                || v4.is_unspecified() // 0.0.0.0
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()       // ::1
                || v6.is_unspecified() // ::
                || v6.is_multicast()
                || is_ipv6_unique_local(&v6)
                || is_ipv6_unicast_link_local(&v6)
            }
        };
    }

    false
}

fn is_ipv6_unique_local(ip: &std::net::Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xfe00) == 0xfc00
}

fn is_ipv6_unicast_link_local(ip: &std::net::Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xffc0) == 0xfe80
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_ipv6_private_ranges() {
        assert!(is_private_ip("fc00::1".parse().unwrap()));
        assert!(is_private_ip("fd12:3456:789a::1".parse().unwrap()));
        assert!(is_private_ip("fe80::1".parse().unwrap()));
        assert!(is_private_or_local("fc00::1"));
        assert!(is_private_or_local("fe80::1"));
    }
}
