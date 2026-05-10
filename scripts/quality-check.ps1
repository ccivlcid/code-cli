param(
    [switch]$SkipRelease,
    [switch]$SkipDirtyCheck,
    # Add `cargo check --features tauri` and (when not -SkipRelease) a Tauri
    # release build alongside the default-feature gate. Default gate stays
    # Tauri-free so external contributors without the WebView2 SDK / Node
    # tooling can still pass the gate per docs/PEN_TAURI_PLAN.md §9 Q3.
    [switch]$Tauri
)

$ErrorActionPreference = "Stop"

function Invoke-Step {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [scriptblock]$Command
    )

    Write-Host ""
    Write-Host "==> $Name"
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "$Name failed with exit code $LASTEXITCODE"
    }
}

function Assert-CleanWorktree {
    if ($SkipDirtyCheck) {
        return
    }

    $repoRoot = (Resolve-Path ".").Path.Replace("\", "/")
    Write-Host ""
    Write-Host "==> git worktree clean"
    $status = git -c "safe.directory=$repoRoot" status --porcelain --untracked-files=all
    if ($LASTEXITCODE -ne 0) {
        throw "git worktree clean failed with exit code $LASTEXITCODE"
    }
    if ($status) {
        $status | Select-Object -First 80 | ForEach-Object { Write-Host $_ }
        throw "Worktree is dirty. Commit, stash, or intentionally rerun with -SkipDirtyCheck for local iteration."
    }
}

Assert-CleanWorktree

Invoke-Step "cargo fmt --all --check" {
    cargo fmt --all --check
}

Invoke-Step "cargo check --workspace" {
    cargo check --workspace
}

Invoke-Step "cargo clippy --workspace --all-targets -- -D warnings" {
    cargo clippy --workspace --all-targets -- -D warnings
}

Invoke-Step "cargo test --workspace" {
    cargo test --workspace
}

if ($Tauri) {
    Invoke-Step "cargo check --features tauri" {
        cargo check --features tauri
    }
}

if (-not $SkipRelease) {
    Invoke-Step "cargo build --release" {
        cargo build --release
    }

    if ($Tauri) {
        Invoke-Step "cargo build --release --features tauri" {
            cargo build --release --features tauri
        }
    }
}

Write-Host ""
Write-Host "Quality gate passed."
