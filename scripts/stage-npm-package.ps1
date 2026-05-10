param(
    [ValidateSet("win32-x64", "win32-arm64", "linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64")]
    [string]$Target = "win32-x64",

    [switch]$SkipBuild,
    # Build with `--features tauri` so the staged binary includes the
    # pen-pwa webview shell (WebView2 on Windows / WKWebView on macOS
    # / WebKitGTK on Linux). Per docs/PEN_TAURI_PLAN.md §6.4 the prebuilt
    # bundles ship with this on; local source builds default to off.
    [switch]$Tauri
)

$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
$packageDir = Join-Path $repo "npm\code-cli"
$prebuiltDir = Join-Path $packageDir "prebuilt\$Target"
$exeName = if ($Target.StartsWith("win32-")) { "code-cli.exe" } else { "code-cli" }
$built = Join-Path $repo "target\release\$exeName"
$dest = Join-Path $prebuiltDir $exeName

if (-not $SkipBuild) {
    Push-Location $repo
    try {
        if ($Tauri) {
            cargo build --release --features tauri
        } else {
            cargo build --release
        }
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

if (-not (Test-Path -LiteralPath $built)) {
    throw "Built binary not found: $built"
}

New-Item -ItemType Directory -Force -Path $prebuiltDir | Out-Null
Copy-Item -LiteralPath $built -Destination $dest -Force

Write-Host "Staged $Target binary:"
Write-Host "  $dest"
Write-Host ""
Write-Host "Publish from:"
Write-Host "  $packageDir"
