# Refactor Eval Fixtures

This directory contains deterministic no-API-key fixtures for structural
refactor accuracy. The first runner focuses on the `AstEdit` tool plumbing:
file selection, apply-mode execution, journalability, and post-edit health.

Run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss
```

To additionally smoke-test the real external `ast-grep`/`sg` binary when one
is installed:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss -RealAstGrepSmoke
```

Or directly:

```powershell
cargo run -p code-cli-tools --example refactor_bench -- --fail-on-miss
```

The current fixtures use a benchmark-local fake ast-grep-compatible CLI so the
suite does not require installing `ast-grep`. That is deliberate: this proves
code-cli's refactor tool path without depending on a developer machine setup.
Current fixtures cover a simple Rust function rename, a multi-operation
function-parameter addition with call-site updates, a trait default-method
addition with a call-site update, unwrap removal with question-mark error
propagation, a multi-file function rename across Rust module boundaries, and a
TypeScript client-method rename across source files while preserving `.js`,
`node_modules`, and documentation files. Python coverage now also verifies a
service-function rename while preserving tests, virtualenv/vendor directories,
generated cache/build directories, and documentation. Go coverage adds a
multi-package function rename across `internal/service` and `internal/routes`
while preserving `_test.go` files (they exercise the renamed API only via the
renamed-but-unchanged caller), `build/` outputs, and documentation. Java
coverage adds a public-static method rename across `UserService` and
`UserRoutes` while preserving `src/test/java/...` callers, the
`target/generated-sources/` tree, and documentation.

The optional real-binary smoke is deliberately gated. The default suite still
uses a benchmark-local fake ast-grep-compatible CLI so CI and developer
machines without `ast-grep` remain deterministic. When enabled, the smoke skips
cleanly if no `ast-grep` or `sg` is on `PATH`; set `CODE_CLI_REAL_AST_GREP_BIN`
to force a specific binary.
