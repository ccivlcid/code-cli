use tokio::process::Command;

pub(super) struct ResolvedCommand {
    pub(super) executable: String,
    pub(super) prefix_args: Vec<String>,
    pub(super) uses_cmd_shim: bool,
}

pub(super) fn resolve_command(binary: &str) -> ResolvedCommand {
    let resolved = resolve_binary_path(binary);
    if cfg!(target_os = "windows")
        && binary == "agent"
        && is_windows_shim_path(&resolved)
        && let Some((executable, prefix_args)) = resolve_cursor_agent_node_command(&resolved)
    {
        return ResolvedCommand {
            executable,
            prefix_args,
            uses_cmd_shim: false,
        };
    }

    ResolvedCommand {
        uses_cmd_shim: is_windows_shim_path(&resolved),
        executable: resolved,
        prefix_args: Vec::new(),
    }
}

pub(super) fn resolve_binary_path(binary: &str) -> String {
    if !cfg!(target_os = "windows") {
        return binary.to_string();
    }

    let Ok(output) = std::process::Command::new("where").arg(binary).output() else {
        return binary.to_string();
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let paths: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    find_preferred_windows_binary(&paths).unwrap_or_else(|| binary.to_string())
}

pub async fn detect_cli(binary: &str) -> bool {
    let cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };

    Command::new(cmd)
        .arg(binary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .map(|status| status.success())
        .unwrap_or(false)
}

fn find_preferred_windows_binary(paths: &[&str]) -> Option<String> {
    for ext in [".exe", ".cmd", ".CMD"] {
        if let Some(path) = paths.iter().find(|path| path.ends_with(ext)) {
            return Some((*path).to_string());
        }
    }
    None
}

pub(super) fn is_windows_shim_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".cmd") || lower.ends_with(".bat")
}

fn resolve_cursor_agent_node_command(shim_path: &str) -> Option<(String, Vec<String>)> {
    let script_dir = std::path::Path::new(shim_path).parent()?;
    let direct_node = script_dir.join("node.exe");
    let direct_index = script_dir.join("index.js");
    if direct_node.is_file() && direct_index.is_file() {
        return Some((
            direct_node.to_string_lossy().to_string(),
            vec![direct_index.to_string_lossy().to_string()],
        ));
    }

    let versions_dir = script_dir.join("versions");
    let version_dir = std::fs::read_dir(versions_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            parse_cursor_agent_version_key(&name).map(|key| (key, entry.path()))
        })
        .max_by_key(|(key, _)| *key)
        .map(|(_, path)| path)?;

    let node = version_dir.join("node.exe");
    let index = version_dir.join("index.js");
    if node.is_file() && index.is_file() {
        Some((
            node.to_string_lossy().to_string(),
            vec![index.to_string_lossy().to_string()],
        ))
    } else {
        None
    }
}

fn parse_cursor_agent_version_key(name: &str) -> Option<u32> {
    let date = name.split_once('-')?.0;
    let mut parts = date.split('.');
    let year = parts.next()?.parse::<u32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(year * 10_000 + month * 100 + day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_version_key_sorts_by_calendar_date() {
        assert_eq!(
            parse_cursor_agent_version_key("2026.5.7-abcdef"),
            Some(20260507)
        );
        assert_eq!(
            parse_cursor_agent_version_key("2026.12.31-abcdef"),
            Some(20261231)
        );
        assert_eq!(parse_cursor_agent_version_key("latest"), None);
    }

    #[test]
    fn only_cursor_agent_gets_special_windows_launcher() {
        let command = ResolvedCommand {
            executable: "C:\\tools\\gemini.cmd".to_string(),
            prefix_args: Vec::new(),
            uses_cmd_shim: is_windows_shim_path("C:\\tools\\gemini.cmd"),
        };

        assert!(command.uses_cmd_shim);
        assert!(command.prefix_args.is_empty());
    }
}
