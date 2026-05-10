//! Module-private utility helpers: check-command detection, turn label
//! formatting, and bounded-vector front-trim.

pub(super) fn is_check_command(command: &str) -> bool {
    let trimmed = command.trim_start();
    const PREFIXES: &[&str] = &[
        "cargo check",
        "cargo test",
        "cargo clippy",
        "cargo build",
        "npm test",
        "npm run test",
        "npm run build",
        "pnpm test",
        "pnpm build",
        "yarn test",
        "yarn build",
        "pytest",
    ];
    PREFIXES.iter().any(|prefix| trimmed.starts_with(prefix))
}

pub(super) fn turn_label(tool_counts: &[(String, u32)]) -> String {
    if tool_counts.is_empty() {
        return "assistant response".to_string();
    }
    tool_counts
        .iter()
        .map(|(name, count)| {
            if *count == 1 {
                name.clone()
            } else {
                format!("{name} x{count}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn trim_vec_front<T>(items: &mut Vec<T>, max_len: usize) {
    if items.len() > max_len {
        items.drain(..items.len() - max_len);
    }
}
