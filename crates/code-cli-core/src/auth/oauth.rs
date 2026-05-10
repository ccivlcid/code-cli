use super::lock::{CredentialsLock, LockError};

#[derive(Debug, Clone)]
pub struct OauthCredentials {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl OauthCredentials {
    pub fn time_until_expiry(&self) -> chrono::Duration {
        self.expires_at.signed_duration_since(chrono::Utc::now())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("OAuth credentials file not found")]
    NotFound,
    #[error("malformed credentials: {0}")]
    Malformed(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("lock error: {0}")]
    Lock(#[from] LockError),
    #[error("io error: {0}")]
    Io(std::io::Error),
    #[error("serialize error: {0}")]
    Serialize(#[from] serde_json::Error),
}

pub fn credentials_path() -> Option<std::path::PathBuf> {
    if let Ok(config_dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        let path = std::path::PathBuf::from(config_dir).join(".credentials.json");
        if path.exists() {
            return Some(path);
        }
    }

    let path = dirs::home_dir()?.join(".claude").join(".credentials.json");
    if path.exists() { Some(path) } else { None }
}

pub fn load_oauth_credentials() -> Result<OauthCredentials, LoadError> {
    let path = credentials_path().ok_or(LoadError::NotFound)?;
    let content = std::fs::read_to_string(&path)?;
    parse_credentials_json(&content)
}

pub(super) fn parse_credentials_json(s: &str) -> Result<OauthCredentials, LoadError> {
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

pub fn save_oauth_credentials(
    creds: &OauthCredentials,
    expected_refresh_token: &str,
) -> Result<(), SaveError> {
    let path = resolve_credentials_write_path().map_err(SaveError::Io)?;
    ensure_credentials_file_exists(&path).map_err(SaveError::Io)?;

    let _lock = CredentialsLock::acquire(&path, std::time::Duration::from_secs(2))?;
    if let Ok(content) = std::fs::read_to_string(&path)
        && let Ok(on_disk) = parse_credentials_json(&content)
        && on_disk.refresh_token != expected_refresh_token
    {
        return Err(SaveError::Lock(LockError::ExternallyModified));
    }

    let merged = build_merged_credentials_json(&path, creds)?;
    let tmp_path = path.with_extension("json.tmp");
    write_temp_then_rename(&tmp_path, &path, &merged).map_err(SaveError::Io)
}

fn ensure_credentials_file_exists(path: &std::path::Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)?;
    }
    if !path.exists() {
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?;
    }
    Ok(())
}

fn resolve_credentials_write_path() -> std::io::Result<std::path::PathBuf> {
    if let Ok(config_dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        return Ok(std::path::PathBuf::from(config_dir).join(".credentials.json"));
    }
    let home = dirs::home_dir().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "home directory not available")
    })?;
    Ok(home.join(".claude").join(".credentials.json"))
}

fn build_merged_credentials_json(
    path: &std::path::Path,
    creds: &OauthCredentials,
) -> Result<Vec<u8>, SaveError> {
    let mut root = match std::fs::read_to_string(path) {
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

    Ok(serde_json::to_vec_pretty(&root)?)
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

    std::fs::rename(tmp_path, final_path)
}
