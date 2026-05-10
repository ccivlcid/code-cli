use std::collections::VecDeque;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use async_trait::async_trait;
use code_cli_core::query::TurnEvent;
use code_cli_core::{AppConfig, Engine};
use code_cli_index::GraphHandle;
use code_cli_provider::{
    CompletionRequest, LlmProvider, ProviderError, StopReason, StreamEvent, StreamResult,
};
use code_cli_tools::{GraphQueryTool, ToolRegistry};

#[path = "cold_start_bench/support.rs"]
mod support;

use support::{
    BenchmarkReport, Options, SampleReport, Scenario, absolute_path, display_path, duration_ms,
    stderr_text, stdout_text, summarize_all, write_report,
};

struct ScriptedProvider {
    scripts: Mutex<VecDeque<Vec<StreamEvent>>>,
}

impl ScriptedProvider {
    fn new(scenario: Scenario) -> Self {
        Self {
            scripts: Mutex::new(VecDeque::from(scripts_for(scenario))),
        }
    }
}

#[async_trait]
impl LlmProvider for ScriptedProvider {
    fn name(&self) -> &str {
        "cold-start-fake"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> std::result::Result<StreamResult, ProviderError> {
        let events = self
            .scripts
            .lock()
            .map_err(|_| ProviderError::Other("script lock poisoned".to_string()))?
            .pop_front()
            .unwrap_or_else(exhausted_script);
        Ok(Box::pin(futures::stream::iter(events.into_iter().map(Ok))))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let process_started = Instant::now();
    let options = Options::parse(std::env::args().skip(1))?;
    if let Some(scenario) = options.sample {
        let sample = run_sample(
            &options.root,
            scenario,
            options.reuse_index,
            process_started,
        )
        .await?;
        println!("{}", serde_json::to_string(&sample)?);
        return Ok(());
    }
    run_controller(options).await
}

async fn run_controller(options: Options) -> Result<()> {
    let root = absolute_path(&options.root)?;
    let mut samples = Vec::new();
    for scenario in &options.scenarios {
        for _ in 0..options.iterations {
            samples.push(run_child_sample(&root, *scenario, options.reuse_index)?);
        }
    }
    let report = BenchmarkReport {
        metric: "cold_start_to_first_response",
        provider: "deterministic_fake",
        model: "cold-start-fake",
        iterations: options.iterations,
        root: display_path(&root),
        scenarios: summarize_all(&options.scenarios, &samples),
        samples,
    };
    write_report(&options.output, &report)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn run_child_sample(root: &Path, scenario: Scenario, reuse_index: bool) -> Result<SampleReport> {
    let exe = std::env::current_exe().context("resolve current benchmark executable")?;
    let started = Instant::now();
    let output = Command::new(exe)
        .arg("--sample")
        .arg(scenario.as_str())
        .arg("--root")
        .arg(root)
        .args(reuse_index.then_some("--reuse-index"))
        .output()
        .context("run cold-start sample child")?;
    let child_wall_ms = duration_ms(started.elapsed());
    if !output.status.success() {
        return Err(anyhow!("sample failed: {}", stderr_text(&output.stderr)));
    }
    let mut sample: SampleReport = serde_json::from_slice(&output.stdout)
        .with_context(|| format!("parse child JSON: {}", stdout_text(&output.stdout)))?;
    sample.child_wall_ms = Some(child_wall_ms);
    Ok(sample)
}

async fn run_sample(
    root: &Path,
    scenario: Scenario,
    reuse_index: bool,
    process_started: Instant,
) -> Result<SampleReport> {
    let root = absolute_path(root)?;
    if scenario == Scenario::Graph && !reuse_index {
        clear_generated_index(&root)?;
    }
    std::env::set_current_dir(&root).context("set benchmark cwd")?;

    let graph_handle = Arc::new(GraphHandle::new(root.clone()));
    let registry = registry(graph_handle.clone());
    let config = benchmark_config();
    let mut engine = Engine::new(
        Arc::new(ScriptedProvider::new(scenario)),
        Arc::new(registry),
        &config,
        root,
    );
    engine.attach_graph(graph_handle);
    let engine_ready_ms = duration_ms(process_started.elapsed());
    collect_sample_events(engine, scenario, engine_ready_ms).await
}

async fn collect_sample_events(
    engine: Engine,
    scenario: Scenario,
    engine_ready_ms: u64,
) -> Result<SampleReport> {
    let submitted_at = Instant::now();
    let (mut rx, _) = engine.submit(scenario.prompt());
    let mut sample = empty_sample(scenario, engine_ready_ms);
    while let Some(event) = recv_turn_event(&mut rx).await? {
        sample.event_count += 1;
        record_first_event(&event, submitted_at, &mut sample);
        if let TurnEvent::TurnComplete { metrics, .. } = event {
            sample.turn_complete_ms = Some(duration_ms(submitted_at.elapsed()));
            sample.metrics = Some(metrics);
            break;
        }
    }
    Ok(sample)
}

fn empty_sample(scenario: Scenario, engine_ready_ms: u64) -> SampleReport {
    SampleReport {
        scenario,
        prompt: scenario.prompt().to_string(),
        engine_ready_ms,
        first_event_ms: None,
        first_event_kind: None,
        turn_complete_ms: None,
        child_wall_ms: None,
        event_count: 0,
        metrics: None,
    }
}

fn benchmark_config() -> AppConfig {
    let mut config = AppConfig::default();
    config.provider.anthropic.model = "cold-start-fake".to_string();
    config
}

fn registry(graph_handle: Arc<GraphHandle>) -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    registry.register(code_cli_tools::glob::GlobTool);
    registry.register(GraphQueryTool::new(graph_handle));
    registry
}

async fn recv_turn_event(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
) -> Result<Option<TurnEvent>> {
    tokio::time::timeout(Duration::from_secs(60), rx.recv())
        .await
        .map_err(|_| anyhow!("timed out waiting for turn event"))
}

fn record_first_event(event: &TurnEvent, submitted_at: Instant, sample: &mut SampleReport) {
    if sample.first_event_ms.is_some() {
        return;
    }
    if let Some(kind) = first_visible_event_kind(event) {
        sample.first_event_ms = Some(duration_ms(submitted_at.elapsed()));
        sample.first_event_kind = Some(kind.to_string());
    }
}

fn first_visible_event_kind(event: &TurnEvent) -> Option<&'static str> {
    match event {
        TurnEvent::TextDelta(_) => Some("text_delta"),
        TurnEvent::ThinkingDelta(_) => Some("thinking_delta"),
        TurnEvent::ToolStart { .. } => Some("tool_start"),
        TurnEvent::Error(_) => Some("error"),
        _ => None,
    }
}

fn scripts_for(scenario: Scenario) -> Vec<Vec<StreamEvent>> {
    match scenario {
        Scenario::Text => vec![final_text("hi")],
        Scenario::Glob => vec![glob_tool_turn(), final_text("listed rust files")],
        Scenario::Graph => vec![graph_tool_turn(), final_text("located Engine::submit")],
    }
}

fn glob_tool_turn() -> Vec<StreamEvent> {
    tool_turn(
        "glob_1",
        "Glob",
        serde_json::json!({ "pattern": "**/*.rs" }),
    )
}

fn graph_tool_turn() -> Vec<StreamEvent> {
    tool_turn(
        "graph_1",
        "GraphQuery",
        serde_json::json!({ "query": "Engine::submit", "edge_traversal": 0, "limit": 5 }),
    )
}

fn tool_turn(id: &str, name: &str, input: serde_json::Value) -> Vec<StreamEvent> {
    vec![
        StreamEvent::ToolUseComplete {
            id: id.to_string(),
            name: name.to_string(),
            input,
        },
        StreamEvent::MessageStop {
            stop_reason: StopReason::ToolUse,
        },
    ]
}

fn final_text(text: &str) -> Vec<StreamEvent> {
    vec![
        StreamEvent::TextDelta {
            text: text.to_string(),
        },
        StreamEvent::Usage(code_cli_provider::TokenUsage {
            input_tokens: 10,
            output_tokens: 2,
            cache_read_tokens: None,
            cache_creation_tokens: None,
        }),
        StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn,
        },
    ]
}

fn exhausted_script() -> Vec<StreamEvent> {
    vec![StreamEvent::Error(
        "cold-start fake provider exhausted".to_string(),
    )]
}

fn clear_generated_index(root: &Path) -> Result<()> {
    let index_dir = root.join(".code-cli").join("index");
    if !index_dir.starts_with(root) {
        return Err(anyhow!("refusing to remove index outside root"));
    }
    if index_dir.exists() {
        std::fs::remove_dir_all(&index_dir)
            .with_context(|| format!("remove generated index {}", index_dir.display()))?;
    }
    Ok(())
}
