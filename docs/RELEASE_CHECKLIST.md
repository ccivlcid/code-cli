# code-cli Release Checklist

Use this checklist before cutting a release. The goal is repeatability: a
maintainer should not have to remember which product surfaces need smoke
testing.

## Automated Gate

Run the full local quality gate:

```powershell
.\scripts\quality-check.ps1
```

For a faster preflight while iterating:

```powershell
.\scripts\quality-check.ps1 -SkipRelease -SkipDirtyCheck
```

The full gate runs:

- `git status --porcelain --untracked-files=all` and fails when the worktree is dirty
- `cargo fmt --all --check`
- `cargo check --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo build --release`

`-SkipDirtyCheck` is only for local iteration. Do not cut a release from a
dirty worktree; every modified or untracked file should be committed, stashed,
or deliberately removed first.

## Manual Smoke Tests

Run these after the automated gate:

```powershell
target\release\code-cli.exe --help
```

```powershell
target\release\code-cli.exe --print -p "hello"
```

```powershell
target\release\code-cli.exe serve --host 127.0.0.1 --port 3100
```

Then in another shell:

```powershell
Invoke-RestMethod http://127.0.0.1:3100/api/health
```

## Product Checks

- [ ] TUI starts in Windows PowerShell and renders the workspace side panel.
- [ ] `/init guide` shows provider, model, runtime, permission mode, and safe next commands.
- [ ] A read-only prompt can inspect the current repository without file changes.
- [ ] A small edit can be inspected with `/changes`.
- [ ] `/checkpoints` and `/undo-turn` are visible and work after an edit.
- [ ] API streaming docs still match `usage`, `rate_limits`, `verify_outcome`, and `done.metrics` payloads.
- [ ] `docs/PROVIDERS.md` reflects the current provider/runtime matrix.
- [ ] `README.md` install/run commands are still correct.
- [ ] Changelog or release notes are updated.

## Release Notes Template

```text
## vX.Y.Z

### Added
- ...

### Changed
- ...

### Fixed
- ...

### Verification
- cargo fmt --all --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace
- cargo build --release
- TUI / --print / serve smoke tests
```
