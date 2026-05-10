#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PS_SCRIPT="$SCRIPT_DIR/verify.ps1"

if command -v pwsh >/dev/null 2>&1; then
  PS_BIN="pwsh"
elif command -v powershell >/dev/null 2>&1; then
  PS_BIN="powershell"
else
  echo "error: this wrapper needs pwsh or powershell. Run scripts/ci/verify.ps1 directly on Windows." >&2
  exit 127
fi

ARGS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      ARGS+=("-Root" "${2:?--root requires a value}")
      shift 2
      ;;
    --artifact-dir)
      ARGS+=("-ArtifactDir" "${2:?--artifact-dir requires a value}")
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
    --skip-workspace-tests)
      ARGS+=("-SkipWorkspaceTests")
      shift
      ;;
    -h|--help)
      cat <<'EOF'
usage: scripts/ci/verify.sh [options]

Runs the repository-local CI gate without creating or requiring a workflow file.

Options:
  --root PATH                    Repository root. Default: current directory.
  --artifact-dir PATH            Directory for logs, reports, and PR summary.
                                  Default: evals/results/ci
  --cold-start-iterations N      Cold-start samples per scenario. Default: 1.
  --cold-start-scenario NAME     all|text|glob|graph. Default: text.
  --reuse-index                  Reuse the local graph index when supported.
  --skip-workspace-tests         Skip cargo test --workspace for a faster smoke.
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
