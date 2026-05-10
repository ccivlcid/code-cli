/// Strip session lifecycle sections from AGENTS.md to prevent infinite tool loops.
/// Removes `### Required at Session Start` and `### Required at Session End` sections
/// from the heading through the next heading of equal or higher level.
fn strip_session_lifecycle_sections(content: &str) -> String {
    let mut result = String::with_capacity(content.len());
    let mut skip = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("### Required at Session Start")
            || trimmed.starts_with("### Required at Session End")
        {
            skip = true;
            continue;
        }
        if skip && (trimmed.starts_with("## ") || trimmed.starts_with("### ")) {
            skip = false;
        }
        if !skip {
            result.push_str(line);
            result.push('\n');
        }
    }
    result
}

pub(super) fn build_system_prompt(cwd: &std::path::Path, language: &str) -> String {
    let mut prompt = String::with_capacity(8192);

    prompt.push_str(include_str!("../../prompts/system.md"));
    prompt.push('\n');

    prompt.push_str("# Environment\n\nYou have been invoked in the following environment:\n");
    prompt.push_str(&format!("- Primary working directory: {}\n", cwd.display()));
    prompt.push_str("- Treat the primary working directory as the project root for all file inspection, edits, and shell commands.\n");
    prompt.push_str("- Do not assume the code-cli source tree exists unless it is present under the primary working directory.\n");
    prompt.push_str("- Do not read guessed memory files such as /memory/MEMORY.md. Project memory is provided in this prompt when available.\n");
    prompt.push_str("- ~/.code-cli stores global configuration and state; it is not the project source directory.\n");
    prompt.push_str(&format!("- Platform: {}\n", std::env::consts::OS));
    let shell = if cfg!(windows) {
        if std::env::var("SHELL")
            .map(|s| s.contains("bash"))
            .unwrap_or(false)
        {
            "bash (Git Bash / MSYS2 - use Unix shell syntax, not Windows)"
        } else {
            "cmd.exe (Windows - use Windows commands, not Unix)"
        }
    } else {
        "bash"
    };
    prompt.push_str(&format!("- Shell: {}\n", shell));
    prompt.push_str("- Prefer dedicated file tools over shell for repository inspection: use Glob for filenames, Grep for content search, and Read for file contents.\n");
    prompt.push_str("- Keep each shell command to one operation. Do not combine pipes, redirection, command fallbacks, or multiple commands in a single Bash call.\n");
    prompt.push_str(
        "- Do not mix Windows cmd syntax with Unix shell syntax. Match the shell listed above.\n",
    );

    let agents_md_present = append_agents_file(cwd, &mut prompt);
    // The auto-persona is a fallback for projects without a curated AGENTS.md.
    // If the user has written AGENTS.md they have already declared the
    // persona/conventions explicitly and we must not contradict them.
    if !agents_md_present {
        append_project_persona(cwd, &mut prompt);
    }
    append_git_context(cwd, &mut prompt);
    append_language_instruction(language, &mut prompt);

    prompt
}

fn append_agents_file(cwd: &std::path::Path, prompt: &mut String) -> bool {
    const MAX_FILE_SIZE: usize = 10_240;
    let filename = "AGENTS.md";
    let path = cwd.join(filename);
    if !path.exists() {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let truncated = if raw.len() > MAX_FILE_SIZE {
        format!(
            "{}...(truncated)",
            &raw.chars().take(MAX_FILE_SIZE).collect::<String>()
        )
    } else {
        raw
    };
    let content = strip_session_lifecycle_sections(&truncated);
    prompt.push_str(&format!(
        "\nCodebase and user instructions are shown below. Be sure to adhere to these instructions. \
         IMPORTANT: These instructions OVERRIDE any default behavior and you MUST follow them exactly as written.\n\n\
         Contents of {} (project instructions):\n{}\n",
        filename, content
    ));
    true
}

/// Detected build/ecosystem signal at a project root. `name` is the human
/// label fed into the persona; `markers` are the marker filenames that were
/// actually present (so the LLM sees evidence, not a guess).
struct DetectedEcosystem {
    name: &'static str,
    markers: Vec<&'static str>,
}

/// Scan `cwd` for a small, fixed set of build/manifest marker files and
/// inject a "senior {ecosystem} engineer" persona block. Skipped entirely
/// when nothing matches — and the caller skips it when AGENTS.md is present.
fn append_project_persona(cwd: &std::path::Path, prompt: &mut String) {
    let detected = detect_ecosystems(cwd);
    let Some((primary, secondary)) = detected.split_first() else {
        return;
    };
    prompt.push_str("\n# Project context (auto-detected)\n");
    prompt.push_str(&format!(
        "- Primary ecosystem: {} (markers: {}).\n",
        primary.name,
        primary.markers.join(", ")
    ));
    if !secondary.is_empty() {
        let names: Vec<&'static str> = secondary.iter().map(|e| e.name).collect();
        prompt.push_str(&format!("- Also present: {}.\n", names.join(", ")));
    }
    prompt.push_str(&format!(
        "- Act as a senior {} engineer for this project. Apply {}-idiomatic \
         patterns, follow the conventions visible in the existing code, and \
         respect the project's build system and tooling.\n",
        primary.name, primary.name
    ));
    prompt.push_str(
        "- This persona was auto-detected from the project's build manifest. \
         An AGENTS.md placed at the project root overrides it.\n",
    );
}

/// Marker table is priority-ordered: the first matching row becomes the
/// primary persona. More specific signals (TypeScript before Node.js, Gradle
/// before Maven by alphabetic convention) intentionally precede broader ones.
fn detect_ecosystems(cwd: &std::path::Path) -> Vec<DetectedEcosystem> {
    const TABLE: &[(&str, &[&str])] = &[
        ("Rust", &["Cargo.toml"]),
        ("Go", &["go.mod"]),
        (
            "Java/Kotlin (Gradle)",
            &[
                "build.gradle",
                "build.gradle.kts",
                "settings.gradle",
                "settings.gradle.kts",
            ],
        ),
        ("Java (Maven)", &["pom.xml"]),
        ("TypeScript", &["tsconfig.json"]),
        ("Node.js", &["package.json"]),
        (
            "Python",
            &["pyproject.toml", "setup.py", "requirements.txt", "Pipfile"],
        ),
        ("Ruby", &["Gemfile"]),
        ("PHP", &["composer.json"]),
        ("Elixir", &["mix.exs"]),
        ("Swift", &["Package.swift"]),
        ("Dart/Flutter", &["pubspec.yaml"]),
        ("C/C++", &["CMakeLists.txt", "meson.build"]),
    ];
    let mut found = Vec::new();
    for (name, markers) in TABLE {
        let present: Vec<&'static str> = markers
            .iter()
            .copied()
            .filter(|m| cwd.join(m).exists())
            .collect();
        if !present.is_empty() {
            found.push(DetectedEcosystem {
                name,
                markers: present,
            });
        }
    }
    found
}

fn append_git_context(cwd: &std::path::Path, prompt: &mut String) {
    if !is_git_repository(cwd) {
        return;
    }
    prompt.push_str("\n- Git repository: yes\n");
    append_git_branch(cwd, prompt);
    append_git_status(cwd, prompt);
    append_recent_commits(cwd, prompt);
}

fn is_git_repository(cwd: &std::path::Path) -> bool {
    std::process::Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(cwd)
        .output()
        .is_ok_and(|output| output.status.success())
}

fn append_git_branch(cwd: &std::path::Path, prompt: &mut String) {
    let Ok(out) = std::process::Command::new("git")
        .args(["branch", "--show-current"])
        .current_dir(cwd)
        .output()
    else {
        return;
    };
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !branch.is_empty() {
        prompt.push_str(&format!("- Current branch: {}\n", branch));
    }
}

fn append_git_status(cwd: &std::path::Path, prompt: &mut String) {
    let Ok(out) = std::process::Command::new("git")
        .args(["status", "--porcelain", "--no-renames"])
        .current_dir(cwd)
        .output()
    else {
        return;
    };
    let status = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if status.is_empty() {
        prompt.push_str("- Working tree: clean\n");
    } else {
        let count = status.lines().count();
        prompt.push_str(&format!("- Working tree: {} uncommitted changes\n", count));
    }
}

fn append_recent_commits(cwd: &std::path::Path, prompt: &mut String) {
    let Ok(out) = std::process::Command::new("git")
        .args(["log", "--oneline", "-5", "--no-decorate"])
        .current_dir(cwd)
        .output()
    else {
        return;
    };
    let log = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if log.is_empty() {
        return;
    }
    prompt.push_str("\nRecent commits:\n");
    for line in log.lines() {
        prompt.push_str(&format!("  {}\n", line));
    }
}

fn append_language_instruction(language: &str, prompt: &mut String) {
    let trimmed = language.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("en") {
        return;
    }
    let name = language_display_name(trimmed);
    prompt.push_str(&format!("\nIMPORTANT: Always respond in {}.\n", name));
}

/// Map an ISO-639-1 / config language code to a human-readable name the LLM
/// will honour reliably. Unknown codes fall back to the code itself, which
/// modern LLMs handle well for major BCP-47 tags (e.g. `pt-BR`).
fn language_display_name(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "ko" => "Korean".to_string(),
        "ja" => "Japanese".to_string(),
        "zh" => "Chinese".to_string(),
        "es" => "Spanish".to_string(),
        "fr" => "French".to_string(),
        "de" => "German".to_string(),
        "it" => "Italian".to_string(),
        "pt" => "Portuguese".to_string(),
        "ru" => "Russian".to_string(),
        "vi" => "Vietnamese".to_string(),
        "id" => "Indonesian".to_string(),
        "ar" => "Arabic".to_string(),
        "hi" => "Hindi".to_string(),
        "tr" => "Turkish".to_string(),
        "th" => "Thai".to_string(),
        "nl" => "Dutch".to_string(),
        "pl" => "Polish".to_string(),
        "sv" => "Swedish".to_string(),
        "uk" => "Ukrainian".to_string(),
        "he" => "Hebrew".to_string(),
        other => format!("the language identified by code '{}'", other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_empty_emit_no_language_directive() {
        let mut prompt = String::new();
        append_language_instruction("en", &mut prompt);
        append_language_instruction("EN", &mut prompt);
        append_language_instruction("", &mut prompt);
        append_language_instruction("   ", &mut prompt);
        assert!(prompt.is_empty(), "english/empty must not inject directive");
    }

    #[test]
    fn known_codes_emit_human_readable_names() {
        let mut prompt = String::new();
        append_language_instruction("ko", &mut prompt);
        append_language_instruction("ja", &mut prompt);
        append_language_instruction("PT", &mut prompt);
        assert!(prompt.contains("Always respond in Korean."));
        assert!(prompt.contains("Always respond in Japanese."));
        assert!(prompt.contains("Always respond in Portuguese."));
    }

    #[test]
    fn unknown_code_falls_back_to_passthrough() {
        let mut prompt = String::new();
        append_language_instruction("eo", &mut prompt);
        assert!(prompt.contains("language identified by code 'eo'"));
    }

    fn write_marker(dir: &std::path::Path, name: &str) {
        std::fs::write(dir.join(name), "").expect("write marker fixture");
    }

    #[test]
    fn empty_project_emits_no_persona_block() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut prompt = String::new();
        append_project_persona(tmp.path(), &mut prompt);
        assert!(prompt.is_empty(), "no markers => no persona");
    }

    #[test]
    fn cargo_toml_yields_rust_persona() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_marker(tmp.path(), "Cargo.toml");
        let mut prompt = String::new();
        append_project_persona(tmp.path(), &mut prompt);
        assert!(prompt.contains("Primary ecosystem: Rust"));
        assert!(prompt.contains("senior Rust engineer"));
        assert!(prompt.contains("markers: Cargo.toml"));
    }

    #[test]
    fn pom_xml_yields_java_maven_persona() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_marker(tmp.path(), "pom.xml");
        let mut prompt = String::new();
        append_project_persona(tmp.path(), &mut prompt);
        assert!(prompt.contains("Primary ecosystem: Java (Maven)"));
        assert!(prompt.contains("senior Java (Maven) engineer"));
    }

    #[test]
    fn tsconfig_takes_priority_over_package_json_with_node_listed_secondary() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_marker(tmp.path(), "package.json");
        write_marker(tmp.path(), "tsconfig.json");
        let mut prompt = String::new();
        append_project_persona(tmp.path(), &mut prompt);
        assert!(prompt.contains("Primary ecosystem: TypeScript"));
        assert!(
            prompt.contains("Also present: Node.js"),
            "secondary ecosystems must be listed: prompt={prompt}"
        );
    }

    #[test]
    fn agents_md_present_skips_auto_persona_in_full_build() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_marker(tmp.path(), "Cargo.toml");
        std::fs::write(
            tmp.path().join("AGENTS.md"),
            "# Project agent\nCustom rules.",
        )
        .expect("write AGENTS.md fixture");

        let prompt = build_system_prompt(tmp.path(), "en");

        assert!(
            prompt.contains("Custom rules."),
            "explicit AGENTS.md must still be injected"
        );
        assert!(
            !prompt.contains("auto-detected"),
            "auto persona must be skipped when AGENTS.md is present: prompt={prompt}"
        );
    }

    #[test]
    fn auto_persona_runs_when_agents_md_missing() {
        let tmp = tempfile::tempdir().expect("tempdir");
        write_marker(tmp.path(), "Cargo.toml");
        let prompt = build_system_prompt(tmp.path(), "en");
        assert!(prompt.contains("auto-detected"));
        assert!(prompt.contains("senior Rust engineer"));
    }
}
