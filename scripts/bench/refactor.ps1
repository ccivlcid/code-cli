param(
    [string]$Root = ".",
    [string]$Fixtures = "evals/refactor/fixtures.jsonl",
    [string]$Output = "evals/results/refactor-latest.json",
    [switch]$FailOnMiss,
    [switch]$RealAstGrepSmoke
)

$ErrorActionPreference = "Stop"

$argsList = @(
    "run", "-p", "code-cli-tools", "--example", "refactor_bench", "--",
    "--root", $Root,
    "--fixtures", $Fixtures,
    "--output", $Output
)

if ($FailOnMiss) {
    $argsList += "--fail-on-miss"
}
if ($RealAstGrepSmoke) {
    $argsList += "--real-ast-grep-smoke"
}

cargo @argsList
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
