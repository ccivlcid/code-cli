use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use code_cli_index::GraphHandle;
use code_cli_index::crawl::{CrawledFile, collect_files};
use serde::{Deserialize, Serialize};

type BenchResult<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Config {
    root: PathBuf,
    fixtures: PathBuf,
    output: Option<PathBuf>,
    fail_on_miss: bool,
    clean_index: bool,
}

#[derive(Debug, Deserialize)]
struct Fixture {
    id: String,
    query: String,
    expected_name: String,
    expected_kind: Option<String>,
    expected_file: String,
    expected_line: Option<usize>,
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct Candidate {
    name: String,
    kind: String,
    file: String,
    line: usize,
    signature: String,
}

#[derive(Debug, Serialize)]
struct GrepBaseline {
    elapsed_ms: f64,
    scanned_files: usize,
    matched_files: usize,
    textual_matches: usize,
    matched_file_context_chars: usize,
    approx_matched_file_tokens: usize,
}

#[derive(Debug, Serialize)]
struct FixtureResult {
    id: String,
    query: String,
    passed: bool,
    rank: Option<usize>,
    graph_elapsed_ms: f64,
    graph_candidate_count: usize,
    graph_response_chars: usize,
    approx_graph_response_tokens: usize,
    expected_file: String,
    expected_line: Option<usize>,
    candidates: Vec<Candidate>,
    grep_baseline: GrepBaseline,
}

#[derive(Debug, Serialize)]
struct Summary {
    fixture_count: usize,
    passed_count: usize,
    failed_count: usize,
    pass_rate: f64,
    graph_build_ms: f64,
    indexed_code_nodes: usize,
    indexed_source_files: usize,
    mean_graph_query_ms: f64,
    mean_grep_scan_ms: f64,
    mean_graph_response_tokens: f64,
    mean_grep_matched_file_tokens: f64,
}

#[derive(Debug, Serialize)]
struct Report {
    metric: String,
    generated_unix_secs: u64,
    root: String,
    fixture_file: String,
    summary: Summary,
    fixtures: Vec<FixtureResult>,
}

#[tokio::main]
async fn main() -> BenchResult<()> {
    let config = parse_args().map_err(|message| format!("argument error: {message}"))?;
    let root = normalize_root(&config.root)?;
    let fixtures = load_fixtures(&config.fixtures)?;
    let (source_files, _) = collect_files(&root);
    let (graph, graph_build_ms) = build_graph(&root, config.clean_index).await?;

    let mut results = Vec::with_capacity(fixtures.len());
    for fixture in &fixtures {
        results.push(run_fixture(&graph, &source_files, &root, fixture));
    }

    let report = build_report(
        root,
        config.fixtures,
        graph_build_ms,
        graph.len(),
        source_files.len(),
        results,
    );
    write_report(&report, config.output.as_deref())?;
    if config.fail_on_miss && report.summary.failed_count > 0 {
        return Err(format!(
            "{} locate-symbol fixture(s) failed",
            report.summary.failed_count
        )
        .into());
    }
    Ok(())
}

async fn build_graph(
    root: &Path,
    clean_index: bool,
) -> BenchResult<(Arc<code_cli_index::Graph>, f64)> {
    if clean_index {
        clear_generated_index(root)?;
    }

    let build_start = Instant::now();
    let handle = Arc::new(GraphHandle::new(root.to_path_buf()));
    let _ = handle.force_rebuild().await?;
    let graph = match handle.try_get_ready() {
        Some(graph) => graph,
        None => handle.ensure().await?,
    };
    Ok((graph, elapsed_ms(build_start)))
}

fn parse_args() -> Result<Config, String> {
    let mut root = PathBuf::from(".");
    let mut fixtures = PathBuf::from("evals/locate_symbol/fixtures.jsonl");
    let mut output = Some(PathBuf::from("evals/results/locate-symbol-latest.json"));
    let mut fail_on_miss = false;
    let mut clean_index = true;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = PathBuf::from(next_value(&mut args, "--root")?),
            "--fixtures" => fixtures = PathBuf::from(next_value(&mut args, "--fixtures")?),
            "--output" => output = Some(PathBuf::from(next_value(&mut args, "--output")?)),
            "--stdout" => output = None,
            "--fail-on-miss" => fail_on_miss = true,
            "--reuse-index" => clean_index = false,
            "--help" | "-h" => return Err(help_text()),
            other => return Err(format!("unknown argument: {other}\n{}", help_text())),
        }
    }

    Ok(Config {
        root,
        fixtures,
        output,
        fail_on_miss,
        clean_index,
    })
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn help_text() -> String {
    "usage: cargo run -p code-cli-index --example locate_symbol_bench -- \
        [--root <path>] [--fixtures <path>] [--output <path>|--stdout] \
        [--fail-on-miss] [--reuse-index]"
        .to_string()
}

fn normalize_root(root: &Path) -> BenchResult<PathBuf> {
    let canonical = fs::canonicalize(root)
        .map_err(|error| format!("failed to resolve root '{}': {error}", root.display()))?;
    Ok(canonical)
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

fn clear_generated_index(root: &Path) -> BenchResult<()> {
    let index_dir = root.join(".code-cli").join("index");
    if !index_dir.exists() {
        return Ok(());
    }
    fs::remove_dir_all(&index_dir).map_err(|error| -> Box<dyn std::error::Error> {
        format!(
            "failed to remove generated index '{}': {error}",
            index_dir.display()
        )
        .into()
    })
}

fn run_fixture(
    graph: &code_cli_index::Graph,
    source_files: &[CrawledFile],
    root: &Path,
    fixture: &Fixture,
) -> FixtureResult {
    let graph_start = Instant::now();
    let candidates = find_candidates(graph, fixture);
    let graph_elapsed_ms = elapsed_ms(graph_start);
    let rank = candidates
        .iter()
        .position(|candidate| candidate_matches(candidate, fixture))
        .map(|index| index + 1);
    let graph_response_chars = serde_json::to_string(&candidates)
        .map(|json| json.len())
        .unwrap_or_default();

    FixtureResult {
        id: fixture.id.clone(),
        query: fixture.query.clone(),
        passed: rank.is_some(),
        rank,
        graph_elapsed_ms,
        graph_candidate_count: candidates.len(),
        graph_response_chars,
        approx_graph_response_tokens: approx_tokens(graph_response_chars),
        expected_file: fixture.expected_file.clone(),
        expected_line: fixture.expected_line,
        candidates,
        grep_baseline: run_grep_baseline(source_files, root, &fixture.query),
    }
}

fn find_candidates(graph: &code_cli_index::Graph, fixture: &Fixture) -> Vec<Candidate> {
    let limit = fixture.limit.unwrap_or(20);
    graph
        .find(&fixture.query, &[], limit)
        .into_iter()
        .filter_map(|result| match result {
            code_cli_index::graph::FindResult::Code(node) => Some(Candidate {
                name: node.name.clone(),
                kind: format!("{:?}", node.kind),
                file: node.path.clone(),
                line: node.line,
                signature: node.signature.clone(),
            }),
            code_cli_index::graph::FindResult::Policy(_) => None,
        })
        .collect()
}

fn candidate_matches(candidate: &Candidate, fixture: &Fixture) -> bool {
    if candidate.name != fixture.expected_name || candidate.file != fixture.expected_file {
        return false;
    }
    if fixture
        .expected_kind
        .as_deref()
        .is_some_and(|kind| candidate.kind != kind)
    {
        return false;
    }
    if fixture
        .expected_line
        .is_some_and(|line| candidate.line != line)
    {
        return false;
    }
    true
}

fn run_grep_baseline(source_files: &[CrawledFile], root: &Path, query: &str) -> GrepBaseline {
    let start = Instant::now();
    let mut matched_files = 0usize;
    let mut textual_matches = 0usize;
    let mut matched_file_context_chars = 0usize;

    for file in source_files {
        let Ok(content) = fs::read_to_string(root.join(&file.rel_path)) else {
            continue;
        };
        let matches = content.matches(query).count();
        if matches == 0 {
            continue;
        }
        matched_files += 1;
        textual_matches += matches;
        matched_file_context_chars += content.len();
    }

    GrepBaseline {
        elapsed_ms: elapsed_ms(start),
        scanned_files: source_files.len(),
        matched_files,
        textual_matches,
        matched_file_context_chars,
        approx_matched_file_tokens: approx_tokens(matched_file_context_chars),
    }
}

fn build_report(
    root: PathBuf,
    fixture_file: PathBuf,
    graph_build_ms: f64,
    indexed_code_nodes: usize,
    indexed_source_files: usize,
    fixtures: Vec<FixtureResult>,
) -> Report {
    let passed_count = fixtures.iter().filter(|result| result.passed).count();
    let fixture_count = fixtures.len();
    Report {
        metric: "locate_symbol".to_string(),
        generated_unix_secs: unix_secs_now(),
        root: root.display().to_string(),
        fixture_file: fixture_file.display().to_string(),
        summary: Summary {
            fixture_count,
            passed_count,
            failed_count: fixture_count.saturating_sub(passed_count),
            pass_rate: rate(passed_count, fixture_count),
            graph_build_ms,
            indexed_code_nodes,
            indexed_source_files,
            mean_graph_query_ms: mean_by(&fixtures, |item| item.graph_elapsed_ms),
            mean_grep_scan_ms: mean_by(&fixtures, |item| item.grep_baseline.elapsed_ms),
            mean_graph_response_tokens: mean_by(&fixtures, |item| {
                item.approx_graph_response_tokens as f64
            }),
            mean_grep_matched_file_tokens: mean_by(&fixtures, |item| {
                item.grep_baseline.approx_matched_file_tokens as f64
            }),
        },
        fixtures,
    }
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

fn approx_tokens(chars: usize) -> usize {
    chars.saturating_add(3) / 4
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
