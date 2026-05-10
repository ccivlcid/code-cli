//! Token refresh against `https://platform.claude.com/v1/oauth/token`.
//!
//! See plan Pre-mortem Scenarios 4 (clock skew), 5 (client_id rotation).

use std::time::Duration;

use chrono::Utc;

use super::{HttpClient, HttpError, HttpMethod, HttpRequest, OauthCredentials};

pub(super) const REFRESH_URL: &str = "https://platform.claude.com/v1/oauth/token";
pub(super) const DEFAULT_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
pub(super) const REFRESH_TIMEOUT: Duration = Duration::from_secs(10);
/// Refresh when remaining lifetime falls below this margin (clock-skew safety).
pub(super) const SAFETY_MARGIN: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum RefreshError {
    #[error("http error: {0}")]
    Http(#[from] HttpError),
    #[error("refresh rejected (HTTP {0}): {1}")]
    Rejected(u16, String),
    #[error("malformed response: {0}")]
    Malformed(String),
    #[error("save error: {0}")]
    Save(String),
}

/// Refresh the access token if `expires_at - SAFETY_MARGIN <= now`.
///
/// Returns `Ok(true)` if a refresh occurred (caller may want to persist),
/// `Ok(false)` if the existing token is still good.
pub async fn refresh_if_expired(
    creds: &mut OauthCredentials,
    http: &dyn HttpClient,
) -> Result<bool, RefreshError> {
    if !needs_refresh(creds) {
        return Ok(false);
    }
    do_refresh(creds, http).await?;
    Ok(true)
}

fn needs_refresh(creds: &OauthCredentials) -> bool {
    let now = Utc::now();
    let margin = chrono::Duration::from_std(SAFETY_MARGIN).unwrap_or(chrono::Duration::seconds(60));
    creds.expires_at - margin <= now
}

async fn do_refresh(
    creds: &mut OauthCredentials,
    http: &dyn HttpClient,
) -> Result<(), RefreshError> {
    let client_id = read_client_id();
    let body = build_refresh_body(&creds.refresh_token, &client_id);
    let req = HttpRequest {
        method: HttpMethod::Post,
        url: REFRESH_URL.to_string(),
        headers: vec![
            (
                "content-type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            ),
            ("accept".to_string(), "application/json".to_string()),
        ],
        body: Some(body.into_bytes()),
        timeout: REFRESH_TIMEOUT,
    };

    let resp = http.execute(req).await?;
    if resp.status == 401 {
        let text = String::from_utf8_lossy(&resp.body).to_string();
        return Err(RefreshError::Rejected(401, text));
    }
    if !(200..300).contains(&resp.status) {
        let text = String::from_utf8_lossy(&resp.body).to_string();
        return Err(RefreshError::Rejected(resp.status, text));
    }

    let parsed = parse_refresh_response(&resp.body, &creds.refresh_token)?;
    creds.access_token = parsed.access_token;
    creds.refresh_token = parsed.refresh_token;
    creds.expires_at = parsed.expires_at;
    Ok(())
}

pub(super) fn read_client_id() -> String {
    std::env::var("CLAUDE_CODE_OAUTH_CLIENT_ID").unwrap_or_else(|_| DEFAULT_CLIENT_ID.to_string())
}

/// Build the form-urlencoded body for the refresh-token request.
///
/// Format: `grant_type=refresh_token&refresh_token=<rt>&client_id=<id>`.
/// Each value is percent-encoded; for the alphanumeric+dash+underscore values
/// we use here, this is typically a no-op.
pub(super) fn build_refresh_body(refresh_token: &str, client_id: &str) -> String {
    format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        form_urlencode(refresh_token),
        form_urlencode(client_id),
    )
}

/// Minimal `application/x-www-form-urlencoded` value encoder.
///
/// Encodes everything that isn't unreserved (`A-Z a-z 0-9 - _ . ~`) as
/// `%XX`. Spaces are encoded as `+` per the form-encoded variant.
fn form_urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[derive(Debug)]
pub(super) struct RefreshedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

/// Parse a successful refresh response.
///
/// Accepts either of:
/// - `{ "access_token": "...", "refresh_token": "...", "expires_in": 28800 }`
/// - `{ "access_token": "...", "expires_at": <unix-ms or ISO 8601> }`
///
/// If `refresh_token` is omitted, `existing_refresh` is preserved.
pub(super) fn parse_refresh_response(
    body: &[u8],
    existing_refresh: &str,
) -> Result<RefreshedTokens, RefreshError> {
    let json: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| RefreshError::Malformed(e.to_string()))?;

    let access_token = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RefreshError::Malformed("missing access_token".to_string()))?
        .to_string();

    let refresh_token = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| existing_refresh.to_string());

    let expires_at = if let Some(secs) = json.get("expires_in").and_then(|v| v.as_i64()) {
        chrono::Utc::now() + chrono::Duration::seconds(secs)
    } else if let Some(v) = json.get("expires_at") {
        parse_expires_at_value(v)?
    } else {
        return Err(RefreshError::Malformed(
            "missing both expires_in and expires_at".to_string(),
        ));
    };

    Ok(RefreshedTokens {
        access_token,
        refresh_token,
        expires_at,
    })
}

fn parse_expires_at_value(
    v: &serde_json::Value,
) -> Result<chrono::DateTime<chrono::Utc>, RefreshError> {
    if let Some(ms) = v.as_i64() {
        return chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
            .ok_or_else(|| RefreshError::Malformed(format!("expires_at out of range: {}", ms)));
    }
    if let Some(s) = v.as_str() {
        if let Ok(ms) = s.parse::<i64>() {
            return chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms).ok_or_else(|| {
                RefreshError::Malformed(format!("expires_at out of range: {}", ms))
            });
        }
        return chrono::DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .map_err(|e| RefreshError::Malformed(format!("expires_at parse error: {}", e)));
    }
    Err(RefreshError::Malformed(
        "expires_at must be unix-ms integer or ISO 8601 string".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{FakeHttpClient, ScriptedResponse};
    use super::*;

    fn make_creds(expires_at_secs_from_now: i64) -> OauthCredentials {
        let expires_at = chrono::Utc::now() + chrono::Duration::seconds(expires_at_secs_from_now);
        OauthCredentials {
            access_token: "old-access".to_string(),
            refresh_token: "old-refresh".to_string(),
            expires_at,
        }
    }

    #[test]
    fn refresh_request_body_is_form_urlencoded() {
        let body = build_refresh_body("rt-xyz", "client-abc");
        assert_eq!(
            body,
            "grant_type=refresh_token&refresh_token=rt-xyz&client_id=client-abc"
        );
    }

    #[test]
    fn refresh_uses_env_client_id_when_set() {
        let prev = std::env::var("CLAUDE_CODE_OAUTH_CLIENT_ID").ok();
        // SAFETY: test-only env mutation. Restored below.
        unsafe {
            std::env::set_var("CLAUDE_CODE_OAUTH_CLIENT_ID", "foo");
        }
        let id = read_client_id();
        let body = build_refresh_body("rt", &id);
        assert!(body.contains("client_id=foo"), "body = {}", body);
        unsafe {
            match prev {
                Some(v) => std::env::set_var("CLAUDE_CODE_OAUTH_CLIENT_ID", v),
                None => std::env::remove_var("CLAUDE_CODE_OAUTH_CLIENT_ID"),
            }
        }
    }

    #[test]
    fn refresh_response_with_rotated_refresh_token() {
        let body =
            br#"{"access_token":"new-access","refresh_token":"new-refresh","expires_in":3600}"#;
        let parsed = parse_refresh_response(body, "old-refresh").unwrap();
        assert_eq!(parsed.access_token, "new-access");
        assert_eq!(parsed.refresh_token, "new-refresh");
    }

    #[test]
    fn refresh_response_without_refresh_token_keeps_old() {
        let body = br#"{"access_token":"new-access","expires_in":3600}"#;
        let parsed = parse_refresh_response(body, "old-refresh").unwrap();
        assert_eq!(parsed.access_token, "new-access");
        assert_eq!(parsed.refresh_token, "old-refresh");
    }

    #[test]
    fn refresh_computes_expires_at_from_expires_in() {
        let body = br#"{"access_token":"new","expires_in":600}"#;
        let before = chrono::Utc::now();
        let parsed = parse_refresh_response(body, "rt").unwrap();
        let after = chrono::Utc::now();
        let lower = before + chrono::Duration::seconds(600) - chrono::Duration::seconds(2);
        let upper = after + chrono::Duration::seconds(600) + chrono::Duration::seconds(2);
        assert!(
            parsed.expires_at >= lower,
            "expires_at {:?} < {:?}",
            parsed.expires_at,
            lower
        );
        assert!(
            parsed.expires_at <= upper,
            "expires_at {:?} > {:?}",
            parsed.expires_at,
            upper
        );
    }

    #[tokio::test]
    #[allow(non_snake_case)]
    async fn applies_60s_safety_margin_below_expiresAt() {
        // Token expires in 30s — should be treated as expired, refresh triggered.
        let mut creds = make_creds(30);

        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 200,
            headers: vec![],
            body: br#"{"access_token":"refreshed","refresh_token":"rotated","expires_in":3600}"#
                .to_vec(),
        });

        let did = refresh_if_expired(&mut creds, &fake).await.unwrap();
        assert!(did, "should have refreshed");
        assert_eq!(creds.access_token, "refreshed");
        assert_eq!(creds.refresh_token, "rotated");
    }

    #[tokio::test]
    async fn skips_refresh_when_token_has_long_lifetime() {
        // 2h remaining — should NOT refresh.
        let mut creds = make_creds(7200);
        let fake = FakeHttpClient::new();
        let did = refresh_if_expired(&mut creds, &fake).await.unwrap();
        assert!(!did, "should not refresh when token is fresh");
        assert_eq!(creds.access_token, "old-access");
        assert_eq!(fake.recorded().len(), 0);
    }

    #[tokio::test]
    async fn refresh_401_returns_rejected_error() {
        let mut creds = make_creds(0);
        let fake = FakeHttpClient::new();
        fake.enqueue(ScriptedResponse {
            status: 401,
            headers: vec![],
            body: br#"{"error":"invalid_grant"}"#.to_vec(),
        });
        let err = refresh_if_expired(&mut creds, &fake).await.unwrap_err();
        match err {
            RefreshError::Rejected(401, _) => {}
            other => panic!("expected Rejected(401), got {:?}", other),
        }
    }
}
