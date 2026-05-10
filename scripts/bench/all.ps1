param(
    [string]$Root = ".",
    [string]$OutputPrefix = "evals/results/code-cli-eval-report-latest",
    [int]$ColdStartIterations = 1,
    [ValidateSet("all", "text", "glob", "graph")]
    [string]$ColdStartScenario = "all",
    [switch]$ReuseIndex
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

function Invoke-EvalStep {
    param(
        [string]$Id,
        [string]$Title,
        [string]$Kind,
        [double]$Weight,
        [string]$File,
        [string[]]$Arguments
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

    foreach ($line in $output) {
        Write-Host $line
    }

    $status = if ($exitCode -eq 0) { "passed" } else { "failed" }
    return [pscustomobject]@{
        id = $Id
        title = $Title
        kind = $Kind
        command = $display
        status = $status
        exit_code = $exitCode
        duration_ms = [int64]$stopwatch.ElapsedMilliseconds
        score = if ($exitCode -eq 0) { $Weight } else { 0.0 }
        max_score = $Weight
        summary = $null
        detail = if ($exitCode -eq 0) { "passed" } else { "failed" }
        log_tail = @($output | Select-Object -Last 40)
    }
}

function Try-ReadJson([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) {
        return $null
    }
    try {
        return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    } catch {
        Write-Warning "Failed to parse JSON: $Path ($($_.Exception.Message))"
        return $null
    }
}

function Format-Number([object]$Value, [int]$Digits = 1) {
    if ($null -eq $Value) {
        return "n/a"
    }
    return ([double]$Value).ToString("N$Digits")
}

function Set-LocateSummary($Step, [string]$OutputPath) {
    $data = Try-ReadJson $OutputPath
    if ($null -eq $data -or $null -eq $data.summary) {
        return
    }
    $summary = $data.summary
    $passRate = [double]$summary.pass_rate
    $Step.summary = $summary
    $Step.score = [math]::Round($Step.max_score * $passRate, 2)
    $Step.detail = "pass $($summary.passed_count)/$($summary.fixture_count); graph $(Format-Number $summary.mean_graph_query_ms 1)ms vs grep $(Format-Number $summary.mean_grep_scan_ms 1)ms; tokens $(Format-Number $summary.mean_graph_response_tokens 0) vs $(Format-Number $summary.mean_grep_matched_file_tokens 0)"
}


function Set-RefactorSummary($Step, [string]$OutputPath) {
    $data = Try-ReadJson $OutputPath
    if ($null -eq $data -or $null -eq $data.summary) {
        return
    }
    $summary = $data.summary
    $passRate = [double]$summary.pass_rate
    $Step.summary = $summary
    $Step.score = [math]::Round($Step.max_score * $passRate, 2)
    $Step.detail = "pass $($summary.passed_count)/$($summary.fixture_count); mean $(Format-Number $summary.mean_elapsed_ms 1)ms"
}

function Set-ColdStartSummary($Step, [string]$OutputPath) {
    $data = Try-ReadJson $OutputPath
    if ($null -eq $data -or $null -eq $data.scenarios) {
        return
    }
    $Step.summary = $data.scenarios
    $worstBest = ($data.scenarios | ForEach-Object { [double]$_.first_event_best_ms } | Measure-Object -Maximum).Maximum
    $multiplier = if ($worstBest -le 300) {
        1.0
    } elseif ($worstBest -le 600) {
        0.8
    } elseif ($worstBest -le 1000) {
        0.6
    } else {
        0.4
    }
    $Step.score = [math]::Round($Step.max_score * $multiplier, 2)
    $scenarioBits = $data.scenarios | ForEach-Object {
        "$($_.scenario): best $($_.first_event_best_ms)ms, mean $(Format-Number $_.first_event_mean_ms 1)ms"
    }
    $Step.detail = $scenarioBits -join "; "
}

function Write-MarkdownReport($Report, [string]$Path) {
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("# code-cli Unified Eval Report")
    $lines.Add("")
    $lines.Add("- Generated UTC: $($Report.generated_utc)")
    $lines.Add("- Git commit: $($Report.git_commit)")
    $lines.Add("- Root: $($Report.root)")
    $lines.Add("- Overall: **$($Report.overall.score)/$($Report.overall.max_score)** ($($Report.overall.status))")
    $lines.Add("")
    $lines.Add("| Suite | Status | Score | Key result |")
    $lines.Add("| --- | --- | ---: | --- |")
    foreach ($suite in $Report.suites) {
        $detail = $suite.detail -replace "\|", "\|"
        $detail = $detail -replace "(`r`n|`n|`r)", " "
        $lines.Add("| $($suite.title) | $($suite.status) | $($suite.score)/$($suite.max_score) | $detail |")
    }
    $lines.Add("")
    $lines.Add("## Interpretation")
    $lines.Add("")
    $lines.Add("- This report is no-API-key and deterministic. It proves code-cli's product loop, local graph lookup, AstEdit refactor path, provider compatibility smoke path, cold-start path, and TUI observability do not regress.")
    $lines.Add("- It is not a real-model intelligence benchmark. Real-provider and external benchmark runs should be reported separately.")
    $lines.Add("- Scores are weighted for release-readiness evidence, not model quality.")
    $lines.Add("")
    $lines.Add("## Commands")
    $lines.Add("")
    foreach ($suite in $Report.suites) {
        $lines.Add("- ``$($suite.command)``")
    }
    Write-Utf8NoBom $Path ($lines -join "`n")
}

$rootPath = Resolve-RepoPath $Root
Set-Location -LiteralPath $rootPath

$outputDir = Split-Path -Parent $OutputPrefix
if ([string]::IsNullOrWhiteSpace($outputDir)) {
    $outputDir = "."
}
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null

$locateOutput = Join-Path $outputDir "locate-symbol-report-input.json"
$coldOutput = Join-Path $outputDir "cold-start-report-input.json"
$refactorOutput = Join-Path $outputDir "refactor-report-input.json"
$reportJson = "$OutputPrefix.json"
$reportMarkdown = "$OutputPrefix.md"

$powerShellExe = Get-PowerShellCommand
$suites = New-Object System.Collections.Generic.List[object]

$locateArgs = @(
    "-ExecutionPolicy", "Bypass",
    "-File", "scripts\bench\locate-symbol.ps1",
    "-Root", $rootPath,
    "-Output", $locateOutput,
    "-FailOnMiss"
)
if ($ReuseIndex) {
    $locateArgs += "-ReuseIndex"
}
$locateStep = Invoke-EvalStep "locate_symbol" "Locate symbol benchmark" "benchmark" 30.0 $powerShellExe $locateArgs
Set-LocateSummary $locateStep $locateOutput
$suites.Add($locateStep)

$productStep = Invoke-EvalStep `
    "product_eval" `
    "Deterministic product evals" `
    "integration_test" `
    20.0 `
    "cargo" `
    @("test", "-p", "code-cli-core", "--test", "product_eval", "--", "--nocapture")
$suites.Add($productStep)

$refactorArgs = @(
    "-ExecutionPolicy", "Bypass",
    "-File", "scripts\bench\refactor.ps1",
    "-Root", $rootPath,
    "-Output", $refactorOutput,
    "-FailOnMiss"
)
$refactorStep = Invoke-EvalStep "refactor_ast_edit" "AstEdit refactor benchmark" "benchmark" 10.0 $powerShellExe $refactorArgs
Set-RefactorSummary $refactorStep $refactorOutput
$suites.Add($refactorStep)

$customStep = Invoke-EvalStep `
    "custom_api_smoke" `
    "Custom OpenAI-compatible SSE smoke" `
    "integration_test" `
    15.0 `
    "cargo" `
    @("test", "-p", "code-cli-provider", "custom_openai_compatible_provider_smoke_streams_tools_usage_and_tool_results", "--", "--nocapture")
$suites.Add($customStep)

$coldArgs = @(
    "-ExecutionPolicy", "Bypass",
    "-File", "scripts\bench\cold-start.ps1",
    "-Root", $rootPath,
    "-Output", $coldOutput,
    "-Iterations", "$ColdStartIterations",
    "-Scenario", $ColdStartScenario
)
if ($ReuseIndex) {
    $coldArgs += "-ReuseIndex"
}
$coldStep = Invoke-EvalStep "cold_start" "Cold start benchmark" "benchmark" 15.0 $powerShellExe $coldArgs
Set-ColdStartSummary $coldStep $coldOutput
$suites.Add($coldStep)

$tuiStep = Invoke-EvalStep `
    "tui_terminal_snapshot" `
    "TUI terminal snapshot coverage" `
    "render_test" `
    10.0 `
    "cargo" `
    @("test", "-p", "code-cli-tui", "terminal_snapshot", "--", "--nocapture")
$suites.Add($tuiStep)

$score = [math]::Round(($suites | ForEach-Object { [double]$_.score } | Measure-Object -Sum).Sum, 2)
$maxScore = [math]::Round(($suites | ForEach-Object { [double]$_.max_score } | Measure-Object -Sum).Sum, 2)
$failedCount = ($suites | Where-Object { $_.status -ne "passed" } | Measure-Object).Count
$passedCount = $suites.Count - $failedCount
$overallStatus = if ($failedCount -eq 0) { "passed" } else { "failed" }
$gitCommit = (& git rev-parse --short HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($gitCommit)) {
    $gitCommit = "unknown"
}
$gitCommit = ($gitCommit | Select-Object -First 1).ToString().Trim()

$report = [pscustomobject]@{
    metric = "code_cli_unified_eval_report"
    generated_unix_secs = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    generated_utc = [DateTimeOffset]::UtcNow.ToString("u")
    root = $rootPath
    git_commit = $gitCommit
    overall = [pscustomobject]@{
        status = $overallStatus
        score = $score
        max_score = $maxScore
        suite_count = $suites.Count
        passed_count = $passedCount
        failed_count = $failedCount
    }
    scoring = [pscustomobject]@{
        locate_symbol = "30 points scaled by fixture pass rate"
        product_eval = "20 points pass/fail"
        refactor_ast_edit = "10 points scaled by fixture pass rate"
        custom_api_smoke = "15 points pass/fail"
        cold_start = "15 points scaled by worst best-first-event latency"
        tui_terminal_snapshot = "10 points pass/fail"
    }
    suites = @($suites.ToArray())
}

Write-Utf8NoBom $reportJson ($report | ConvertTo-Json -Depth 30)
Write-MarkdownReport $report $reportMarkdown

Write-Host ""
Write-Host "Unified eval report: $reportMarkdown"
Write-Host "Unified eval JSON:   $reportJson"
Write-Host "Overall: $score/$maxScore ($overallStatus)"

if ($failedCount -ne 0) {
    exit 1
}
