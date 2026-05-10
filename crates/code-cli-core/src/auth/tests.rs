use crate::config::ProviderEntry;

use super::api_key::read_claude_cli_api_key;
use super::lock::CredentialsLock;
use super::oauth::parse_credentials_json;
use super::*;

fn set_env_var(name: &str, value: impl AsRef<std::ffi::OsStr>) {
    // SAFETY: these tests use unique env var names or restore the previous value.
    unsafe {
        std::env::set_var(name, value);
    }
}

fn remove_env_var(name: &str) {
    // SAFETY: these tests use unique env var names or restore the previous value.
    unsafe {
        std::env::remove_var(name);
    }
}

fn restore_env_var(name: &str, previous: Option<String>) {
    match previous {
        Some(value) => set_env_var(name, value),
        None => remove_env_var(name),
    }
}

#[test]
fn test_validate_valid_key() {
    assert!(validate_api_key("sk-ant-api03-abcdef1234567890").is_ok());
    assert!(validate_api_key("sk-proj-abcdef_1234567890").is_ok());
}

#[test]
fn test_validate_empty_key() {
    assert!(validate_api_key("").is_err());
}

#[test]
fn test_validate_short_key() {
    assert!(validate_api_key("abc").is_err());
}

#[test]
fn test_validate_invalid_chars() {
    assert!(validate_api_key("sk-ant-abc def").is_err());
    assert!(validate_api_key("sk-ant-abc!@#$").is_err());
}

#[test]
fn test_resolve_from_env() {
    let entry = ProviderEntry {
        mode: "api".to_string(),
        api_key_env: Some("TEST_CODE_CLI_KEY_12345".to_string()),
        api_key: None,
        model: "test".to_string(),
        base_url: None,
        context_window: None,
        max_output_tokens: None,
        max_tokens_field: None,
    };

    remove_env_var("TEST_CODE_CLI_KEY_12345");
    let without_env = resolve_api_key(&entry);
    if let Some(r) = &without_env {
        assert!(!matches!(r.source, ApiKeySource::EnvVar(_)));
    }

    set_env_var("TEST_CODE_CLI_KEY_12345", "test-key-value-12345");
    let resolved = resolve_api_key(&entry);
    assert!(resolved.is_some());
    let resolved = resolved.unwrap_or(ResolvedKey {
        key: String::new(),
        source: ApiKeySource::UserInput,
    });
    assert_eq!(resolved.key, "test-key-value-12345");
    assert!(matches!(resolved.source, ApiKeySource::EnvVar(_)));

    remove_env_var("TEST_CODE_CLI_KEY_12345");
}

#[test]
fn test_resolve_from_config() {
    let entry = ProviderEntry {
        mode: "api".to_string(),
        api_key_env: Some("NONEXISTENT_VAR_CODE_CLI_TEST".to_string()),
        api_key: Some("config-stored-key-12345".to_string()),
        model: "test".to_string(),
        base_url: None,
        context_window: None,
        max_output_tokens: None,
        max_tokens_field: None,
    };

    remove_env_var("NONEXISTENT_VAR_CODE_CLI_TEST");
    let resolved = resolve_api_key(&entry);
    assert!(resolved.is_some());
    let resolved = resolved.unwrap_or(ResolvedKey {
        key: String::new(),
        source: ApiKeySource::UserInput,
    });
    assert_eq!(resolved.key, "config-stored-key-12345");
    assert!(matches!(resolved.source, ApiKeySource::ConfigFile));
}

#[test]
fn test_env_takes_priority_over_config() {
    let entry = ProviderEntry {
        mode: "api".to_string(),
        api_key_env: Some("TEST_CODE_CLI_PRIORITY_KEY".to_string()),
        api_key: Some("config-key-12345".to_string()),
        model: "test".to_string(),
        base_url: None,
        context_window: None,
        max_output_tokens: None,
        max_tokens_field: None,
    };

    set_env_var("TEST_CODE_CLI_PRIORITY_KEY", "env-key-12345");
    let resolved = resolve_api_key(&entry).unwrap_or(ResolvedKey {
        key: String::new(),
        source: ApiKeySource::UserInput,
    });
    assert_eq!(resolved.key, "env-key-12345");
    assert!(matches!(resolved.source, ApiKeySource::EnvVar(_)));

    remove_env_var("TEST_CODE_CLI_PRIORITY_KEY");
}

#[test]
fn parses_nested_claude_ai_oauth_shape() {
    let json = r#"{
        "primaryApiKey": "sk-ant-primary",
        "claudeAiOauth": {
            "accessToken": "sk-ant-oat01-abc",
            "refreshToken": "rt-xyz",
            "expiresAt": 1751328000000
        }
    }"#;
    let parsed = parse_credentials_json(json);
    assert!(parsed.is_ok(), "should parse nested shape: {parsed:?}");
    let Ok(creds) = parsed else {
        return;
    };
    assert_eq!(creds.access_token, "sk-ant-oat01-abc");
    assert_eq!(creds.refresh_token, "rt-xyz");
    assert_eq!(creds.expires_at.timestamp_millis(), 1751328000000);
}

#[test]
fn parses_flat_shape_when_no_nested_block() {
    let json = r#"{
        "accessToken": "sk-ant-oat01-flat",
        "refreshToken": "rt-flat",
        "expiresAt": 1751328000000
    }"#;
    let parsed = parse_credentials_json(json);
    assert!(parsed.is_ok(), "should parse flat shape: {parsed:?}");
    let Ok(creds) = parsed else {
        return;
    };
    assert_eq!(creds.access_token, "sk-ant-oat01-flat");
    assert_eq!(creds.refresh_token, "rt-flat");
    assert_eq!(creds.expires_at.timestamp_millis(), 1751328000000);
}

#[test]
fn rejects_missing_access_token() {
    let json = r#"{
        "claudeAiOauth": {
            "refreshToken": "rt-only",
            "expiresAt": 1751328000000
        }
    }"#;
    assert!(matches!(
        parse_credentials_json(json),
        Err(LoadError::Malformed(_))
    ));
}

#[test]
fn expires_at_unix_millis_vs_iso8601() {
    let json_ms = r#"{
        "accessToken": "a",
        "refreshToken": "r",
        "expiresAt": 1751328000000
    }"#;
    let json_iso = r#"{
        "accessToken": "a",
        "refreshToken": "r",
        "expiresAt": "2025-07-01T00:00:00Z"
    }"#;
    let from_ms = parse_credentials_json(json_ms);
    let from_iso = parse_credentials_json(json_iso);
    assert!(from_ms.is_ok(), "ms parse failed: {from_ms:?}");
    assert!(from_iso.is_ok(), "iso parse failed: {from_iso:?}");

    let Ok(from_ms) = from_ms else {
        return;
    };
    let Ok(from_iso) = from_iso else {
        return;
    };
    assert_eq!(from_ms.expires_at, from_iso.expires_at);
}

#[test]
fn expires_at_string_unix_millis_also_parses() {
    let json = r#"{
        "accessToken": "a",
        "refreshToken": "r",
        "expiresAt": "1751328000000"
    }"#;
    let parsed = parse_credentials_json(json);
    assert!(parsed.is_ok(), "stringified ms parse failed: {parsed:?}");
    let Ok(parsed) = parsed else {
        return;
    };
    assert_eq!(parsed.expires_at.timestamp_millis(), 1751328000000);
}

#[test]
fn existing_api_key_path_unaffected() {
    let Ok(tmp) = tempfile::tempdir() else {
        let ok = false;
        assert!(ok, "tempdir should be created");
        return;
    };
    let cred_path = tmp.path().join(".credentials.json");
    let written = std::fs::write(
        &cred_path,
        br#"{
            "primaryApiKey": "sk-ant-primary-123456",
            "claudeAiOauth": {
                "accessToken": "sk-ant-oat01-x",
                "refreshToken": "rt-x",
                "expiresAt": 1751328000000
            }
        }"#,
    );
    assert!(written.is_ok(), "credential file should be written");

    let prev = std::env::var("CLAUDE_CONFIG_DIR").ok();
    set_env_var("CLAUDE_CONFIG_DIR", tmp.path());
    let key = read_claude_cli_api_key();
    restore_env_var("CLAUDE_CONFIG_DIR", prev);

    assert_eq!(key.as_deref(), Some("sk-ant-primary-123456"));
}

#[test]
fn lock_acquire_release_roundtrip() {
    let Ok(tmp) = tempfile::tempdir() else {
        let ok = false;
        assert!(ok, "tempdir should be created");
        return;
    };
    let path = tmp.path().join(".credentials.json");
    let written = std::fs::write(&path, b"{}");
    assert!(written.is_ok(), "lock fixture should be written");

    let first = CredentialsLock::acquire(&path, std::time::Duration::from_millis(500));
    assert!(first.is_ok(), "first acquire should succeed");
    let Ok(lock) = first else {
        return;
    };
    drop(lock);

    let second = CredentialsLock::acquire(&path, std::time::Duration::from_millis(500));
    assert!(second.is_ok(), "re-acquire after drop should succeed");
}
