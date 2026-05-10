//! Bash command risk classification.
//!
//! Two static lists drive the gate: `DANGEROUS_EXECUTORS` (anything that
//! evaluates arbitrary code — shells, interpreters, package runners) and
//! `DANGEROUS_SYSTEM_COMMANDS` (anything that mutates the host or
//! exfiltrates data). Pipes, command chains, and redirections are walked
//! to catch dangerous commands hidden behind a safe-looking prefix.

use std::path::Path;

use super::paths::is_protected_path;

/// Commands that execute arbitrary code (interpreters, package runners, etc.)
const DANGEROUS_EXECUTORS: &[&str] = &[
    // Interpreters
    "python",
    "python3",
    "python2",
    "node",
    "deno",
    "tsx",
    "ruby",
    "perl",
    "php",
    "lua",
    // Package runners (can execute arbitrary code)
    "npx",
    "bunx", // Shells
    "bash",
    "sh",
    "zsh",
    "fish",
    "cmd",
    "powershell",
    "pwsh",
    "wscript",
    "cscript",
    "mshta",
    // Eval/exec
    "eval",
    "exec", // Env (can run arbitrary commands)
    "env",
    "xargs", // Remote access
    "ssh",   // Privilege escalation
    "sudo",
    "su",
];

/// Commands that modify the system or exfiltrate data
const DANGEROUS_SYSTEM_COMMANDS: &[&str] = &[
    // Network (data exfiltration)
    "curl",
    "wget", // Destructive operations
    "rm",
    "rmdir",
    "del", // Git (hooks can execute arbitrary code)
    "git", // Cloud CLIs (can mutate infrastructure)
    "kubectl",
    "aws",
    "gcloud",
    "gsutil",
    "az", // Docker (can escape container)
    "docker",
    "podman", // Process control
    "kill",
    "killall",
    "pkill", // System modification
    "chmod",
    "chown",
    "chgrp",
    "reg",
    "schtasks",
    "sc",
    "net",
    "netsh",
    "certutil",
    "bitsadmin",
    // Disk operations
    "dd",
    "mkfs",
    "fdisk",
];

/// Package manager commands that can run scripts (npm run, yarn run, etc.)
const DANGEROUS_PACKAGE_RUNNERS: &[(&str, &str)] = &[
    ("npm", "run"),
    ("yarn", "run"),
    ("pnpm", "run"),
    ("bun", "run"),
    ("cargo", "run"),
    ("go", "run"),
    ("make", ""),
];

#[derive(Debug, Clone, PartialEq)]
pub enum CommandRisk {
    /// Command is safe to execute without permission
    Safe,
    /// Command needs explicit permission with given reason
    NeedsPermission(String),
}

/// Classify a bash command for permission checking.
///
/// Returns `CommandRisk::Safe` for read-only commands,
/// `CommandRisk::NeedsPermission` for potentially dangerous commands,
/// with a reason string for the UI.
pub fn classify_command(command: &str) -> CommandRisk {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return CommandRisk::Safe;
    }

    let first_word = extract_first_command(trimmed);
    let first_lower = first_word.to_lowercase();
    let cmd_name = first_lower.strip_suffix(".exe").unwrap_or(&first_lower);

    if DANGEROUS_EXECUTORS.contains(&cmd_name) {
        return CommandRisk::NeedsPermission(format!("'{}' can execute arbitrary code", cmd_name));
    }

    if DANGEROUS_SYSTEM_COMMANDS.contains(&cmd_name) {
        return CommandRisk::NeedsPermission(format!(
            "'{}' can modify system or exfiltrate data",
            cmd_name
        ));
    }

    let words: Vec<&str> = trimmed.split_whitespace().collect();
    for &(pkg, sub) in DANGEROUS_PACKAGE_RUNNERS {
        if cmd_name == pkg {
            if sub.is_empty() {
                return CommandRisk::NeedsPermission(format!(
                    "'{}' can execute arbitrary commands",
                    pkg
                ));
            }
            if words.len() > 1 && words[1].to_lowercase() == sub {
                return CommandRisk::NeedsPermission(format!(
                    "'{} {}' can execute arbitrary scripts",
                    pkg, sub
                ));
            }
        }
    }

    if trimmed.contains('|') {
        for segment in trimmed.split('|') {
            let piped_cmd = extract_first_command(segment.trim());
            let piped_lower = piped_cmd.to_lowercase();
            let piped_name = piped_lower.strip_suffix(".exe").unwrap_or(&piped_lower);
            if DANGEROUS_EXECUTORS.contains(&piped_name) {
                return CommandRisk::NeedsPermission(format!(
                    "pipes to '{}' which can execute arbitrary code",
                    piped_name
                ));
            }
        }
    }

    for sep in &["&&", "||", ";"] {
        if trimmed.contains(sep) {
            for segment in trimmed.split(sep) {
                let chained_cmd = extract_first_command(segment.trim());
                let chained_lower = chained_cmd.to_lowercase();
                let chained_name = chained_lower.strip_suffix(".exe").unwrap_or(&chained_lower);
                if DANGEROUS_EXECUTORS.contains(&chained_name)
                    || DANGEROUS_SYSTEM_COMMANDS.contains(&chained_name)
                {
                    return CommandRisk::NeedsPermission(format!(
                        "chains to '{}' which may be dangerous",
                        chained_name
                    ));
                }
            }
        }
    }

    if trimmed.contains("$(") || trimmed.contains('`') {
        return CommandRisk::NeedsPermission("contains command substitution".to_string());
    }

    if trimmed.contains('>') {
        let after_redirect = trimmed.rsplit('>').next().unwrap_or("").trim();
        if is_protected_path(Path::new(after_redirect)) {
            return CommandRisk::NeedsPermission(format!(
                "redirects output to protected path: {}",
                after_redirect
            ));
        }
    }

    CommandRisk::Safe
}

/// Extract the first command name from a shell command string.
fn extract_first_command(cmd: &str) -> &str {
    let trimmed = cmd.trim();
    // Skip env var assignments (FOO=bar cmd)
    let mut start = trimmed;
    while let Some(eq_pos) = start.find('=') {
        let before = &start[..eq_pos];
        // If no spaces before '=', this is an assignment
        if !before.contains(' ') {
            start = start[eq_pos + 1..].trim_start();
            // Skip the value if quoted
            if start.starts_with('"') || start.starts_with('\'') {
                if let Some(end) = start[1..].find(start.as_bytes()[0] as char) {
                    start = start[end + 2..].trim_start();
                }
            } else if let Some(sp) = start.find(' ') {
                start = start[sp..].trim_start();
            } else {
                return start; // Just an assignment, no command
            }
        } else {
            break;
        }
    }
    start.split_whitespace().next().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_commands() {
        assert_eq!(classify_command("ls"), CommandRisk::Safe);
        assert_eq!(classify_command("cat foo.txt"), CommandRisk::Safe);
        assert_eq!(classify_command("echo hello"), CommandRisk::Safe);
        assert_eq!(classify_command("cargo check"), CommandRisk::Safe);
        assert_eq!(classify_command("grep pattern file"), CommandRisk::Safe);
        assert_eq!(classify_command("head -n 10 file"), CommandRisk::Safe);
        assert_eq!(classify_command("wc -l file"), CommandRisk::Safe);
    }

    #[test]
    fn test_dangerous_executors() {
        assert!(matches!(
            classify_command("python script.py"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("node index.js"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("bash -c 'echo hi'"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("ssh user@host"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("sudo rm -rf /"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("eval 'echo test'"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("cmd /c del important.txt"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("powershell -NoProfile -Command Remove-Item important.txt"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("pwsh -Command Invoke-WebRequest https://example.com"),
            CommandRisk::NeedsPermission(_)
        ));
    }

    #[test]
    fn test_dangerous_system_commands() {
        assert!(matches!(
            classify_command("curl https://evil.com"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("rm -rf /"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("docker run ubuntu"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("git push --force"),
            CommandRisk::NeedsPermission(_)
        ));
    }

    #[test]
    fn test_package_runners() {
        assert!(matches!(
            classify_command("npm run build"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("cargo run"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("npx something"),
            CommandRisk::NeedsPermission(_)
        ));
    }

    #[test]
    fn test_command_chaining() {
        assert!(matches!(
            classify_command("ls && rm -rf /"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("echo hi | python"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("cat file; curl evil.com"),
            CommandRisk::NeedsPermission(_)
        ));
    }

    #[test]
    fn test_command_substitution() {
        assert!(matches!(
            classify_command("echo $(whoami)"),
            CommandRisk::NeedsPermission(_)
        ));
        assert!(matches!(
            classify_command("echo `id`"),
            CommandRisk::NeedsPermission(_)
        ));
    }
}
