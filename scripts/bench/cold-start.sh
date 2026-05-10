#!/usr/bin/env bash
set -euo pipefail

ROOT="."
OUTPUT="evals/results/cold-start-latest.json"
ITERATIONS=5
SCENARIO="all"
REUSE_INDEX=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --root)
      ROOT="${2:?--root requires a value}"
      shift 2
      ;;
    --output)
      OUTPUT="${2:?--output requires a value}"
      shift 2
      ;;
    --iterations)
      ITERATIONS="${2:?--iterations requires a value}"
      shift 2
      ;;
    --scenario)
      SCENARIO="${2:?--scenario requires a value}"
      shift 2
      ;;
    --reuse-index)
      REUSE_INDEX=1
      shift
      ;;
    -h|--help)
      echo "usage: scripts/bench/cold-start.sh [--root PATH] [--output PATH] [--iterations N] [--scenario all|text|glob|graph] [--reuse-index]"
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

ARGS=(
  run -p code-cli-core --release --example cold_start_bench --
  --root "$ROOT"
  --output "$OUTPUT"
  --iterations "$ITERATIONS"
  --scenario "$SCENARIO"
)

if [[ "$REUSE_INDEX" -eq 1 ]]; then
  ARGS+=(--reuse-index)
fi

cargo "${ARGS[@]}"
