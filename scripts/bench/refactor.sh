#!/usr/bin/env bash
set -euo pipefail

ROOT="."
FIXTURES="evals/refactor/fixtures.jsonl"
OUTPUT="evals/results/refactor-latest.json"
FAIL_ON_MISS=0
REAL_AST_GREP_SMOKE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      ROOT="${2:?--root requires a value}"
      shift 2
      ;;
    --fixtures)
      FIXTURES="${2:?--fixtures requires a value}"
      shift 2
      ;;
    --output)
      OUTPUT="${2:?--output requires a value}"
      shift 2
      ;;
    --fail-on-miss)
      FAIL_ON_MISS=1
      shift
      ;;
    --real-ast-grep-smoke)
      REAL_AST_GREP_SMOKE=1
      shift
      ;;
    -h|--help)
      cat <<'EOF'
usage: scripts/bench/refactor.sh [options]

Options:
  --root PATH          Repository root. Default: current directory.
  --fixtures PATH      JSONL fixture file. Default: evals/refactor/fixtures.jsonl.
  --output PATH        JSON report path. Default: evals/results/refactor-latest.json.
  --fail-on-miss       Exit non-zero if any fixture fails.
  --real-ast-grep-smoke
                       Also run an optional real ast-grep/sg smoke if a binary is available.
EOF
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

ARGS=("run" "-p" "code-cli-tools" "--example" "refactor_bench" "--" "--root" "$ROOT" "--fixtures" "$FIXTURES" "--output" "$OUTPUT")
if [[ "$FAIL_ON_MISS" == "1" ]]; then
  ARGS+=("--fail-on-miss")
fi
if [[ "$REAL_AST_GREP_SMOKE" == "1" ]]; then
  ARGS+=("--real-ast-grep-smoke")
fi

cargo "${ARGS[@]}"
