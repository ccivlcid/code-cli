//! Filesystem path safety.
//!
//! `check_path_safety` is the single gate every write goes through. Reads
//! are always allowed (the read path is gated separately by the per-tool
//! permission flow). The checks are layered: shell expansion → UNC →
//! NTFS streams → long-path prefix → protected file/dir lists → Windows
//! 8.3 short-name and triple-dot bypasses.

use std::path::Path;

/// Protected file names that should not be written to
const PROTECTED_FILES: &[&str] = &[
    ".gitconfig",
    ".gitmodules",
    ".bashrc",
    ".bash_profile",
    ".zshrc",
    ".zprofile",
    ".profile",
    ".ripgreprc",
    ".mcp.json",
    ".claude.json",
    ".npmrc",
    ".yarnrc",
    ".env",
    ".env.local",
    ".env.production",
];

/// Protected directory prefixes that should not be written to.
///
/// `.code-cli` is included because its `settings.json`, `settings.local.json`,
/// `hooks.toml`, and `skills/` files are loaded as **executable** lifecycle
/// hooks and skill payloads. A single Write into that directory becomes a
/// persistence vector for arbitrary shell commands on the next session.
const PROTECTED_DIRS: &[&str] = &[".git", ".vscode", ".idea", ".claude", ".code-cli"];

/// Check if a file path is protected from writes.
///
/// Returns `Some(reason)` if the path is protected, `None` if safe.
pub fn check_path_safety(path: &Path, is_write: bool) -> Option<String> {
    if !is_write {
        return None; // Reads are always allowed
    }

    let path_str = path.to_string_lossy();
    let path_lower = path_str.to_lowercase();

    if path_str.contains('$') || path_str.contains('%') {
        return Some("Path contains shell expansion characters".to_string());
    }

    if path_lower.starts_with("\\\\") || path_lower.starts_with("//") {
        return Some("UNC paths are not allowed (credential leak risk)".to_string());
    }

    if path_str.contains("::") || (path_str.contains(':') && !is_windows_drive_letter(&path_str)) {
        return Some("NTFS alternate data streams are not allowed".to_string());
    }

    if path_lower.starts_with("\\\\?\\")
        || path_lower.starts_with("\\\\.\\")
        || path_lower.starts_with("//?/")
        || path_lower.starts_with("//./")
    {
        return Some("Long path prefixes are not allowed".to_string());
    }

    if let Some(file_name) = path.file_name().and_then(|f| f.to_str()) {
        let name_lower = file_name.to_lowercase();
        let cleaned = name_lower.trim_end_matches(['.', ' ']);

        for &protected in PROTECTED_FILES {
            if cleaned == protected {
                return Some(format!(
                    "Writing to '{}' is blocked (security-sensitive file)",
                    protected
                ));
            }
        }

        // DOS device names as file extensions (e.g., file.CON, file.PRN)
        let dos_devices = ["con", "prn", "aux", "nul", "com1", "com2", "lpt1", "lpt2"];
        if dos_devices.iter().any(|&d| cleaned.ends_with(d)) {
            return Some("DOS device name in path is not allowed".to_string());
        }
    }

    // `.code-cli/specs` is intentionally writable: `/interview` stores inert
    // markdown drafts there. Keep the rest of `.code-cli` protected because
    // settings, hooks, and skills can affect future execution.
    let allows_code_cli_specs_write = is_code_cli_specs_path(path);

    for component in path.components() {
        if let Some(s) = component.as_os_str().to_str() {
            let comp_lower = s.to_lowercase();
            let cleaned = comp_lower.trim_end_matches(['.', ' ']);

            for &protected in PROTECTED_DIRS {
                if protected == ".code-cli" && allows_code_cli_specs_write {
                    continue;
                }
                if cleaned == protected {
                    return Some(format!(
                        "Writing to '{}/' directory is blocked (security-sensitive)",
                        protected
                    ));
                }
            }

            // Windows 8.3 short name detection (e.g., GIT~1, CLAUDE~1)
            if cleaned.contains('~') && cleaned.len() <= 12 {
                let suspicious_prefixes = ["git", "claud", "vscod", "bashr", "zshrc", "settin"];
                for prefix in suspicious_prefixes {
                    if cleaned.starts_with(prefix) {
                        return Some(format!(
                            "Suspicious 8.3 short name '{}' (possible bypass)",
                            s
                        ));
                    }
                }
            }

            if s == "..." || s.starts_with("....") {
                return Some("Triple-dot path component not allowed".to_string());
            }
        }
    }

    None
}

fn is_code_cli_specs_path(path: &Path) -> bool {
    let mut components = path.components().filter_map(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|s| s.trim_end_matches(['.', ' ']).to_ascii_lowercase())
    });
    while let Some(component) = components.next() {
        if component == ".code-cli" {
            return components.next().as_deref() == Some("specs");
        }
    }
    false
}

/// Check if a path is in the protected list (for redirect detection).
pub(super) fn is_protected_path(path: &Path) -> bool {
    check_path_safety(path, true).is_some()
}

/// Check if a path string starts with a Windows drive letter (e.g., "C:")
fn is_windows_drive_letter(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_safety() {
        assert!(check_path_safety(Path::new(".git/hooks/pre-commit"), true).is_some());
        assert!(check_path_safety(Path::new(".bashrc"), true).is_some());
        assert!(check_path_safety(Path::new(".claude/settings.json"), true).is_some());
        assert!(check_path_safety(Path::new(".code-cli/hooks.toml"), true).is_some());
        assert!(
            check_path_safety(Path::new(".code-cli/specs/deep-interview-x.md"), true).is_none()
        );
        assert!(check_path_safety(Path::new("src/main.rs"), true).is_none());
        assert!(check_path_safety(Path::new(".git/hooks/pre-commit"), false).is_none());
    }

    #[test]
    fn test_path_safety_windows_bypass() {
        assert!(check_path_safety(Path::new("file.txt::$DATA"), true).is_some());
        assert!(check_path_safety(Path::new("\\\\server\\share\\file"), true).is_some());
        assert!(check_path_safety(Path::new("//server/share"), true).is_some());
    }

    #[test]
    fn test_windows_drive_letter() {
        assert!(is_windows_drive_letter("C:\\"));
        assert!(is_windows_drive_letter("D:/"));
        assert!(!is_windows_drive_letter("//server"));
        assert!(!is_windows_drive_letter("a"));
    }
}
