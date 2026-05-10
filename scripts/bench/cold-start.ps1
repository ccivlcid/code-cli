param(
    [string]$Root = ".",
    [string]$Output = "evals/results/cold-start-latest.json",
    [int]$Iterations = 5,
    [ValidateSet("all", "text", "glob", "graph")]
    [string]$Scenario = "all",
    [switch]$ReuseIndex
)

$ErrorActionPreference = "Stop"

$argsList = @(
    "run", "-p", "code-cli-core", "--release", "--example", "cold_start_bench", "--",
    "--root", $Root,
    "--output", $Output,
    "--iterations", $Iterations,
    "--scenario", $Scenario
)

if ($ReuseIndex) {
    $argsList += "--reuse-index"
}

cargo @argsList
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
