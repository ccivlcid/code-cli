param(
    [string]$Root = ".",
    [string]$ArtifactDir = "evals/results/ci",
    [int]$ColdStartIterations = 1,
    [ValidateSet("all", "text", "glob", "graph")]
    [string]$ColdStartScenario = "text",
    [switch]$ReuseIndex,
    [switch]$SkipWorkspaceTests
)

$ErrorActionPreference = "Stop"

function Resolve-RepoPath([string]$Path) {
    return (Resolve-Path -LiteralPath $Path).Path
}

function Get-PowerShellCommand {
    $pwsh = Get-Command pwsh -ErrorAction SilentlyContinue
    if ($null -ne $pwsh) {
        return $pwsh.Source
    }

    $windowsPowerShell = Get-Command powershell -ErrorAction SilentlyContinue
    if ($null -ne $windowsPowerShell) {
        return $windowsPowerShell.Source
    }

    return "powershell"
}

function Write-Utf8NoBom([string]$Path, [string]$Content) {
    $encoding = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($Path, $Content, $encoding)
}

function Escape-MarkdownCell([object]$Value) {
    if ($null -eq $Value) {
        return ""
    }
    $text = $Value.ToString()
    $text = $text -replace "\|", "&#124;"
    $text = $text -replace "(`r`n|`n|`r)", " "
    return $text
}

function Invoke-CiStep {
    param(
        [string]$Id,
        [string]$Title,
        [string]$File,
        [string[]]$Arguments,
        [string]$LogPath
    )

    $display = "$File $($Arguments -join ' ')"
    Write-Host "==> $Title"
    $global:LASTEXITCODE = 0
    $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $oldErrorActionPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = & $File @Arguments 2>&1 | ForEach-Object { $_.ToString() }
    } finally {
        $ErrorActionPreference = $oldErrorActionPreference
    }
    $exitCode = $LASTEXITCODE
    $stopwatch.Stop()

    $content = ($output -join "`n")
    Write-Utf8NoBom $LogPath $content

    foreach ($line in $output) {
        Write-Host $line
    }

    $status = if ($exitCode -eq 0) { "passed" } else { "failed" }
    return [pscustomobject]@{
        id = $Id
        title = $Title
        command = $display
        status = $status
        exit_code = $exitCode
        duration_ms = [int64]$stopwatch.ElapsedMilliseconds
        log_path = $LogPath
        log_tail = @($output | Select-Object -Last 40)
    }
}

function Write-MarkdownSummary($Summary, [string]$Path) {
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("# code-cli CI Verification Summary")
    $lines.Add("")
    $lines.Add("- Generated UTC: $($Summary.generated_utc)")
    $lines.Add("- Git commit: $($Summary.git_commit)")
    $lines.Add("- Status: **$($Summary.status)**")
    $lines.Add("- Artifact directory: ``$($Summary.artifact_dir)``")
    $lines.Add("")
    $lines.Add("| Step | Status | Duration | Log |")
    $lines.Add("| --- | --- | ---: | --- |")
    foreach ($step in $Summary.steps) {
        $duration = "{0:N1}s" -f ([double]$step.duration_ms / 1000.0)
        $lines.Add("| $(Escape-MarkdownCell $step.title) | $($step.status) | $duration | ``$($step.log_path)`` |")
    }
    $lines.Add("")
    $lines.Add("## Artifact files")
    $lines.Add("")
    foreach ($artifact in $Summary.artifacts) {
        $lines.Add("- $($artifact.kind): ``$($artifact.path)``")
    }

    $failed = @($Summary.steps | Where-Object { $_.status -ne "passed" })
    if ($failed.Count -gt 0) {
        $lines.Add("")
        $lines.Add("## Failure details")
        foreach ($step in $failed) {
            $lines.Add("")
            $lines.Add("### $($step.title)")
            $lines.Add("")
            $lines.Add("Command: ``$($step.command)``")
            $lines.Add("")
            $lines.Add("Last log lines:")
            $lines.Add("")
            $lines.Add('```text')
            foreach ($line in $step.log_tail) {
                $lines.Add($line)
            }
            $lines.Add('```')
        }
    }

    Write-Utf8NoBom $Path ($lines -join "`n")
}

$rootPath = Resolve-RepoPath $Root
Set-Location -LiteralPath $rootPath

New-Item -ItemType Directory -Force -Path $ArtifactDir | Out-Null
$artifactPath = (Resolve-Path -LiteralPath $ArtifactDir).Path
$powerShellExe = Get-PowerShellCommand
$steps = New-Object System.Collections.Generic.List[object]

$steps.Add((Invoke-CiStep `
    "fmt" `
    "Rust format check" `
    "cargo" `
    @("fmt", "--all", "--check") `
    (Join-Path $artifactPath "01-cargo-fmt.log")))

$steps.Add((Invoke-CiStep `
    "check" `
    "Rust workspace check" `
    "cargo" `
    @("check", "--workspace") `
    (Join-Path $artifactPath "02-cargo-check.log")))

if (-not $SkipWorkspaceTests) {
    $steps.Add((Invoke-CiStep `
        "test" `
        "Rust workspace tests" `
        "cargo" `
        @("test", "--workspace") `
        (Join-Path $artifactPath "03-cargo-test.log")))
}

$evalPrefix = Join-Path $artifactPath "code-cli-eval-report"
$evalArgs = @(
    "-ExecutionPolicy", "Bypass",
    "-File", "scripts\bench\all.ps1",
    "-Root", $rootPath,
    "-OutputPrefix", $evalPrefix,
    "-ColdStartIterations", "$ColdStartIterations",
    "-ColdStartScenario", $ColdStartScenario
)
if ($ReuseIndex) {
    $evalArgs += "-ReuseIndex"
}

$steps.Add((Invoke-CiStep `
    "eval" `
    "Unified local eval report" `
    $powerShellExe `
    $evalArgs `
    (Join-Path $artifactPath "04-unified-eval.log")))

$failedCount = ($steps | Where-Object { $_.status -ne "passed" } | Measure-Object).Count
$passedCount = $steps.Count - $failedCount
$status = if ($failedCount -eq 0) { "passed" } else { "failed" }
$gitCommit = (& git rev-parse --short HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($gitCommit)) {
    $gitCommit = "unknown"
}
$gitCommit = ($gitCommit | Select-Object -First 1).ToString().Trim()

$summaryJson = Join-Path $artifactPath "ci-summary.json"
$summaryMd = Join-Path $artifactPath "ci-summary.md"
$prCommentMd = Join-Path $artifactPath "pr-comment.md"
$artifactManifest = Join-Path $artifactPath "artifact-manifest.json"

$artifacts = @(
    [pscustomobject]@{ kind = "ci_summary_json"; path = $summaryJson },
    [pscustomobject]@{ kind = "ci_summary_markdown"; path = $summaryMd },
    [pscustomobject]@{ kind = "pr_comment_markdown"; path = $prCommentMd },
    [pscustomobject]@{ kind = "unified_eval_json"; path = "$evalPrefix.json" },
    [pscustomobject]@{ kind = "unified_eval_markdown"; path = "$evalPrefix.md" },
    [pscustomobject]@{ kind = "step_logs"; path = $artifactPath }
)

$summary = [pscustomobject]@{
    metric = "code_cli_ci_verify"
    generated_unix_secs = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    generated_utc = [DateTimeOffset]::UtcNow.ToString("u")
    root = $rootPath
    git_commit = $gitCommit
    status = $status
    passed_count = $passedCount
    failed_count = $failedCount
    step_count = $steps.Count
    artifact_dir = $artifactPath
    steps = @($steps.ToArray())
    artifacts = $artifacts
}

Write-Utf8NoBom $summaryJson ($summary | ConvertTo-Json -Depth 30)
Write-MarkdownSummary $summary $summaryMd
Copy-Item -LiteralPath $summaryMd -Destination $prCommentMd -Force
Write-Utf8NoBom $artifactManifest ($artifacts | ConvertTo-Json -Depth 10)

if (-not [string]::IsNullOrWhiteSpace($env:GITHUB_STEP_SUMMARY)) {
    Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value (Get-Content -LiteralPath $summaryMd -Raw)
}

Write-Host ""
Write-Host "CI verification summary: $summaryMd"
Write-Host "PR comment markdown:     $prCommentMd"
Write-Host "Artifact manifest:       $artifactManifest"
Write-Host "Status: $status ($passedCount/$($steps.Count) steps passed)"

if ($failedCount -ne 0) {
    exit 1
}
