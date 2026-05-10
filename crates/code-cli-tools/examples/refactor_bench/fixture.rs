use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub struct Config {
    pub root: PathBuf,
    pub fixtures: PathBuf,
    pub output: Option<PathBuf>,
    pub fail_on_miss: bool,
    pub real_ast_grep_smoke: bool,
}

#[derive(Debug, Deserialize)]
pub struct Fixture {
    pub id: String,
    pub title: String,
    pub language: Option<String>,
    pub pattern: Option<String>,
    pub rewrite: Option<String>,
    pub paths: Option<Vec<String>>,
    #[serde(default)]
    pub operations: Vec<Operation>,
    pub files: Vec<FixtureFile>,
    pub checks: Vec<FileCheck>,
    pub expected_changed_files: Vec<String>,
    pub expected_unchanged_files: Vec<String>,
    #[serde(default)]
    pub cargo_check: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Operation {
    pub language: String,
    pub pattern: String,
    pub rewrite: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct FileCheck {
    pub path: String,
    #[serde(default)]
    pub must_contain: Vec<String>,
    #[serde(default)]
    pub must_not_contain: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FixtureResult {
    pub id: String,
    pub title: String,
    pub passed: bool,
    pub elapsed_ms: f64,
    pub changed_files: Vec<String>,
    pub journal_entries: usize,
    pub cargo_check_passed: Option<bool>,
    pub failures: Vec<String>,
    pub tool_output: String,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub fixture_count: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub pass_rate: f64,
    pub mean_elapsed_ms: f64,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub metric: String,
    pub generated_unix_secs: u64,
    pub root: String,
    pub fixture_file: String,
    pub summary: Summary,
    pub fixtures: Vec<FixtureResult>,
    pub real_ast_grep_smoke: Option<RealAstGrepSmoke>,
}

#[derive(Debug, Serialize)]
pub struct RealAstGrepSmoke {
    pub enabled: bool,
    pub status: String,
    pub passed: bool,
    pub binary: Option<String>,
    pub elapsed_ms: f64,
    pub changed_files: Vec<String>,
    pub journal_entries: usize,
    pub message: String,
}
