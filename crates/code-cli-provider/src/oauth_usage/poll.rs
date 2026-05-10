//! OAuth usage polling loop with backoff state machine.
//!
//! - Endpoint: `https://api.anthropic.com/api/oauth/usage`
//! - Beta header: `anthropic-beta: oauth-2025-04-20`
//! - Bucket mapping:
//!   - `five_hour`        => `5h`
//!   - `seven_day`        => `wk`
//!   - `seven_day_sonnet` => `sn`
//!   - `seven_day_opus`   => `op`

use std::time::Duration;

use chrono::Utc;

use super::refresh::{DEFAULT_CLIENT_ID, RefreshError, refresh_if_expired};
use super::{
    HttpClient, HttpError, HttpMethod, HttpRequest, OauthCredentials, ReqwestHttpClient,
    load_oauth_credentials,
};
use crate::types::{RateLimitBucket, RateLimitSnapshot};

pub(super) const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
pub(super) const ANTHROPIC_BETA: &str = "oauth-2025-04-20";
pub(super) const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Linear backoff for 5xx / network failures.
const BACKOFF_5XX: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(300),
];
/// Default Retry-After when 429 omits the header.
const RETRY_AFTER_DEFAULT: Duration = Duration::from_secs(300);

/// State observed by consumers of the watch channel.
#[derive(Debug, Clone)]
pub enum PollSnapshot {
    /// Task alive, no usable data yet.
    Pending,
    /// Last good snapshot (account-wide quotas).
    Active(RateLimitSnapshot),
    /// 429 / 5xx active; consumer may keep showing last-good `Active`.
    Throttled { until: std::time::Instant },
    /// 401 from `/api/oauth/usage` — render `rl:offline`.
    AuthFailed,
    /// 401 from `/v1/oauth/token` (refresh) — likely client_id rotation.
    AuthDeprecated,
    /// No credentials, or `ANTHROPIC_API_KEY` set without opt-in.
    Disabled,
}

/// Configuration for the polling loop.
#[derive(Debug, Clone)]
pub struct PollConfig {
    pub base_interval: Duration,
    pub jitter: Duration,
    pub client_id: String,
}

impl Default for PollConfig {
    fn default() -> Self {
        Self {
            base_interval: Duration::from_secs(60),
            jitter: Duration::from_secs(5),
            client_id: std::env::var("CLAUDE_CODE_OAUTH_CLIENT_ID")
                .unwrap_or_else(|_| DEFAULT_CLIENT_ID.to_string()),
        }
    }
}

/// Errors from `fetch_usage`. Mapped to backoff transitions in `run_polling`.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("http error: {0}")]
    Http(#[from] HttpError),
    #[error("auth failed (HTTP 401)")]
    Unauthorized,
    #[error("rate limited (HTTP 429); retry after {0:?}")]
    RateLimited(Duration),
    #[error("server error (HTTP {0})")]
    ServerError(u16),
    #[error("malformed payload: {0}")]
    Malformed(String),
}

/// GET the `oauth/usage` endpoint and convert to a `RateLimitSnapshot`.
pub async fn fetch_usage(
    creds: &OauthCredentials,
    http: &dyn HttpClient,
) -> Result<RateLimitSnapshot, FetchError> {
    let req = HttpRequest {
        method: HttpMethod::Get,
        url: USAGE_URL.to_string(),
        headers: vec![
            (
                "authorization".to_string(),
                format!("Bearer {}", creds.access_token),
            ),
            ("anthropic-beta".to_string(), ANTHROPIC_BETA.to_string()),
            ("accept".to_string(), "application/json".to_string()),
        ],
        body: None,
        timeout: FETCH_TIMEOUT,
    };

    let resp = http.execute(req).await?;
    match resp.status {
        200..=299 => parse_usage_payload(&resp.body),
        401 => Err(FetchError::Unauthorized),
        429 => {
            let retry_after = resp
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(Duration::from_secs)
                .unwrap_or(RETRY_AFTER_DEFAULT);
            Err(FetchError::RateLimited(retry_after))
        }
        500..=599 => Err(FetchError::ServerError(resp.status)),
        other => Err(FetchError::Malformed(format!(
            "unexpected status {}",
            other
        ))),
    }
}

fn parse_usage_payload(body: &[u8]) -> Result<RateLimitSnapshot, FetchError> {
    let json: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| FetchError::Malformed(e.to_string()))?;

    let mut buckets: Vec<RateLimitBucket> = Vec::new();
    for (api_key, short_name) in [
        ("five_hour", "5h"),
        ("seven_day", "wk"),
        ("seven_day_sonnet", "sn"),
        ("seven_day_opus", "op"),
    ] {
        if let Some(node) = json.get(api_key)
            && let Some(bucket) = build_bucket_from_node(short_name, node)
        {
            buckets.push(bucket);
        }
    }

    Ok(RateLimitSnapshot {
        provider: "anthropic".to_string(),
        buckets,
    })
}

fn build_bucket_from_node(name: &str, node: &serde_json::Value) -> Option<RateLimitBucket> {
    // Optional `utilization` (0-100ish, may exceed 100 if the API reports overshoot).
    let used_percent = node
        .get("utilization")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_f64().map(|f| f.max(0.0).round() as u64))
        })
        .map(|u| u.min(100) as u8);

    let reset_after_secs = node.get("resets_at").and_then(|v| {
        v.as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| {
                let now = Utc::now();
                let diff = dt.with_timezone(&Utc).signed_duration_since(now);
                let secs = diff.num_seconds();
                if secs < 0 { 0 } else { secs as u64 }
            })
            .or_else(|| v.as_u64())
    });

    if used_percent.is_none() && reset_after_secs.is_none() {
        return None;
    }
    Some(RateLimitBucket {
        name: name.to_string(),
        limit: None,
        remaining: None,
        used_percent,
        reset_after_secs,
    })
}

/// Run the polling loop. Caller does `tokio::spawn(run_polling(tx, cancel, cfg))`.
///
/// Owns the watch sender. On exit (cancel or terminal state), the sender is
/// dropped and downstream `Receiver::changed()` returns an error so consumers
/// can detect shutdown.
pub async fn run_polling(
    tx: tokio::sync::watch::Sender<PollSnapshot>,
    cancel: tokio_util::sync::CancellationToken,
    cfg: PollConfig,
) {
    let _ = tx.send(PollSnapshot::Pending);

    // Multi-account gating (Scenario 6).
    let api_key_set = std::env::var("ANTHROPIC_API_KEY")
        .ok()
        .filter(|v| !v.is_empty())
        .is_some();
    let opt_in = std::env::var("CODE_CLI_OAUTH_USAGE_ENABLE").as_deref() == Ok("1");
    if api_key_set && !opt_in {
        let _ = tx.send(PollSnapshot::Disabled);
        return;
    }

    let mut creds = match load_oauth_credentials() {
        Ok(c) => c,
        Err(super::LoadError::NotFound) => {
            let _ = tx.send(PollSnapshot::Disabled);
            return;
        }
        Err(e) => {
            tracing::warn!("oauth_usage: failed to load credentials: {}", e);
            let _ = tx.send(PollSnapshot::Disabled);
            return;
        }
    };

    let http = ReqwestHttpClient::new();
    let cfg = cfg.clone();

    run_polling_with_client(tx, cancel, cfg, &http, &mut creds).await
}

/// Inner loop — split out so tests can inject a fake `HttpClient` and seed
/// preloaded credentials without touching disk.
pub(crate) async fn run_polling_with_client(
    tx: tokio::sync::watch::Sender<PollSnapshot>,
    cancel: tokio_util::sync::CancellationToken,
    cfg: PollConfig,
    http: &dyn HttpClient,
    creds: &mut OauthCredentials,
) {
    let mut backoff_idx: usize = 0;
    let mut next_delay = Duration::from_millis(0); // immediate first poll

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep(next_delay) => {}
        }

        match refresh_if_expired(creds, http).await {
            Ok(_) => {}
            Err(RefreshError::Rejected(401, _)) => {
                let _ = tx.send(PollSnapshot::AuthDeprecated);
                return;
            }
            Err(e) => {
                tracing::warn!("oauth_usage: refresh failed: {}", e);
                next_delay = step_5xx_backoff(&mut backoff_idx);
                continue;
            }
        }

        match fetch_usage(creds, http).await {
            Ok(snap) => {
                let _ = tx.send(PollSnapshot::Active(snap));
                backoff_idx = 0;
                next_delay = cfg.base_interval + cfg.jitter;
            }
            Err(FetchError::Unauthorized) => {
                let _ = tx.send(PollSnapshot::AuthFailed);
                return;
            }
            Err(FetchError::RateLimited(retry_after)) => {
                let until = std::time::Instant::now() + retry_after;
                let _ = tx.send(PollSnapshot::Throttled { until });
                next_delay = retry_after;
                // Reset 5xx backoff so a *subsequent* 5xx starts at index 0.
                backoff_idx = 0;
            }
            Err(FetchError::ServerError(_)) | Err(FetchError::Http(_)) => {
                next_delay = step_5xx_backoff(&mut backoff_idx);
            }
            Err(FetchError::Malformed(msg)) => {
                tracing::warn!("oauth_usage: malformed payload: {}", msg);
                next_delay = step_5xx_backoff(&mut backoff_idx);
            }
        }
    }
}

fn step_5xx_backoff(idx: &mut usize) -> Duration {
    let d = BACKOFF_5XX[(*idx).min(BACKOFF_5XX.len() - 1)];
    if *idx + 1 < BACKOFF_5XX.len() {
        *idx += 1;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{FakeHttpClient, ScriptedResponse};
    use super::*;

    fn make_creds(secs_until_expiry: i64) -> OauthCredentials {
        OauthCredentials {
            access_token: "test-access".to_string(),
            refresh_token: "test-refresh".to_string(),
            expires_at: chrono::Utc::now() + chrono::Duration::seconds(secs_until_expiry),
        }
    }

    #[tokio::test]
    async fn parses_complete_payload() {
        let now = chrono::Utc::now();
        let in2h = (now + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(
            r#"{{
                "five_hour":          {{ "utilization": 12, "resets_at": "{in2h}" }},
                "seven_day":          {{ "utilization": 33, "resets_at": "{in2h}" }},
                "seven_day_sonnet":   {{ "utilization":  4, "resets_at": "{in2h}" }},
                "seven_day_opus":     {{ "utilization":  7, "resets_at": "{in2h}" }}
            }}"#
        );
        let snap = parse_usage_payload(body.as_bytes()).unwrap();
        assert_eq!(snap.provider, "anthropic");
        assert_eq!(snap.buckets.len(), 4);
        let names: Vec<&str> = snap.buckets.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, vec!["5h", "wk", "sn", "op"]);
        for b in &snap.buckets {
            assert!(b.used_percent.is_some());
            assert!(b.reset_after_secs.is_some());
        }
    }

    #[tokio::test]
    async fn tolerates_missing_seven_day_opus() {
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(
            r#"{{
                "five_hour":         {{ "utilization": 12, "resets_at": "{in2h}" }},
                "seven_day":         {{ "utilization": 33, "resets_at": "{in2h}" }},
                "seven_day_sonnet":  {{ "utilization":  4, "resets_at": "{in2h}" }}
            }}"#
        );
        let snap = parse_usage_payload(body.as_bytes()).unwrap();
        assert_eq!(snap.buckets.len(), 3);
        assert!(snap.buckets.iter().all(|b| b.name != "op"));
    }

    #[tokio::test]
    async fn tolerates_missing_extra_usage() {
        // No `extra_usage` field. Verifies parser doesn't choke on it.
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(
            r#"{{
                "five_hour": {{ "utilization": 1, "resets_at": "{in2h}" }}
            }}"#
        );
        let snap = parse_usage_payload(body.as_bytes()).unwrap();
        assert_eq!(snap.buckets.len(), 1);
    }

    #[tokio::test]
    async fn clamps_utilization_above_100() {
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(
            r#"{{
                "five_hour": {{ "utilization": 137, "resets_at": "{in2h}" }}
            }}"#
        );
        let snap = parse_usage_payload(body.as_bytes()).unwrap();
        assert_eq!(snap.buckets[0].used_percent, Some(100));
    }

    #[tokio::test]
    async fn computes_reset_after_secs_from_iso8601() {
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(
            r#"{{
                "five_hour": {{ "utilization": 5, "resets_at": "{in2h}" }}
            }}"#
        );
        let snap = parse_usage_payload(body.as_bytes()).unwrap();
        let secs = snap.buckets[0].reset_after_secs.unwrap();
        assert!(
            (7000..=7300).contains(&secs),
            "expected ~7200s, got {}",
            secs
        );
    }

    #[tokio::test]
    async fn fetch_usage_calls_correct_url_and_headers() {
        let fake = FakeHttpClient::new();
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let body = format!(r#"{{ "five_hour": {{ "utilization": 1, "resets_at": "{in2h}" }} }}"#);
        fake.enqueue(ScriptedResponse {
            status: 200,
            headers: vec![],
            body: body.into_bytes(),
        });

        let creds = make_creds(7200);
        let _snap = fetch_usage(&creds, &fake).await.unwrap();

        let recorded = fake.recorded();
        assert_eq!(recorded.len(), 1);
        let r = &recorded[0];
        assert_eq!(r.url, "https://api.anthropic.com/api/oauth/usage");
        assert_eq!(r.method, HttpMethod::Get);
        let auth = r
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| v.as_str())
            .unwrap();
        assert_eq!(auth, "Bearer test-access");
        let beta = r
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("anthropic-beta"))
            .map(|(_, v)| v.as_str())
            .unwrap();
        assert_eq!(beta, "oauth-2025-04-20");
    }

    #[tokio::test]
    async fn fetch_usage_401_returns_unauthorized() {
        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 401,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let creds = make_creds(7200);
        let err = fetch_usage(&creds, &fake).await.unwrap_err();
        assert!(matches!(err, FetchError::Unauthorized));
    }

    #[tokio::test]
    async fn fetch_usage_429_returns_retry_after() {
        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 429,
            headers: vec![("retry-after".to_string(), "600".to_string())],
            body: b"{}".to_vec(),
        });
        let creds = make_creds(7200);
        let err = fetch_usage(&creds, &fake).await.unwrap_err();
        match err {
            FetchError::RateLimited(d) => assert_eq!(d, Duration::from_secs(600)),
            other => panic!("expected RateLimited, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn fetch_usage_429_without_header_uses_default() {
        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 429,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let creds = make_creds(7200);
        let err = fetch_usage(&creds, &fake).await.unwrap_err();
        match err {
            FetchError::RateLimited(d) => assert_eq!(d, RETRY_AFTER_DEFAULT),
            other => panic!("expected RateLimited, got {:?}", other),
        }
    }

    #[test]
    fn step_5xx_linear_backoff() {
        let mut idx = 0;
        let a = step_5xx_backoff(&mut idx);
        let b = step_5xx_backoff(&mut idx);
        let c = step_5xx_backoff(&mut idx);
        let d = step_5xx_backoff(&mut idx);
        assert_eq!(a, Duration::from_secs(30));
        assert_eq!(b, Duration::from_secs(60));
        assert_eq!(c, Duration::from_secs(300));
        assert_eq!(d, Duration::from_secs(300)); // capped
    }

    /// Polling skipped when ANTHROPIC_API_KEY set without opt-in.
    #[tokio::test]
    async fn polling_skipped_when_anthropic_api_key_set() {
        let prev_key = std::env::var("ANTHROPIC_API_KEY").ok();
        let prev_opt = std::env::var("CODE_CLI_OAUTH_USAGE_ENABLE").ok();
        // SAFETY: test-only env mutation.
        unsafe {
            std::env::set_var("ANTHROPIC_API_KEY", "sk-test");
            std::env::remove_var("CODE_CLI_OAUTH_USAGE_ENABLE");
        }

        let (tx, mut rx) = tokio::sync::watch::channel(PollSnapshot::Pending);
        let cancel = tokio_util::sync::CancellationToken::new();
        let cfg = PollConfig::default();
        let task = tokio::spawn(async move {
            run_polling(tx, cancel, cfg).await;
        });
        // Wait briefly for Disabled to propagate.
        tokio::time::sleep(Duration::from_millis(100)).await;

        let _ = rx.changed().await; // change to Disabled
        let v = rx.borrow().clone();
        assert!(matches!(v, PollSnapshot::Disabled), "got {:?}", v);

        task.await.unwrap();

        unsafe {
            match prev_key {
                Some(v) => std::env::set_var("ANTHROPIC_API_KEY", v),
                None => std::env::remove_var("ANTHROPIC_API_KEY"),
            }
            match prev_opt {
                Some(v) => std::env::set_var("CODE_CLI_OAUTH_USAGE_ENABLE", v),
                None => std::env::remove_var("CODE_CLI_OAUTH_USAGE_ENABLE"),
            }
        }
    }

    /// `success_after_429_resets_backoff`: after 429 -> 200, the next sleep
    /// duration is base_interval (60s), NOT a previously-incremented 5xx backoff.
    ///
    /// Only 3 responses are scripted (200, 429, 200). After the 3rd is consumed
    /// we verify timing of when the 4th request would fire, without scripting a
    /// 4th response and without blocking on `rx.changed()` (which would hang
    /// because 5xx does not update `tx`).
    #[tokio::test(start_paused = true)]
    async fn success_after_429_resets_backoff() {
        use std::sync::Arc;

        // We need the fake accessible both inside the spawned task and in this
        // test body. Wrap it in Arc so we can hold a reference after moving it
        // into the closure.
        let fake = Arc::new(FakeHttpClient::new());

        // Script only 3 responses (LIFO via insert(0) → enqueue in reverse order):
        // 3rd call: 200 ok — resets backoff_idx to 0, sets next_delay = 60s
        let in2h = (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339();
        let ok_body =
            format!(r#"{{ "five_hour": {{ "utilization": 1, "resets_at": "{in2h}" }} }}"#);
        fake.enqueue(ScriptedResponse {
            status: 200,
            headers: vec![],
            body: ok_body.into_bytes(),
        });
        // 2nd call: 429 retry-after 600 — sets next_delay = 600s, resets backoff_idx to 0
        fake.enqueue(ScriptedResponse {
            status: 429,
            headers: vec![("retry-after".to_string(), "600".to_string())],
            body: b"{}".to_vec(),
        });
        // 1st call: 200 ok — sets next_delay = 60s (base_interval)
        let ok_body2 =
            format!(r#"{{ "five_hour": {{ "utilization": 1, "resets_at": "{in2h}" }} }}"#);
        fake.enqueue(ScriptedResponse {
            status: 200,
            headers: vec![],
            body: ok_body2.into_bytes(),
        });

        let (tx, mut rx) = tokio::sync::watch::channel(PollSnapshot::Pending);
        let cancel = tokio_util::sync::CancellationToken::new();
        let mut creds = make_creds(7200);
        let cfg = PollConfig {
            base_interval: Duration::from_secs(60),
            jitter: Duration::from_secs(0),
            client_id: "test".to_string(),
        };

        let fake_task = fake.clone();
        let cancel_for_task = cancel.clone();
        let handle = tokio::spawn(async move {
            run_polling_with_client(tx, cancel_for_task, cfg, fake_task.as_ref(), &mut creds).await;
        });

        // ── Call 1: immediate 200 ──────────────────────────────────────────────
        // Loop fires immediately (next_delay = 0ms initially).
        let _ = rx.changed().await; // Active(_) from 1st 200
        assert_eq!(fake.recorded().len(), 1, "expected 1 call after first 200");

        // ── Call 2: advance past base_interval → 429 ─────────────────────────
        // After 1st 200 the loop sets next_delay = 60s. Advance past it.
        tokio::time::advance(Duration::from_secs(61)).await;
        let _ = rx.changed().await; // Throttled{..} from 429
        assert_eq!(fake.recorded().len(), 2, "expected 2 calls after 429");

        // ── Call 3: advance past 429 retry-after (600s) → 200 ────────────────
        // The 429 set next_delay = 600s AND reset backoff_idx = 0.
        tokio::time::advance(Duration::from_secs(601)).await;
        let _ = rx.changed().await; // Active(_) from 3rd 200
        assert_eq!(
            fake.recorded().len(),
            3,
            "expected 3 calls after second 200"
        );

        // Queue is now empty — all scripted responses consumed.
        assert_eq!(fake.pending(), 0, "all scripted responses must be consumed");

        // ── Key assertion: backoff_idx was reset to 0 by the 429, so after ───
        // the 3rd call (200 success) the loop sets next_delay = base_interval
        // = 60s (NOT 90s or 30s or any residual 5xx backoff value).
        //
        // Verify: 59s elapsed → no new request fired yet.
        tokio::time::advance(Duration::from_secs(59)).await;
        // Yield to let the task run if it's going to.
        tokio::task::yield_now().await;
        assert_eq!(
            fake.recorded().len(),
            3,
            "4th request must NOT fire before base_interval (60s) elapses"
        );

        // Verify: 2s more (total 61s past the 3rd call) → 4th request fires.
        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        assert_eq!(
            fake.recorded().len(),
            4,
            "4th request must fire after base_interval (60s) — confirming backoff reset"
        );

        cancel.cancel();
        handle.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn auth_failed_terminates_loop() {
        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 401,
            headers: vec![],
            body: b"{}".to_vec(),
        });

        let (tx, mut rx) = tokio::sync::watch::channel(PollSnapshot::Pending);
        let cancel = tokio_util::sync::CancellationToken::new();
        let mut creds = make_creds(7200);
        let cfg = PollConfig {
            base_interval: Duration::from_secs(60),
            jitter: Duration::from_secs(0),
            client_id: "test".to_string(),
        };

        let handle = tokio::spawn(async move {
            run_polling_with_client(tx, cancel, cfg, &fake, &mut creds).await;
        });

        let _ = rx.changed().await; // expect AuthFailed
        let v = rx.borrow().clone();
        assert!(matches!(v, PollSnapshot::AuthFailed), "got {:?}", v);

        handle.await.unwrap();
    }
}
