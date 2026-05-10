use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

const MAX_MEMORY_KEY_LEN: usize = 64;

/// A single memory entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub key: String,
    pub value: String,
    pub created_at: String, // ISO 8601
    pub updated_at: String,
}

/// Project memory store — file-backed key-value store for project-scoped facts
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ProjectMemory {
    pub entries: BTreeMap<String, MemoryEntry>,

    #[serde(skip)]
    path: PathBuf,
}

impl ProjectMemory {
    /// Return true when a memory key is safe and readable in commands/prompts.
    pub fn is_valid_key(key: &str) -> bool {
        !key.is_empty()
            && key.len() <= MAX_MEMORY_KEY_LEN
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    }

    /// Load memory for a project directory.
    /// Stores in `~/.code-cli/memory/{hash}.json` where hash is derived from
    /// the canonical project path.
    pub fn load(project_dir: &Path) -> Self {
        let path = memory_path(project_dir);
        if path.exists()
            && let Ok(content) = std::fs::read_to_string(&path)
            && let Ok(mut mem) = serde_json::from_str::<ProjectMemory>(&content)
        {
            mem.path = path;
            return mem;
        }
        Self {
            entries: BTreeMap::new(),
            path,
        }
    }

    /// Save memory to disk
    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(&self.path, json)?;
        Ok(())
    }

    /// Add or update a memory entry
    pub fn remember(&mut self, key: &str, value: &str) -> Result<()> {
        validate_memory_key(key)?;
        let now = chrono::Utc::now().to_rfc3339();
        let entry = self
            .entries
            .entry(key.to_string())
            .or_insert_with(|| MemoryEntry {
                key: key.to_string(),
                value: String::new(),
                created_at: now.clone(),
                updated_at: now.clone(),
            });
        entry.value = value.to_string();
        entry.updated_at = chrono::Utc::now().to_rfc3339();
        self.save()
    }

    /// Remove a memory entry. Returns `true` if the key existed.
    pub fn forget(&mut self, key: &str) -> bool {
        let removed = self.entries.remove(key).is_some();
        if removed && let Err(e) = self.save() {
            tracing::error!("Failed to save memory after forget: {}", e);
        }
        removed
    }

    /// List all entries in key order
    pub fn list(&self) -> Vec<&MemoryEntry> {
        self.entries.values().collect()
    }

    /// Get a specific entry by key
    pub fn get(&self, key: &str) -> Option<&MemoryEntry> {
        self.entries.get(key)
    }

    /// Format memory for system prompt inclusion
    pub fn format_for_prompt(&self) -> String {
        if self.entries.is_empty() {
            return String::new();
        }
        let mut out = String::from("\nProject Memory:\n");
        for entry in self.entries.values() {
            out.push_str(&format!("- {}: {}\n", entry.key, entry.value));
        }
        out
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn validate_memory_key(key: &str) -> Result<()> {
    if ProjectMemory::is_valid_key(key) {
        Ok(())
    } else {
        anyhow::bail!(
            "Invalid memory key '{}'. Use 1-{} ASCII letters, numbers, '.', '_', or '-'.",
            key,
            MAX_MEMORY_KEY_LEN
        )
    }
}

/// Generate the memory file path for a project directory.
/// Uses a simple hash of the canonical path to create a unique filename.
fn memory_path(project_dir: &Path) -> PathBuf {
    let canonical = project_dir
        .canonicalize()
        .unwrap_or_else(|_| project_dir.to_path_buf());
    let hash = path_hash(&canonical.to_string_lossy());
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".code-cli")
        .join("memory")
        .join(format!("{:016x}.json", hash))
}

/// Hash a string to a u64 using the standard library's SipHash.
fn path_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_key_validation_accepts_safe_keys() {
        for key in ["project", "api-key", "build.target", "user_name", "A1"] {
            assert!(ProjectMemory::is_valid_key(key), "{key} should be valid");
            assert!(validate_memory_key(key).is_ok());
        }
    }

    #[test]
    fn memory_key_validation_rejects_unsafe_keys() {
        let too_long = "a".repeat(MAX_MEMORY_KEY_LEN + 1);
        for key in [
            "",
            "two words",
            "path/key",
            r"path\key",
            "한글",
            "key:value",
        ] {
            assert!(!ProjectMemory::is_valid_key(key), "{key} should be invalid");
            assert!(validate_memory_key(key).is_err());
        }
        assert!(!ProjectMemory::is_valid_key(&too_long));
        assert!(validate_memory_key(&too_long).is_err());
    }

    #[test]
    fn remember_rejects_invalid_key_before_saving() {
        let mut memory = ProjectMemory::default();

        let err = memory.remember("path/key", "value").unwrap_err();

        assert!(err.to_string().contains("Invalid memory key"));
        assert!(memory.entries.is_empty());
    }
}
