#!/usr/bin/env bash
set -euo pipefail

ROOT="."
FIXTURES="evals/locate_symbol/fixtures.jsonl"
OUTPUT="evals/results/locate-symbol-latest.json"
FAIL_ON_MISS=0
REUSE_INDEX=0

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
    --reuse-index)
      REUSE_INDEX=1
      shift
      ;;
    -h|--help)
      echo "usage: scripts/bench/locate-symbol.sh [--root PATH] [--fixtures PATH] [--output PATH] [--fail-on-miss] [--reuse-index]"
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

ARGS=(
  run -p code-cli-index --example locate_symbol_bench --
  --root "$ROOT"
  --fixtures "$FIXTURES"
  --output "$OUTPUT"
)

if [[ "$FAIL_ON_MISS" -eq 1 ]]; then
  ARGS+=(--fail-on-miss)
fi
if [[ "$REUSE_INDEX" -eq 1 ]]; then
  ARGS+=(--reuse-index)
fi

cargo "${ARGS[@]}"
