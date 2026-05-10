# code-cli Benchmarks

This document defines the metrics code-cli tracks to validate its product
claims, and the methodology each one uses. The intent is reproducibility:
anyone with a checkout and one of the supported providers should be able to
re-run a benchmark and get the same shape of result.

> **Status:** code-cli now has three local no-API-key validation layers:
> locate-symbol benchmark, cold-start benchmark, deterministic product
> evals, and the first AstEdit refactor fixtures. Run the whole local suite with `scripts/bench/all.ps1` (or
> `scripts/bench/all.sh` when PowerShell is available on your shell). For CI
> without adding a workflow file, run `scripts/ci/verify.ps1`; it writes
> artifact-ready summaries under `evals/results/ci/`. Numbers
> in the "code-cli target" column are intent, not yet-validated public release
> claims until a tagged benchmark report is published.

## Why these five

The five metrics were chosen so that each one isolates one product claim made
in the [README](../README.md):

| Claim | Metric |
|---|---|
| "finds code by structure, not by string matching" | Tokens-to-locate-symbol, Files-read-to-locate |
| "AST-aware structural editing" (when shipped) | Refactor accuracy |
| "single Rust binary" | Cold start to first response |
| "configurable verify loop" | Verify recovery rate |

If the metric does not push one of these claims, it does not belong here.

## 1. Tokens-to-locate-symbol

**Question this answers:** "How many input tokens does the agent burn before
it can answer 'where is X defined?' for a non-trivial symbol?"

**Definition.** Sum of `usage.input_tokens` across every model turn from the
moment the user asks the locate question until the assistant emits the
correct file path and line number for the symbol's definition site.

**Fixture set.** 20 questions over a medium-sized Rust repository (target:
code-cli itself, ~30k LOC). 10 questions target functions, 5 target structs,
5 target traits. The expected answer is the file path + 1-based line number
recorded in `fixtures/locate.jsonl`.

**Scoring.** Average across the 20 questions. A run is **invalid** if any
question is answered with a wrong file or line.

**code-cli target.** <= 5,000 input tokens average.

**Why other agents will lose this.** A `Glob` + `Grep` workflow reads ~5-15
files at ~500-2,000 tokens each. code-cli answers via one `GraphQuery` tool
call returning `{ file, line, signature }` directly.

**Current local runner.** Run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/bench/locate-symbol.ps1 -FailOnMiss
```

or:

```bash
bash scripts/bench/locate-symbol.sh --fail-on-miss
```

The runner clears the generated `.code-cli/index` by default for a cold
structural-index measurement, builds the graph locally without API keys, checks
each fixture's expected symbol name/kind/file/line, and records graph lookup
latency plus a naive grep baseline. The output is
`evals/results/locate-symbol-latest.json` by default and is ignored by git.

## 2. Files-read-to-locate

**Question this answers:** "How many `Read` tool calls does the agent issue
before it locates the right file?"

**Definition.** Count of `tool_start` events with `name == "Read"` between
the user message and the first correct answer. `Glob` calls and `GraphQuery`
calls are ignored -- the metric is specifically about wasted file reads.

**Fixture set.** Same as Metric 1.

**Scoring.** Average across the 20 questions.

**code-cli target.** <= 2 reads/question average.

**Industry baseline (anecdotal, to be validated).** Claude Code: 8-12.
Aider: 5-8 (mitigated by repo-map). Cursor: 1-3 (IDE has the answer
locally).

## 3. Refactor accuracy

**Question this answers:** "When the agent is asked to perform a structural
refactor (signature change, trait method addition, name normalisation across
files), does the workspace still build?"

**Definition.** A task is **passing** if all three hold after the agent
reports completion:

1. `cargo check --workspace` exits 0.
2. `cargo clippy --workspace --all-targets -- -D warnings` exits 0.
3. `git diff` shows the agent edited at least one file (no-op trick is
   disqualified).

**Fixture set.** 10 fixed refactor tasks under `evals/refactor/`:

- Add a parameter to a public function and update all call sites.
- Add a method to a trait and provide a default implementation.
- Rename a struct used in 5+ files.
- Convert `Result<T, anyhow::Error>` returns to a typed error in one
  module.
- Replace 30+ `unwrap()` calls with `?` and `Context::context()` (per
  `docs/AI_MAINTAINABILITY.md` rules).
- Move a function from one module to another and update imports.
- Split one trait into two and update implementors.
- Replace a `String` field with `Cow<'_, str>` and update construction
  sites.
- Inline a small helper used in 3 places.
- Extract a 60-line block into a new helper function called from 2 sites.

Each task carries a starting commit SHA so runs are reproducible.

**Scoring.** Pass rate over 10 tasks. Each task is run 3 times against the
same provider/model; the mode is taken as the result for that
provider/model.


**Current local runner.** The first deterministic AstEdit fixtures are available:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/bench/refactor.ps1 -FailOnMiss
```

It creates temporary fixture workspaces, runs `AstEdit` through a benchmark-local fake
ast-grep-compatible binary, verifies intended files changed, verifies skipped
files stayed unchanged, checks edit-journal coverage, and runs `cargo check` in
Rust fixtures that request it. The suite currently covers a function rename, a
function-parameter addition with call-site updates, a trait default-method
addition with a call-site update, unwrap removal with question-mark error
propagation, a multi-file Rust function rename across module boundaries, and a
TypeScript client-method rename across source files while preserving `.js`,
`node_modules`, and documentation files. Python coverage also verifies a
service-function rename while preserving tests, virtualenv/vendor directories,
generated cache/build directories, and documentation. This is tool-path
evidence, not a real-model reasoning eval.

For local machines that have the external binary installed, add
`-RealAstGrepSmoke` to also exercise code-cli's `AstEdit` path through a real
`ast-grep`/`sg` process. The real-binary smoke is optional and skips cleanly
when the binary is absent, so the default suite remains deterministic.

**code-cli targets.**

- Today (string `Edit` only): >= 60% pass rate.
- After `AstEdit` (planned): >= 90% pass rate.

The gap between those two numbers is the value of structural editing.

## 4. Cold start to first response

**Question this answers:** "How fast does the user see something happen after
launching the binary?"

**Definition.** Wall-clock milliseconds from `code-cli` (or `code-cli --print
-p "<prompt>"`) process start until the first byte of `text_delta` (or first
`tool_start`) reaches stdout / SSE.

**Fixture set.** Three prompts:

- `--print -p "say hi"` -- minimal prompt, no tools.
- `--print -p "list rust files"` -- triggers one `Glob`.
- `--print -p "where is Engine::submit"` -- triggers one `GraphQuery`.

**Scoring.** Best-of-5 per fixture per provider.

**code-cli target.** <= 300 ms for the first prompt, <= 600 ms for the third
(includes graph warm-up).

**Current local runner.** Run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/bench/cold-start.ps1 -Iterations 5
```

or:

```bash
bash scripts/bench/cold-start.sh --iterations 5
```

The runner builds `crates/code-cli-core/examples/cold_start_bench.rs` in release
mode, then spawns a fresh benchmark child process for each sample. It uses a
deterministic fake provider, so it needs no API key and no external CLI. The
three scenarios are `text`, `glob`, and `graph`; graph samples clear the
generated `.code-cli/index` by default so `turn_complete_ms` captures cold graph
work. Pass `--reuse-index` for warm-index comparison. Output defaults to
`evals/results/cold-start-latest.json`.

**Why code-cli wins.** Single static Rust binary, no Node startup, no
Electron, no Python interpreter cold start.

## 5. Verify recovery rate

**Question this answers:** "When the agent's edit breaks the build, can the
verify loop fix it without the user intervening?"

**Definition.** A task is **recovered** if all three hold:

1. The first `verify_outcome` event after the edit has `passed: false`.
2. A subsequent `verify_outcome` event in the same turn (or the next turn
   triggered by feedback re-injection) has `passed: true`.
3. `attempt` does not exceed the configured `max_attempts`.

**Fixture set.** 8 tasks under `evals/verify/` where the obvious fix
introduces a known compile error:

- Type mismatch on assignment.
- Missing field in struct literal.
- Misnamed import.
- Borrow-checker violation that requires `clone()`.
- Missing `await` on an async call.
- Wrong number of generic arguments.
- Missing trait import for a method call.
- Stale macro call after a function rename.

The verify command is `cargo check --workspace`, `on_failure = "feedback"`,
`max_attempts = 3`.

**Scoring.** Recovery rate = recovered tasks / total tasks.

**code-cli target.** >= 60% recovery, >= 1.5 average attempts before success.

## Methodology rules (apply to all five)

1. **Deterministic provider preferred.** Where the metric does not depend on
   model quality (e.g., 4 -- Cold start), run against the deterministic fake
   provider so CI can guard regressions.
2. **Real-provider runs gated by env var.** Metrics that require real
   reasoning (1, 2, 3, 5) are gated behind `CODE_CLI_BENCH_REAL_PROVIDER=1`
   so CI does not consume API credits by default.
3. **Provider matrix.** When run with a real provider, repeat for at least
   `claude-sonnet-4-6`, `gpt-5.4`, and one local OpenAI-compatible model
   (e.g., `qwen2.5-coder` via Ollama). Report each separately.
4. **Fresh process per run.** No daemon reuse. The cold-start metric demands
   it; the others run cleaner without warmed graph state.
5. **Output format.** Each runner writes `evals/results/<metric>-<date>.json`
   with the schema:

   ```json
   {
     "metric": "tokens_to_locate_symbol",
     "code_cli_commit": "abc123",
     "provider": "anthropic",
     "model": "claude-sonnet-4-6",
     "fixtures": [
       { "id": "...", "value": 4823, "passed": true }
     ],
     "summary": { "mean": 4731, "median": 4500, "passed_count": 20 }
   }
   ```

   `evals/results/` is gitignored so results stay local until explicitly
   committed for a release.

## Roadmap

| Step | Status |
|---|---|
| 5 metric specifications (this doc) | done |
| Locate-symbol fixture set under `evals/locate_symbol/` | done |
| Locate-symbol runner under `scripts/bench/` | done |
| Cold-start fixture docs under `evals/cold_start/` | done |
| Cold-start runner under `scripts/bench/` | done |
| Deterministic product evals under `evals/product/` | done |
| First refactor fixtures under `evals/refactor/` | done |
| Refactor runner under `scripts/bench/refactor.*` | done |
| Optional real ast-grep smoke in the refactor runner | done |
| Unified local eval report runner under `scripts/bench/all.*` | done |
| CI entrypoint under `scripts/ci/verify.*` | done |
| Remaining fixture sets under `evals/` | pending |
| Remaining per-metric runner scripts under `scripts/bench/` | pending |
| Deterministic-provider CI integration for cold start | local CI entrypoint ready |
| First public benchmark report (release post) | depends on AstEdit ship |

The first public report is intentionally gated on `AstEdit` shipping so the
refactor-accuracy column is a defensible 2x rather than a 1.1x delta.

## Related

- [Product roadmap](./PRODUCT_ROADMAP.md) -- the eval suite is P0-1 in the
  roadmap.
- [AI maintainability](./AI_MAINTAINABILITY.md) -- the unwrap/expect/panic
  rules that the refactor-accuracy fixtures lean on.
- [RAG Graph](./RAG_GRAPH.md) -- metrics 1 and 2 measure the value of
  structural code lookup.
