//! Conservative secret scrubber for tool output that flows back to the model.
//!
//! When a coding agent passes shell output, web responses, or env dumps back
//! into the conversation, an attacker who can influence that output (prompt
//! injection in repo files, malicious web pages, untrusted env vars) gets a
//! free path to exfiltrate any secret the user happens to have in scope.
//!
//! This module masks strongly-shaped credentials before tool output is
//! returned to the model. Patterns are curated to be high-precision: a
//! literal `Bearer abc123` in a code comment will be masked, but ordinary
//! hex strings, UUIDs, and typical paths will not.
//!
//! It is intentionally NOT applied to file reads — users frequently legitimately
//! read their own credential files, and silently mangling them would surprise
//! the user. Apply this in tools that pull output from external surfaces
//! (Bash, WebFetch, etc).

use std::sync::OnceLock;

use regex::Regex;

/// Compiled regex for one secret pattern + the label used in the masked output.
struct Pattern {
    re: Regex,
    label: &'static str,
}

fn patterns() -> &'static [Pattern] {
    static PATTERNS: OnceLock<Vec<Pattern>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let raw: &[(&str, &str)] = &[
            // Anthropic-style API keys (sk-ant-... or sk-ant-api03-...)
            (r"sk-ant-[A-Za-z0-9_\-]{20,}", "anthropic_key"),
            // OpenAI-style sk-... and sk-proj-...
            (r"sk-(?:proj-)?[A-Za-z0-9_\-]{20,}", "openai_key"),
            // GitHub personal/installation tokens
            (
                r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}\b",
                "github_token",
            ),
            // github_pat_<base62>_<base62>
            (
                r"\bgithub_pat_[A-Za-z0-9_]{20,}_[A-Za-z0-9_]{30,}\b",
                "github_pat",
            ),
            // AWS access keys
            (r"\bAKIA[0-9A-Z]{16}\b", "aws_access_key"),
            // Google API keys
            (r"\bAIza[0-9A-Za-z_\-]{30,}\b", "google_api_key"),
            // Slack tokens
            (
                r"\bxox[baprs]-[A-Za-z0-9]{10,}-[A-Za-z0-9]{10,}\b",
                "slack_token",
            ),
            // Bearer tokens in Authorization headers
            (
                r"(?i)\b(authorization|bearer)\s*[:=]?\s*Bearer\s+[A-Za-z0-9._\-+/=]{16,}",
                "bearer_token",
            ),
            // Generic Bearer in an Auth header line: "Authorization: Bearer xxx"
            (r"Bearer\s+[A-Za-z0-9._\-+/=]{20,}", "bearer_token"),
            // PEM private key blocks
            (
                r"-----BEGIN[ A-Z]*PRIVATE KEY-----[\s\S]*?-----END[ A-Z]*PRIVATE KEY-----",
                "private_key",
            ),
        ];
        raw.iter()
            .filter_map(|(p, label)| Regex::new(p).ok().map(|re| Pattern { re, label }))
            .collect()
    })
}

/// Mask credentials in `input`. Returns a new string with each match replaced
/// by `[REDACTED:<label>]`. Non-matching text is preserved verbatim.
pub fn scrub(input: &str) -> String {
    let mut out = input.to_string();
    for pat in patterns() {
        out = pat
            .re
            .replace_all(&out, format!("[REDACTED:{}]", pat.label).as_str())
            .into_owned();
    }
    out
}

/// True when `input` contains at least one masked credential pattern.
/// Useful for tests and metrics; cheaper than running `scrub` and comparing.
pub fn contains_secret(input: &str) -> bool {
    patterns().iter().any(|p| p.re.is_match(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_anthropic_key() {
        let s = "API key is sk-ant-api03-AbCdEf1234567890_xyzzy_PQRSTU";
        let scrubbed = scrub(s);
        assert!(scrubbed.contains("[REDACTED:anthropic_key]"));
        assert!(!scrubbed.contains("sk-ant-api03-AbCdEf"));
    }

    #[test]
    fn masks_openai_key() {
        let s = "use sk-proj-AbCdEfGhIjKlMnOpQrStUvWxYz1234567890 in headers";
        let scrubbed = scrub(s);
        assert!(scrubbed.contains("[REDACTED:openai_key]"));
    }

    #[test]
    fn masks_github_pat_and_token() {
        let token = "ghp_1234567890ABCDEFghijklmnopqrstuvwxyz";
        let pat = "github_pat_11ABCDEFG0aBcDeFgHiJkL_AbCdEfGhIjKlMnOpQrStUvWxYz123456";
        let s = format!("token={} pat={}", token, pat);
        let scrubbed = scrub(&s);
        assert!(scrubbed.contains("[REDACTED:github_token]"));
        assert!(scrubbed.contains("[REDACTED:github_pat]"));
    }

    #[test]
    fn masks_aws_and_google_keys() {
        let s = "AKIAIOSFODNN7EXAMPLE and AIzaSyA-1234567890_-_abcdefghijklmnopqrstu";
        let scrubbed = scrub(s);
        assert!(scrubbed.contains("[REDACTED:aws_access_key]"));
        assert!(scrubbed.contains("[REDACTED:google_api_key]"));
    }

    #[test]
    fn masks_bearer_token() {
        let s = "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.payload.sig";
        let scrubbed = scrub(s);
        assert!(scrubbed.contains("[REDACTED:bearer_token]"));
        assert!(!scrubbed.contains("eyJhbGc"));
    }

    #[test]
    fn masks_pem_block() {
        let s = "-----BEGIN RSA PRIVATE KEY-----\nMIIEvQ...\n-----END RSA PRIVATE KEY-----";
        let scrubbed = scrub(s);
        assert!(scrubbed.contains("[REDACTED:private_key]"));
        assert!(!scrubbed.contains("MIIEvQ"));
    }

    #[test]
    fn preserves_innocuous_text() {
        let s = "fn main() { let x = 42; let path = \"/usr/bin/foo\"; }";
        assert_eq!(scrub(s), s);
        assert!(!contains_secret(s));
    }

    #[test]
    fn preserves_uuids_and_normal_hex() {
        // 32-hex looks like a hash but isn't a credential — must NOT be masked.
        let s = "commit 1234567890abcdef1234567890abcdef12345678 uuid 550e8400-e29b-41d4-a716-446655440000";
        assert_eq!(scrub(s), s);
    }
}
