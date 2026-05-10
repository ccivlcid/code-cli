//! Anthropic OAuth quota polling module.
//!
//! This module polls Anthropic's OAuth-only `/api/oauth/usage` endpoint to produce
//! [`RateLimitSnapshot`](crate::types::RateLimitSnapshot)s with four named buckets:
//! `5h` (5-hour rolling window), `wk` (weekly), `sn` (Sonnet per-minute), and
//! `op` (Opus per-minute). Polling is **Anthropic-OAuth-specific**: this module does
//! not support OpenAI, Gemini, or other providers' rate-limit endpoints.
//!
//! Token refresh is performed against `https://platform.claude.com/v1/oauth/token`
//! whenever the stored access token is within 60 seconds of expiry.
//!
//! # Architecture
//!
//! - `HttpClient` trait abstracts HTTP I/O so tests can inject scripted responses
//!   without `wiremock`/`mockito`.
//! - `ReqwestHttpClient` is the production implementation wrapping `reqwest::Client`.
//! - `refresh::refresh_if_expired` handles token refresh with a 60s safety margin.
//! - `poll::run_polling` runs the polling loop with backoff, throttling, and
//!   `PollSnapshot` state transitions.
//!
//! # Security invariants
//!
//! - **Token redaction**: access tokens and refresh tokens never appear in `Display`
//!   or `Debug` output. `OauthCredentials` implements `Debug` manually to emit
//!   `[redacted]` for both fields. The `debug_display_does_not_leak_access_token`
//!   test in this module enforces this at the unit-test level.
//! - **Atomic credential writeback**: token refresh calls
//!   `code-cli-core::auth::save_oauth_credentials`, which reads the existing file inside
//!   a `CredentialsLock` guard and writes via temp-file + atomic rename. This prevents
//!   partial writes from corrupting `.credentials.json`.
//! - **File-lock scope**: the `CredentialsLock` prevents two code-cli processes
//!   from racing each other on `.credentials.json`. It does **not** prevent Claude
//!   Code itself from overwriting a refreshed token concurrently; that residual risk
//!   is acknowledged and mitigated by reading credentials inside the lock on every
//!   refresh cycle.
//! - **401 on usage endpoint**: terminates polling with `PollSnapshot::AuthFailed`.
//!   The TUI displays `rl:auth-failed` and the polling task exits cleanly.
//! - **401 on token refresh**: terminates polling with `PollSnapshot::AuthDeprecated`.
//!   This signals that the OAuth `client_id` may have been rotated; users can set
//!   `CLAUDE_CODE_OAUTH_CLIENT_ID` to override the default client ID.
//!
//! # Provider scope
//!
//! This module is **Anthropic-OAuth-specific**. It activates only when:
//!
//! 1. A valid OAuth credentials file exists at
//!    `${CLAUDE_CONFIG_DIR:-~/.claude}/.credentials.json`, **and**
//! 2. The active provider is Anthropic.
//!
//! When `ANTHROPIC_API_KEY` is set in the environment (indicating API-key-only
//! usage or a different account), polling is automatically disabled unless the user
//! explicitly sets `CODE_CLI_OAUTH_USAGE_ENABLE=1` (multi-account opt-in gate,
//! Scenario 6 of the implementation plan). API-key-only users will see
//! `rl:pending` in the status bar indefinitely; this is by design.
//!
//! # Polling cadence
//!
//! The polling interval defaults to **60 seconds** with ±5 s jitter to avoid
//! thundering-herd behaviour when multiple windows start simultaneously. The
//! interval can be overridden with the `CODE_CLI_OAUTH_USAGE_POLL_SECS` environment
//! variable (clamped to `[30, 600]`).
//!
//! Backoff on transient errors:
//!
//! - 5xx responses: linear back-off at 30 s → 60 s → 300 s.
//! - 429 responses: respects the `Retry-After` header if present, otherwise 60 s.
//! - Network errors: treated as transient; same 30/60/300 s ladder.
//!
//! # Crate-boundary note
//!
//! Step 0 of the plan placed `OauthCredentials`/`LoadError`/`load_oauth_credentials`/
//! `save_oauth_credentials` in `code-cli-core::auth`. However, `code-cli-core` already depends
//! on `code-cli-provider` (for `LlmProvider`, `RateLimitSnapshot`, etc.), so adding a
//! `code-cli-provider -> code-cli-core` dep would form a cycle. To preserve Step 0 untouched
//! while keeping Step 1 cycle-free, this module owns its own structurally-compatible
//! `OauthCredentials` and a thin `load_oauth_credentials` reader. The `code-cli-tui`
//! wiring (Step 2) will be responsible for converting between the two shapes when
//! both crates need to read the same on-disk file.

use std::time::Duration;

mod poll;
mod refresh;

pub use poll::{FetchError, PollConfig, PollSnapshot, fetch_usage, run_polling};
pub use refresh::{RefreshError, refresh_if_expired};

/// OAuth credentials needed to poll the usage endpoint.
///
/// Mirrors `code-cli-core::auth::OauthCredentials` structurally. See the module-level
/// note about the dep cycle for why this exists separately. `Debug` is implemented
/// manually to redact tokens.
#[derive(Clone)]
pub struct OauthCredentials {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl std::fmt::Debug for OauthCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OauthCredentials")
            .field("access_token", &"[redacted]")
            .field("refresh_token", &"[redacted]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Errors from `load_oauth_credentials`.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("OAuth credentials file not found")]
    NotFound,
    #[error("malformed credentials: {0}")]
    Malformed(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Read OAuth credentials from `${CLAUDE_CONFIG_DIR:-~/.claude}/.credentials.json`.
///
/// Supports both nested `{ "claudeAiOauth": {...} }` and flat shapes. `expiresAt`
/// can be either a unix-millis integer or an ISO 8601 string.
pub fn load_oauth_credentials() -> Result<OauthCredentials, LoadError> {
    let path = credentials_path().ok_or(LoadError::NotFound)?;
    let content = std::fs::read_to_string(&path)?;
    parse_credentials_json(&content)
}

/// Persist refreshed credentials. The polling task does not currently call this;
/// when Step 2 wires the TUI side it can choose to delegate to `code-cli-core::auth`'s
/// fully-locked `save_oauth_credentials` path. This thin local writer is provided
/// for symmetry but performs a non-locked rewrite — callers that need atomicity
/// must use the `code-cli-core` variant.
pub fn save_oauth_credentials(creds: &OauthCredentials) -> Result<(), std::io::Error> {
    let path = resolve_credentials_write_path()?;
    if let Some(parent) = path.parent()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)?;
    }
    let merged = build_merged_credentials_json(&path, creds)?;
    let tmp_path = path.with_extension("json.tmp");
    write_temp_then_rename(&tmp_path, &path, &merged)?;
    Ok(())
}

fn credentials_path() -> Option<std::path::PathBuf> {
    if let Ok(config_dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        let path = std::path::PathBuf::from(config_dir).join(".credentials.json");
        if path.exists() {
            return Some(path);
        }
    }
    let home = home_dir()?;
    let path = home.join(".claude").join(".credentials.json");
    if path.exists() { Some(path) } else { None }
}

fn resolve_credentials_write_path() -> std::io::Result<std::path::PathBuf> {
    if let Ok(config_dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        return Ok(std::path::PathBuf::from(config_dir).join(".credentials.json"));
    }
    let home = home_dir().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "home directory not available")
    })?;
    Ok(home.join(".claude").join(".credentials.json"))
}

fn home_dir() -> Option<std::path::PathBuf> {
    // Avoid a `dirs` dep — fall back to env vars.
    if let Ok(h) = std::env::var("HOME")
        && !h.is_empty()
    {
        return Some(std::path::PathBuf::from(h));
    }
    if let Ok(h) = std::env::var("USERPROFILE")
        && !h.is_empty()
    {
        return Some(std::path::PathBuf::from(h));
    }
    None
}

fn parse_credentials_json(s: &str) -> Result<OauthCredentials, LoadError> {
    let json: serde_json::Value =
        serde_json::from_str(s).map_err(|e| LoadError::Malformed(e.to_string()))?;
    let block: &serde_json::Value = json.get("claudeAiOauth").unwrap_or(&json);

    let access_token = block
        .get("accessToken")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| LoadError::Malformed("missing accessToken".to_string()))?
        .to_string();

    let refresh_token = block
        .get("refreshToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let expires_at = parse_expires_at(block.get("expiresAt"))?;

    Ok(OauthCredentials {
        access_token,
        refresh_token,
        expires_at,
    })
}

fn parse_expires_at(
    v: Option<&serde_json::Value>,
) -> Result<chrono::DateTime<chrono::Utc>, LoadError> {
    let v = v.ok_or_else(|| LoadError::Malformed("missing expiresAt".to_string()))?;

    if let Some(ms) = v.as_i64() {
        return chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
            .ok_or_else(|| LoadError::Malformed(format!("expiresAt out of range: {}", ms)));
    }
    if let Some(s) = v.as_str() {
        if let Ok(ms) = s.parse::<i64>() {
            return chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
                .ok_or_else(|| LoadError::Malformed(format!("expiresAt out of range: {}", ms)));
        }
        return chrono::DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .map_err(|e| LoadError::Malformed(format!("expiresAt parse error: {}", e)));
    }

    Err(LoadError::Malformed(
        "expiresAt must be unix-ms integer or ISO 8601 string".to_string(),
    ))
}

fn build_merged_credentials_json(
    path: &std::path::Path,
    creds: &OauthCredentials,
) -> std::io::Result<Vec<u8>> {
    let mut root: serde_json::Value = match std::fs::read_to_string(path) {
        Ok(content) if !content.trim().is_empty() => serde_json::from_str(&content)
            .unwrap_or_else(|_| serde_json::Value::Object(serde_json::Map::new())),
        _ => serde_json::Value::Object(serde_json::Map::new()),
    };
    if !root.is_object() {
        root = serde_json::Value::Object(serde_json::Map::new());
    }

    let oauth_obj = serde_json::json!({
        "accessToken": creds.access_token,
        "refreshToken": creds.refresh_token,
        "expiresAt": creds.expires_at.timestamp_millis(),
    });

    if let Some(map) = root.as_object_mut() {
        map.insert("claudeAiOauth".to_string(), oauth_obj);
    }

    serde_json::to_vec_pretty(&root).map_err(std::io::Error::other)
}

fn write_temp_then_rename(
    tmp_path: &std::path::Path,
    final_path: &std::path::Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;

    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut f = opts.open(tmp_path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);

    std::fs::rename(tmp_path, final_path)?;
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// HTTP client trait + production reqwest impl
// ────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Look up a header value (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("network error: {0}")]
    Network(String),
    #[error("timeout after {0:?}")]
    Timeout(Duration),
    #[error("invalid url: {0}")]
    InvalidUrl(String),
}

#[async_trait::async_trait]
pub trait HttpClient: Send + Sync {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, HttpError>;
}

/// Production implementation that wraps `reqwest::Client`.
pub struct ReqwestHttpClient {
    inner: reqwest::Client,
}

impl ReqwestHttpClient {
    pub fn new() -> Self {
        Self {
            inner: reqwest::Client::new(),
        }
    }
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl HttpClient for ReqwestHttpClient {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
        let mut builder = match request.method {
            HttpMethod::Get => self.inner.get(&request.url),
            HttpMethod::Post => self.inner.post(&request.url),
        };
        builder = builder.timeout(request.timeout);

        for (k, v) in &request.headers {
            builder = builder.header(k.as_str(), v.as_str());
        }

        if let Some(body) = request.body {
            builder = builder.body(body);
        }

        let resp = builder.send().await.map_err(|e| {
            if e.is_timeout() {
                HttpError::Timeout(request.timeout)
            } else if e.is_builder() {
                HttpError::InvalidUrl(e.to_string())
            } else {
                HttpError::Network(e.to_string())
            }
        })?;

        let status = resp.status().as_u16();
        let headers: Vec<(String, String)> = resp
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|val| (k.as_str().to_string(), val.to_string()))
            })
            .collect();
        let body = resp
            .bytes()
            .await
            .map_err(|e| HttpError::Network(e.to_string()))?
            .to_vec();

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Tests
// ────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(dead_code)]
pub(crate) mod test_support {
    //! Shared test scaffolding: a `FakeHttpClient` that scripts canned responses.

    use super::*;
    use std::sync::Mutex;

    /// A scripted response returned for the next call (or matching call).
    pub struct ScriptedResponse {
        pub status: u16,
        pub headers: Vec<(String, String)>,
        pub body: Vec<u8>,
    }

    /// Recorded request observed by the fake client.
    #[derive(Debug, Clone)]
    pub struct RecordedRequest {
        pub method: HttpMethod,
        pub url: String,
        pub headers: Vec<(String, String)>,
        pub body: Option<Vec<u8>>,
    }

    pub struct FakeHttpClient {
        // LIFO queue of scripted responses.
        script: Mutex<Vec<Result<ScriptedResponse, HttpError>>>,
        recorded: Mutex<Vec<RecordedRequest>>,
    }

    impl FakeHttpClient {
        pub fn new() -> Self {
            Self {
                script: Mutex::new(Vec::new()),
                recorded: Mutex::new(Vec::new()),
            }
        }

        pub fn enqueue(&self, response: ScriptedResponse) {
            self.script.lock().unwrap().insert(0, Ok(response));
        }

        pub fn enqueue_error(&self, err: HttpError) {
            self.script.lock().unwrap().insert(0, Err(err));
        }

        pub fn recorded(&self) -> Vec<RecordedRequest> {
            self.recorded.lock().unwrap().clone()
        }

        pub fn pending(&self) -> usize {
            self.script.lock().unwrap().len()
        }
    }

    #[async_trait::async_trait]
    impl HttpClient for FakeHttpClient {
        async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
            self.recorded.lock().unwrap().push(RecordedRequest {
                method: request.method,
                url: request.url.clone(),
                headers: request.headers.clone(),
                body: request.body.clone(),
            });

            let next = self.script.lock().unwrap().pop();
            match next {
                Some(Ok(s)) => Ok(HttpResponse {
                    status: s.status,
                    headers: s.headers,
                    body: s.body,
                }),
                Some(Err(e)) => Err(e),
                None => Err(HttpError::Network(
                    "FakeHttpClient: no scripted response".into(),
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_display_does_not_leak_access_token() {
        let creds = OauthCredentials {
            access_token: "SECRET-TOKEN-9876".to_string(),
            refresh_token: "REFRESH-TOKEN-5432".to_string(),
            expires_at: chrono::DateTime::<chrono::Utc>::from_timestamp_millis(1751328000000)
                .unwrap(),
        };
        let s = format!("{:?}", creds);
        assert!(
            !s.contains("SECRET-TOKEN-9876"),
            "Debug must not leak access_token; got: {}",
            s
        );
        assert!(
            !s.contains("REFRESH-TOKEN-5432"),
            "Debug must not leak refresh_token; got: {}",
            s
        );
        assert!(s.contains("[redacted]"));
    }
}
