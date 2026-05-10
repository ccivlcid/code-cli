use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use code_cli_tools::ast_edit::AstEditTool;
use code_cli_tools::permissions::ApprovalMode;
use code_cli_tools::traits::{PermissionMode, Tool, ToolContext};
use serde_json::Value;

use crate::fixture::{
    Config, Fixture, FixtureResult, Operation, RealAstGrepSmoke, Report, Summary,
};

const AST_GREP_BIN_ENV: &str = "CODE_CLI_AST_GREP_BIN";
pub type BenchResult<T> = Result<T, Box<dyn std::error::Error>>;

pub async fn run() -> BenchResult<()> {
    let config = parse_args().map_err(|message| format!("argument error: {message}"))?;
    let root = normalize_root(&config.root)?;
    let fixtures_path = root.join(&config.fixtures);
    let fixtures = load_fixtures(&fixtures_path)?;
    let fake = crate::fake_ast_grep::compile_fake_ast_grep()?;
    let mut results = Vec::with_capacity(fixtures.len());

    for fixture in &fixtures {
        results.push(run_fixture(fixture, &fake.binary).await?);
    }

    let real_smoke = if config.real_ast_grep_smoke {
        Some(crate::real_ast_grep::run().await?)
    } else {
        None
    };
    let report = build_report(root, config.fixtures, results, real_smoke);
    write_report(&report, config.output.as_deref())?;
    if config.fail_on_miss && report.summary.failed_count > 0 {
        return Err(format!("{} refactor fixture(s) failed", report.summary.failed_count).into());
    }
    if config.fail_on_miss && real_smoke_failed(&report.real_ast_grep_smoke) {
        return Err("real ast-grep smoke failed".into());
    }
    Ok(())
}

async fn run_fixture(fixture: &Fixture, fake_bin: &Path) -> BenchResult<FixtureResult> {
    let started = Instant::now();
    let workdir = create_fixture_workdir(&fixture.id)?;
    write_fixture_files(&workdir, fixture)?;
    let before = read_expected_files(&workdir, fixture)?;
    let previous_env = env::var_os(AST_GREP_BIN_ENV);
    set_ast_grep_env(fake_bin);

    let (tool_output, mut failures) = run_operations(fixture, &workdir).await;

    restore_ast_grep_env(previous_env);
    failures.extend(check_file_expectations(&workdir, fixture, &before));
    let journal = code_cli_tools::edit_journal::read_all(&workdir);
    let changed_files = detect_changed_files(&workdir, fixture, &before)?;
    check_journal(fixture, &journal, &mut failures);
    let cargo_check_passed = if fixture.cargo_check {
        Some(run_cargo_check(&workdir, &mut failures))
    } else {
        None
    };

    let passed = failures.is_empty();
    cleanup_workdir(&workdir);
    Ok(FixtureResult {
        id: fixture.id.clone(),
        title: fixture.title.clone(),
        passed,
        elapsed_ms: elapsed_ms(started),
        changed_files,
        journal_entries: journal.len(),
        cargo_check_passed,
        failures,
        tool_output,
    })
}

fn parse_args() -> Result<Config, String> {
    let mut root = PathBuf::from(".");
    let mut fixtures = PathBuf::from("evals/refactor/fixtures.jsonl");
    let mut output = Some(PathBuf::from("evals/results/refactor-latest.json"));
    let mut fail_on_miss = false;
    let mut real_ast_grep_smoke = false;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = PathBuf::from(next_value(&mut args, "--root")?),
            "--fixtures" => fixtures = PathBuf::from(next_value(&mut args, "--fixtures")?),
            "--output" => output = Some(PathBuf::from(next_value(&mut args, "--output")?)),
            "--stdout" => output = None,
            "--fail-on-miss" => fail_on_miss = true,
            "--real-ast-grep-smoke" => real_ast_grep_smoke = true,
            "--help" | "-h" => return Err(help_text()),
            other => return Err(format!("unknown argument: {other}\n{}", help_text())),
        }
    }

    Ok(Config {
        root,
        fixtures,
        output,
        fail_on_miss,
        real_ast_grep_smoke,
    })
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn help_text() -> String {
    "usage: cargo run -p code-cli-tools --example refactor_bench -- \
        [--root <path>] [--fixtures <path>] [--output <path>|--stdout] \
        [--fail-on-miss] [--real-ast-grep-smoke]"
        .to_string()
}

fn normalize_root(root: &Path) -> BenchResult<PathBuf> {
    Ok(fs::canonicalize(root)
        .map_err(|error| format!("failed to resolve root '{}': {error}", root.display()))?)
}

fn load_fixtures(path: &Path) -> BenchResult<Vec<Fixture>> {
    let content = fs::read_to_string(path)
        .map_err(|error| format!("failed to read fixtures '{}': {error}", path.display()))?;
    let mut fixtures = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fixture = serde_json::from_str::<Fixture>(trimmed)
            .map_err(|error| format!("invalid fixture at line {}: {error}", index + 1))?;
        fixtures.push(fixture);
    }
    Ok(fixtures)
}

fn create_fixture_workdir(id: &str) -> BenchResult<PathBuf> {
    let workdir = env::temp_dir().join(format!("code-cli-refactor-{id}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&workdir)?;
    Ok(workdir)
}

fn write_fixture_files(workdir: &Path, fixture: &Fixture) -> BenchResult<()> {
    for file in &fixture.files {
        let path = workdir.join(&file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, &file.content)?;
    }
    Ok(())
}

fn read_expected_files(
    workdir: &Path,
    fixture: &Fixture,
) -> BenchResult<std::collections::BTreeMap<String, String>> {
    let mut files = std::collections::BTreeMap::new();
    for path in all_expected_paths(fixture) {
        files.insert(path.clone(), fs::read_to_string(workdir.join(path))?);
    }
    Ok(files)
}

fn all_expected_paths(fixture: &Fixture) -> Vec<String> {
    let mut paths = fixture.expected_changed_files.clone();
    paths.extend(fixture.expected_unchanged_files.clone());
    paths.sort();
    paths.dedup();
    paths
}

fn set_ast_grep_env(path: &Path) {
    // SAFETY: this benchmark uses a current-thread Tokio runtime, does not
    // spawn concurrent fixture tasks, and restores the variable immediately
    // after the AstEdit call. The override is only used to make the benchmark
    // deterministic without requiring a real ast-grep install.
    unsafe {
        env::set_var(AST_GREP_BIN_ENV, path);
    }
}

fn restore_ast_grep_env(previous: Option<OsString>) {
    // SAFETY: paired with `set_ast_grep_env`; see that function for the
    // single-threaded benchmark invariant.
    unsafe {
        if let Some(value) = previous {
            env::set_var(AST_GREP_BIN_ENV, value);
        } else {
            env::remove_var(AST_GREP_BIN_ENV);
        }
    }
}

async fn run_operations(fixture: &Fixture, workdir: &Path) -> (String, Vec<String>) {
    let operations = match fixture_operations(fixture) {
        Ok(operations) => operations,
        Err(error) => return (String::new(), vec![error]),
    };
    let mut outputs = Vec::with_capacity(operations.len());
    let mut failures = Vec::new();
    for (index, operation) in operations.iter().enumerate() {
        let result = AstEditTool
            .call(operation_input(operation), &tool_context(workdir))
            .await;
        let content = result.content().to_string();
        outputs.push(format!("operation {}: {}", index + 1, content));
        if result.is_error() {
            failures.push(format!(
                "AstEdit operation {} returned error: {}",
                index + 1,
                content
            ));
            break;
        }
    }
    (outputs.join("\n"), failures)
}

fn fixture_operations(fixture: &Fixture) -> Result<Vec<Operation>, String> {
    if !fixture.operations.is_empty() {
        return Ok(fixture.operations.clone());
    }
    let language = fixture
        .language
        .clone()
        .ok_or_else(|| format!("fixture {} is missing language", fixture.id))?;
    let pattern = fixture
        .pattern
        .clone()
        .ok_or_else(|| format!("fixture {} is missing pattern", fixture.id))?;
    let rewrite = fixture
        .rewrite
        .clone()
        .ok_or_else(|| format!("fixture {} is missing rewrite", fixture.id))?;
    let paths = fixture
        .paths
        .clone()
        .ok_or_else(|| format!("fixture {} is missing paths", fixture.id))?;
    Ok(vec![Operation {
        language,
        pattern,
        rewrite,
        paths,
    }])
}

fn operation_input(operation: &Operation) -> Value {
    serde_json::json!({
        "language": operation.language,
        "pattern": operation.pattern,
        "rewrite": operation.rewrite,
        "paths": operation.paths,
        "dry_run": false,
    })
}

fn tool_context(workdir: &Path) -> ToolContext {
    ToolContext {
        cwd: workdir.to_path_buf(),
        session_id: "refactor-bench".to_string(),
        permission_mode: PermissionMode::Bypass,
        session_allowed: vec![],
        disabled_tools: vec![],
        allowed_tools: None,
        read_files: vec![],
        turn_id: Some("refactor-bench-turn".to_string()),
        approval_mode: ApprovalMode::Off,
        progress: None,
        permission_tx: None,
        ask_user_tx: None,
    }
}

fn check_file_expectations(
    workdir: &Path,
    fixture: &Fixture,
    before: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut failures = Vec::new();
    check_changed_files(workdir, fixture, before, &mut failures);
    check_unchanged_files(workdir, fixture, before, &mut failures);
    check_content_rules(workdir, fixture, &mut failures);
    failures
}

fn check_changed_files(
    workdir: &Path,
    fixture: &Fixture,
    before: &std::collections::BTreeMap<String, String>,
    failures: &mut Vec<String>,
) {
    for path in &fixture.expected_changed_files {
        match fs::read_to_string(workdir.join(path)) {
            Ok(after) if before.get(path) != Some(&after) => {}
            Ok(_) => failures.push(format!("expected {path} to change")),
            Err(error) => failures.push(format!("failed to read changed file {path}: {error}")),
        }
    }
}

fn check_unchanged_files(
    workdir: &Path,
    fixture: &Fixture,
    before: &std::collections::BTreeMap<String, String>,
    failures: &mut Vec<String>,
) {
    for path in &fixture.expected_unchanged_files {
        match fs::read_to_string(workdir.join(path)) {
            Ok(after) if before.get(path) == Some(&after) => {}
            Ok(_) => failures.push(format!("expected {path} to remain unchanged")),
            Err(error) => failures.push(format!("failed to read unchanged file {path}: {error}")),
        }
    }
}

fn check_content_rules(workdir: &Path, fixture: &Fixture, failures: &mut Vec<String>) {
    for check in &fixture.checks {
        let path = workdir.join(&check.path);
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) => {
                failures.push(format!("failed to read check file {}: {error}", check.path));
                continue;
            }
        };
        for needle in &check.must_contain {
            if !content.contains(needle) {
                failures.push(format!("{} does not contain {:?}", check.path, needle));
            }
        }
        for needle in &check.must_not_contain {
            if content.contains(needle) {
                failures.push(format!("{} unexpectedly contains {:?}", check.path, needle));
            }
        }
    }
}

fn detect_changed_files(
    workdir: &Path,
    fixture: &Fixture,
    before: &std::collections::BTreeMap<String, String>,
) -> BenchResult<Vec<String>> {
    let mut changed = Vec::new();
    for path in all_expected_paths(fixture) {
        let after = fs::read_to_string(workdir.join(&path))?;
        if before.get(&path) != Some(&after) {
            changed.push(path);
        }
    }
    Ok(changed)
}

fn check_journal(
    fixture: &Fixture,
    journal: &[code_cli_tools::edit_journal::EditEntry],
    failures: &mut Vec<String>,
) {
    let mut paths: Vec<String> = journal
        .iter()
        .map(|entry| normalize_slash(&entry.path))
        .collect();
    paths.sort();
    paths.dedup();
    let mut expected = fixture.expected_changed_files.clone();
    expected.sort();
    if paths != expected {
        failures.push(format!(
            "journal paths mismatch: got {paths:?}, expected {expected:?}"
        ));
    }
    for entry in journal {
        if entry.before_content.is_none() {
            failures.push(format!(
                "journal entry {} has no before_content",
                entry.path
            ));
        }
    }
}

fn run_cargo_check(workdir: &Path, failures: &mut Vec<String>) -> bool {
    let output = Command::new("cargo")
        .arg("check")
        .arg("--quiet")
        .current_dir(workdir)
        .output();
    match output {
        Ok(output) if output.status.success() => true,
        Ok(output) => {
            failures.push(format!(
                "cargo check failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
            false
        }
        Err(error) => {
            failures.push(format!("failed to run cargo check: {error}"));
            false
        }
    }
}

fn cleanup_workdir(workdir: &Path) {
    let _ = fs::remove_dir_all(workdir);
}

fn normalize_slash(path: &str) -> String {
    path.replace('\\', "/")
}

fn build_report(
    root: PathBuf,
    fixture_file: PathBuf,
    fixtures: Vec<FixtureResult>,
    real_ast_grep_smoke: Option<RealAstGrepSmoke>,
) -> Report {
    let passed_count = fixtures.iter().filter(|result| result.passed).count();
    let fixture_count = fixtures.len();
    Report {
        metric: "refactor_ast_edit".to_string(),
        generated_unix_secs: unix_secs_now(),
        root: root.display().to_string(),
        fixture_file: fixture_file.display().to_string(),
        summary: Summary {
            fixture_count,
            passed_count,
            failed_count: fixture_count.saturating_sub(passed_count),
            pass_rate: rate(passed_count, fixture_count),
            mean_elapsed_ms: mean_by(&fixtures, |item| item.elapsed_ms),
        },
        fixtures,
        real_ast_grep_smoke,
    }
}

fn real_smoke_failed(smoke: &Option<RealAstGrepSmoke>) -> bool {
    smoke
        .as_ref()
        .is_some_and(|result| result.enabled && result.status == "failed")
}

fn write_report(report: &Report, output: Option<&Path>) -> BenchResult<()> {
    let json = serde_json::to_string_pretty(report)?;
    if let Some(path) = output {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, json)?;
        println!("wrote {}", path.display());
    } else {
        println!("{json}");
    }
    Ok(())
}

fn mean_by<T>(items: &[T], value: impl Fn(&T) -> f64) -> f64 {
    if items.is_empty() {
        return 0.0;
    }
    let sum: f64 = items.iter().map(value).sum();
    sum / items.len() as f64
}

fn rate(count: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        count as f64 / total as f64
    }
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn unix_secs_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}
