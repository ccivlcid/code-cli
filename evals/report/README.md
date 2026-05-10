# Unified Eval Report

The unified local report runner executes code-cli's no-API-key validation suite
and writes both JSON and Markdown outputs under `evals/results/`.

Run on Windows:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1
```

Run from a Bash-like shell when PowerShell is installed:

```bash
bash scripts/bench/all.sh
```

Fast smoke run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 \
  -ColdStartIterations 1 \
  -ColdStartScenario text
```

Release-style local run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 \
  -ColdStartIterations 5 \
  -ColdStartScenario all
```

## Suites

| Suite | Weight | What it proves |
| --- | ---: | --- |
| Locate symbol benchmark | 30 | Structural graph lookup finds expected symbols and beats grep-style context cost. |
| Deterministic product evals | 20 | Core coding-agent loop supports read-only turns, edits, permission denial, and verify recovery. |
| Custom API smoke | 15 | OpenAI-compatible CUSTOM provider path streams text, tools, usage, and tool results correctly. |
| AstEdit refactor benchmark | 10 | Structural refactor tool path rewrites code, preserves skipped files, journals changes, and leaves the fixture buildable. |
| Cold start benchmark | 15 | Fresh-process startup reaches the first visible event quickly with a deterministic fake provider. |
| TUI terminal snapshot | 10 | Response throughput and completed response metrics render in terminal buffers. |

## CI entrypoint without a workflow file

This repository also provides a CI-oriented wrapper that does not create or
require a GitHub Actions workflow file:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\ci\verify.ps1
```

It runs:

1. `cargo fmt --all --check`
2. `cargo check --workspace`
3. `cargo test --workspace`
4. `scripts\bench\all.ps1`

Default artifact-ready outputs are written under `evals/results/ci/`:

- `ci-summary.json`
- `ci-summary.md`
- `pr-comment.md`
- `artifact-manifest.json`
- `code-cli-eval-report.json`
- `code-cli-eval-report.md`
- step logs (`01-cargo-fmt.log`, `02-cargo-check.log`, etc.)

`pr-comment.md` is deliberately plain Markdown so any CI provider can post it
to a pull request. If `GITHUB_STEP_SUMMARY` is present, the script also appends
the same summary there. Actual artifact upload remains the CI provider's job;
the script only makes the upload set explicit.

## Output

Default files:

- `evals/results/code-cli-eval-report-latest.json`
- `evals/results/code-cli-eval-report-latest.md`

The JSON report has this top-level shape:

```json
{
  "metric": "code_cli_unified_eval_report",
  "overall": {
    "status": "passed",
    "score": 100,
    "max_score": 100
  },
  "suites": []
}
```

## Important limitation

This report is intentionally deterministic and free of API keys. It proves the
code-cli product loop and local infrastructure. It does **not** prove real-model
reasoning quality. Real-provider evals and external benchmarks should be
published separately.
