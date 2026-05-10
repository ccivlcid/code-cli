<#
.SYNOPSIS
    Sync the vendored pen-pwa PWA bundle from a local sibling clone.

.DESCRIPTION
    Replaces the contents of npm/pen-pwa/dist/ with a fresh copy of
    pen-pwa/dist/, optionally running `bun run build` first. Records the
    upstream version + commit in npm/pen-pwa/pen-pwa_VERSION.

    Run from the repo root.

.PARAMETER Source
    Path to the pen-pwa clone. Default: ../pen-pwa relative to repo
    root, or $env:pen-pwa_DIR when set.

.PARAMETER Build
    When set, run `bun install` (if needed) and `bun run build` in $Source
    before copying.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/refresh-pen-pwa.ps1 -Build
#>
[CmdletBinding()]
param(
    [string]$Source = "",
    [switch]$Build
)

$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $repo 'npm\pen-pwa\dist'

if ([string]::IsNullOrWhiteSpace($Source)) {
    if ($env:pen-pwa_DIR) {
        $Source = $env:pen-pwa_DIR
    } else {
        $Source = Join-Path (Split-Path -Parent $repo) 'pen-pwa'
    }
}

if (-not (Test-Path $Source)) {
    throw "pen-pwa source not found: $Source. Pass -Source <path> or set pen-pwa_DIR."
}

if ($Build) {
    Push-Location $Source
    try {
        if (-not (Test-Path 'node_modules')) { & bun install }
        & bun run build
        if ($LASTEXITCODE -ne 0) { throw "bun run build failed in $Source" }
    } finally { Pop-Location }
}

# Detect the vite output location. Newer pen-pwa builds emit to
# `packages/editor-server/public`; older checkouts still write to top-level
# `dist/`. Throw only when neither has an `index.html` so the script keeps
# working across both layouts.
$primaryIndex = Join-Path $Source 'packages\editor-server\public\index.html'
$legacyIndex = Join-Path $Source 'dist\index.html'
if (-not (Test-Path $primaryIndex) -and -not (Test-Path $legacyIndex)) {
    throw "Source dist not found at $primaryIndex (or $legacyIndex). Re-run with -Build."
}

if (Test-Path $dest) {
    Get-ChildItem -Path $dest -Force | Remove-Item -Recurse -Force
} else {
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
}
# vite outputs to packages/editor-server/public when bundling for the
# embedded editor-server. Prefer that path; fall back to dist/ for older
# checkouts where the bundle still landed in <repo>/dist/.
$candidate = Join-Path $Source 'packages\editor-server\public'
if (-not (Test-Path (Join-Path $candidate 'index.html'))) {
    $candidate = Join-Path $Source 'dist'
}
Copy-Item -Path "$candidate\*" -Destination $dest -Recurse -Force

# Re-apply the code-cli ACP_AGENTS + filter patches.
$constants = Get-ChildItem -Path "$dest\assets" -Filter 'constants-*.js' | Select-Object -First 1
if ($constants) {
    $needle = '},{id:`gemini-cli`,name:`Gemini CLI`,command:`gemini`,args:[`--acp`]}]'
    $replacement = '},{id:`gemini-cli`,name:`Gemini CLI`,command:`gemini`,args:[`--acp`]},{id:`code-cli`,name:`code-cli`,command:`code-cli`,args:[`--print`,`--output-format`,`stream-json`,`-p`]}]'
    $content = [System.IO.File]::ReadAllText($constants.FullName)
    if ($content.Contains($needle)) {
        $content = $content.Replace($needle, $replacement)
        [System.IO.File]::WriteAllText($constants.FullName, $content)
        Write-Host "Applied ACP_AGENTS patch -> code-cli entry registered" -ForegroundColor Cyan
    } else {
        Write-Warning "ACP_AGENTS needle not found in $($constants.Name); code-cli entry NOT registered. Update the refresh script if upstream renamed gemini-cli."
    }
}
# Browser-mode dropdown filter — adds `code-cli` next to `claude-code` so
# users running the PWA from a plain browser (no Tauri) still see code-cli.
# The match used to live in `index-*.js`, but vite's code-splitting now
# emits the ChatPanel/ProviderSelect bundle as a separate chunk, so search
# every `*.js` and patch the first one that contains the needle.
$needle2 = '.filter(e=>e.id===`claude-code`)'
$replacement2 = '.filter(e=>e.id===`claude-code`||e.id===`code-cli`)'
$patchedFilter = $false
foreach ($jsFile in Get-ChildItem -Path "$dest\assets" -Filter '*.js') {
    $bytes = [System.IO.File]::ReadAllText($jsFile.FullName)
    if ($bytes.Contains($needle2)) {
        $bytes = $bytes.Replace($needle2, $replacement2)
        [System.IO.File]::WriteAllText($jsFile.FullName, $bytes)
        Write-Host "Applied browser-mode filter patch -> code-cli visible in dropdown ($($jsFile.Name))" -ForegroundColor Cyan
        $patchedFilter = $true
        break
    }
}
if (-not $patchedFilter) {
    Write-Warning "Browser-mode filter needle not found in any assets/*.js; code-cli WILL NOT appear in the dropdown until the patch is updated."
}

# Regenerate the favicon family from logo.svg. Upstream public/ ships
# 26 B text-stub placeholders ("../desktop/icons/32x32.png" etc) that vite
# copies into dist/ as-is, so without this step the dashboard's app logo
# (AppMenu.vue:79 `<img src="/favicon-32.png">`) renders as a broken-image
# icon. The regenerator uses @resvg/resvg-js (pure WASM, no native deps).
$faviconScript = Join-Path $repo 'scripts\favicon-tool\regenerate.mjs'
if (Test-Path $faviconScript) {
    & bun run $faviconScript
    if ($LASTEXITCODE -eq 0) {
        Write-Host "Regenerated favicon-32/128, apple-touch-icon, favicon.ico from logo.svg" -ForegroundColor Cyan
    } else {
        Write-Warning "Favicon regeneration failed; dist/favicon-*.png will remain broken stubs."
    }
} else {
    Write-Warning "scripts/favicon-tool/regenerate.mjs missing; favicons WILL stay as broken stubs from upstream."
}

$pkg = Get-Content (Join-Path $Source 'package.json') | ConvertFrom-Json
$sha = (& git -C $Source rev-parse HEAD).Trim()
$date = (& git -C $Source show -s --format=%cI HEAD).Trim()

$versionFile = Join-Path $repo 'npm\pen-pwa\pen-pwa_VERSION'
@"
$($pkg.name) v$($pkg.version)
commit: $sha
date:   $date
source: $Source
"@ | Out-File -FilePath $versionFile -Encoding utf8

$count = (Get-ChildItem -Path $dest -Recurse -File).Count
$mb = [math]::Round((Get-ChildItem -Path $dest -Recurse -File | Measure-Object -Sum Length).Sum / 1MB, 2)
Write-Host ""
Write-Host "OK  Synced PWA bundle" -ForegroundColor Green
Write-Host "    Source : $Source"
Write-Host "    Version: v$($pkg.version)  ($sha)"
Write-Host "    Files  : $count ($mb MB)"
Write-Host ""
Write-Host "Next: cargo build --release  &&  code-cli" -ForegroundColor DarkGray
