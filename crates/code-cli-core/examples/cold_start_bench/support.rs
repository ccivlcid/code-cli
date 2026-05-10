use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use code_cli_core::query::ResponseMetrics;
use serde::Serialize;

pub const DEFAULT_ITERATIONS: usize = 5;
pub const DEFAULT_OUTPUT: &str = "evals/results/cold-start-latest.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    Text,
    Glob,
    Graph,
}

impl Scenario {
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "text" => Ok(Self::Text),
            "glob" => Ok(Self::Glob),
            "graph" => Ok(Self::Graph),
            other => Err(anyhow!("unknown scenario: {other}")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Glob => "glob",
            Self::Graph => "graph",
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::Text => "say hi",
            Self::Glob => "list rust files",
            Self::Graph => "where is Engine::submit",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub root: PathBuf,
    pub output: PathBuf,
    pub iterations: usize,
    pub scenarios: Vec<Scenario>,
    pub sample: Option<Scenario>,
    pub reuse_index: bool,
}

impl Options {
    pub fn parse(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self::default();
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--sample" => options.sample = Some(read_scenario(&mut args, "--sample")?),
                "--scenario" => options.scenarios = read_scenarios(&mut args)?,
                "--root" => options.root = PathBuf::from(read_value(&mut args, "--root")?),
                "--output" => options.output = PathBuf::from(read_value(&mut args, "--output")?),
                "--iterations" => options.iterations = read_iterations(&mut args)?,
                "--reuse-index" => options.reuse_index = true,
                "-h" | "--help" => return Err(anyhow!(usage())),
                other => return Err(anyhow!("unknown argument: {other}\n{}", usage())),
            }
        }
        Ok(options)
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            output: PathBuf::from(DEFAULT_OUTPUT),
            iterations: DEFAULT_ITERATIONS,
            scenarios: vec![Scenario::Text, Scenario::Glob, Scenario::Graph],
            sample: None,
            reuse_index: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BenchmarkReport {
    pub metric: &'static str,
    pub provider: &'static str,
    pub model: &'static str,
    pub iterations: usize,
    pub root: String,
    pub scenarios: Vec<ScenarioSummary>,
    pub samples: Vec<SampleReport>,
}

#[derive(Debug, Serialize)]
pub struct ScenarioSummary {
    pub scenario: Scenario,
    pub sample_count: usize,
    pub first_event_best_ms: Option<u64>,
    pub first_event_mean_ms: Option<f64>,
    pub first_event_median_ms: Option<u64>,
    pub turn_complete_best_ms: Option<u64>,
    pub child_wall_best_ms: u64,
    pub child_wall_mean_ms: f64,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct SampleReport {
    pub scenario: Scenario,
    pub prompt: String,
    pub engine_ready_ms: u64,
    pub first_event_ms: Option<u64>,
    pub first_event_kind: Option<String>,
    pub turn_complete_ms: Option<u64>,
    pub child_wall_ms: Option<u64>,
    pub event_count: usize,
    pub metrics: Option<ResponseMetrics>,
}

fn read_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    args.next()
        .ok_or_else(|| anyhow!("{flag} requires a value"))
}

fn read_scenario(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<Scenario> {
    Scenario::parse(&read_value(args, flag)?)
}

fn read_scenarios(args: &mut impl Iterator<Item = String>) -> Result<Vec<Scenario>> {
    let raw = read_value(args, "--scenario")?;
    if raw == "all" {
        return Ok(vec![Scenario::Text, Scenario::Glob, Scenario::Graph]);
    }
    raw.split(',').map(Scenario::parse).collect()
}

fn read_iterations(args: &mut impl Iterator<Item = String>) -> Result<usize> {
    let raw = read_value(args, "--iterations")?;
    let iterations = raw.parse::<usize>().context("invalid --iterations value")?;
    if iterations == 0 {
        return Err(anyhow!("--iterations must be greater than zero"));
    }
    Ok(iterations)
}

fn usage() -> &'static str {
    "usage: cold_start_bench [--root PATH] [--output PATH] [--iterations N] [--scenario all|text|glob|graph] [--reuse-index]"
}

pub fn summarize_all(scenarios: &[Scenario], samples: &[SampleReport]) -> Vec<ScenarioSummary> {
    scenarios
        .iter()
        .map(|scenario| summarize_scenario(*scenario, samples))
        .collect()
}

fn summarize_scenario(scenario: Scenario, samples: &[SampleReport]) -> ScenarioSummary {
    let matching = samples
        .iter()
        .filter(|sample| sample.scenario == scenario)
        .collect::<Vec<_>>();
    let first = matching
        .iter()
        .filter_map(|sample| sample.first_event_ms)
        .collect::<Vec<_>>();
    let complete = matching
        .iter()
        .filter_map(|sample| sample.turn_complete_ms)
        .collect::<Vec<_>>();
    let wall = matching
        .iter()
        .filter_map(|sample| sample.child_wall_ms)
        .collect::<Vec<_>>();
    ScenarioSummary {
        scenario,
        sample_count: matching.len(),
        first_event_best_ms: min_value(&first),
        first_event_mean_ms: mean_value(&first),
        first_event_median_ms: median_value(first),
        turn_complete_best_ms: min_value(&complete),
        child_wall_best_ms: min_value(&wall).unwrap_or(0),
        child_wall_mean_ms: mean_value(&wall).unwrap_or(0.0),
    }
}

fn min_value(values: &[u64]) -> Option<u64> {
    values.iter().copied().min()
}

fn mean_value(values: &[u64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let sum = values.iter().sum::<u64>() as f64;
    Some(sum / values.len() as f64)
}

fn median_value(mut values: Vec<u64>) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    Some(values[values.len() / 2])
}

pub fn write_report(output: &Path, report: &BenchmarkReport) -> Result<()> {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create output directory {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(report)?;
    std::fs::write(output, json).with_context(|| format!("write {}", output.display()))
}

pub fn absolute_path(path: &Path) -> Result<PathBuf> {
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    candidate
        .canonicalize()
        .with_context(|| format!("canonicalize {}", candidate.display()))
}

pub fn display_path(path: &Path) -> String {
    path.display()
        .to_string()
        .trim_start_matches("\\\\?\\")
        .to_string()
}

pub fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub fn stdout_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

pub fn stderr_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}
