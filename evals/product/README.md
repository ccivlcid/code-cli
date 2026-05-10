# Deterministic Product Evals

These evals are implemented as no-API-key Rust integration tests in
`crates/code-cli-core/tests/product_eval.rs`. They deliberately use a scripted fake
provider instead of a real model. That is the right first layer: before measuring
model intelligence, we must prove the code-cli product loop itself is stable.

Run:

```powershell
cargo test -p code-cli-core --test product_eval -- --nocapture
```

## Covered flows

| Eval | What it proves |
| --- | --- |
| `product_eval_read_only_analysis_does_not_touch_files` | A text-only/read-only turn completes without mutating the workspace. |
| `product_eval_single_file_edit_changes_expected_file` | The engine can run Read -> Edit and persist the intended file change. |
| `product_eval_multi_file_edit_changes_both_files` | One user turn can safely edit multiple files after reading them. |
| `product_eval_permission_denial_prevents_file_creation` | Denying a write prompt prevents filesystem mutation and surfaces an error tool result. |
| `product_eval_verify_feedback_recovers_broken_edit` | A failing verify command emits failure feedback, re-enters the turn loop, applies a fix, and emits a passing verify outcome. |

These tests are not a replacement for external benchmarks like Terminal-Bench.
They are the local safety net that lets us improve code-cli without silently
breaking the coding-agent execution contract.
