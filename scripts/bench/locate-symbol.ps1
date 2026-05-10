param(
    [string]$Root = ".",
    [string]$Fixtures = "evals/locate_symbol/fixtures.jsonl",
    [string]$Output = "evals/results/locate-symbol-latest.json",
    [switch]$FailOnMiss,
    [switch]$ReuseIndex
)

$ErrorActionPreference = "Stop"

$argsList = @(
    "run", "-p", "code-cli-index", "--example", "locate_symbol_bench", "--",
    "--root", $Root,
    "--fixtures", $Fixtures,
    "--output", $Output
)

if ($FailOnMiss) {
    $argsList += "--fail-on-miss"
}
if ($ReuseIndex) {
    $argsList += "--reuse-index"
}

cargo @argsList
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
