#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PS_SCRIPT="$SCRIPT_DIR/all.ps1"

if command -v pwsh >/dev/null 2>&1; then
  PS_BIN="pwsh"
elif command -v powershell >/dev/null 2>&1; then
  PS_BIN="powershell"
else
  echo "error: this wrapper needs pwsh or powershell. Run scripts/bench/all.ps1 directly on Windows." >&2
  exit 127
fi

ARGS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      ARGS+=("-Root" "${2:?--root requires a value}")
      shift 2
      ;;
    --output-prefix)
      ARGS+=("-OutputPrefix" "${2:?--output-prefix requires a value}")
      shift 2
      ;;
    --cold-start-iterations)
      ARGS+=("-ColdStartIterations" "${2:?--cold-start-iterations requires a value}")
      shift 2
      ;;
    --cold-start-scenario)
      ARGS+=("-ColdStartScenario" "${2:?--cold-start-scenario requires a value}")
      shift 2
      ;;
    --reuse-index)
      ARGS+=("-ReuseIndex")
      shift
      ;;
    -h|--help)
      cat <<'EOF'
usage: scripts/bench/all.sh [options]

Options:
  --root PATH                    Repository root. Default: current directory.
  --output-prefix PATH           Report prefix without extension.
                                  Default: evals/results/code-cli-eval-report-latest
  --cold-start-iterations N      Cold-start samples per scenario. Default: 1.
  --cold-start-scenario NAME     all|text|glob|graph. Default: all.
  --reuse-index                  Reuse the local graph index when supported.
EOF
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

"$PS_BIN" -ExecutionPolicy Bypass -File "$PS_SCRIPT" "${ARGS[@]}"
