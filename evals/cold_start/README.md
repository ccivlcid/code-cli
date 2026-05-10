# Cold Start Benchmark

This benchmark measures code-cli startup responsiveness without API keys.

It uses `crates/code-cli-core/examples/cold_start_bench.rs`, which runs a controller
process that repeatedly spawns fresh child processes of the same benchmark
binary. Each child constructs a real `Engine` with a deterministic fake provider
and records:

- `engine_ready_ms`: process main start to initialized engine.
- `first_event_ms`: submit call to first visible `TextDelta`, `ThinkingDelta`,
  `ToolStart`, or `Error` event.
- `turn_complete_ms`: submit call to `TurnComplete`.
- `child_wall_ms`: parent-observed fresh child process wall time.

## Run

PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/bench/cold-start.ps1 -Iterations 5
```

Bash:

```bash
bash scripts/bench/cold-start.sh --iterations 5
```

The default output is `evals/results/cold-start-latest.json`, which is ignored
by git.

## Scenarios

| Scenario | Prompt | What it exercises |
|---|---|---|
| `text` | `say hi` | Minimal text-only turn. |
| `glob` | `list rust files` | First tool-start path plus `Glob` execution. |
| `graph` | `where is Engine::submit` | First tool-start path plus `GraphQuery` execution. |

Use `--scenario text`, `--scenario glob`, `--scenario graph`, or the default
`--scenario all`.

By default, graph samples remove the generated `.code-cli/index` directory before
running so `turn_complete_ms` reflects cold graph work. Pass `--reuse-index` for
warm-index comparison.
