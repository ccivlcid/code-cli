# Locate Symbol Benchmark Fixtures

This fixture set measures code-cli's structural lookup advantage: the graph
should locate a known symbol's file and line directly, while the grep baseline
has to scan source files and would usually force an agent to read noisy matches.

Run from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/bench/locate-symbol.ps1 -FailOnMiss
```

Or on Unix-like shells:

```bash
bash scripts/bench/locate-symbol.sh --fail-on-miss
```

The runner writes `evals/results/locate-symbol-latest.json` by default. Results
are intentionally ignored by git.

## Fixture schema

Each JSONL line contains:

| Field | Meaning |
| --- | --- |
| `id` | Stable fixture identifier. |
| `query` | Symbol query passed to `Graph::find`. |
| `expected_name` | Expected indexed symbol name. |
| `expected_kind` | Expected `CodeKind` debug label, for example `Fn` or `Trait`. |
| `expected_file` | Expected repository-relative source path. |
| `expected_line` | Expected 1-based definition line. |
| `limit` | Maximum graph candidates to inspect. |

Keep fixtures small and high-signal. This benchmark is not trying to prove
general model quality; it proves that code-cli's local graph can retrieve exact
definition sites without asking an LLM to wander through files.
