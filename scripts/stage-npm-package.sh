#!/usr/bin/env bash
# Stage the current release binary into the npm package prebuilt layout.
#
# Bash counterpart of `scripts/stage-npm-package.ps1` for macOS and Linux
# build hosts. Mirrors the same flag surface so the README can reference
# either invocation.
#
# Usage:
#   scripts/stage-npm-package.sh [--target TRIPLET] [--skip-build] [--tauri]
#
# --target   Triplet to stage (default: detected from `uname` + arch).
#            Allowed: linux-x64, linux-arm64, darwin-x64, darwin-arm64.
#            (win32-* targets stay on the .ps1 side.)
# --skip-build  Skip `cargo build --release`; reuse the existing artifact.
# --tauri    Build with `--features tauri` so the staged binary embeds the
#            pen-pwa webview shell. Per docs/PEN_TAURI_PLAN.md §6.4
#            prebuilt bundles ship with this on; local source builds default
#            to off.

set -euo pipefail

target=""
skip_build=0
tauri=0

while (( $# )); do
    case "$1" in
        --target) target="$2"; shift 2 ;;
        --skip-build) skip_build=1; shift ;;
        --tauri) tauri=1; shift ;;
        -h|--help)
            sed -n '2,18p' "$0"; exit 0 ;;
        *) echo "unknown arg: $1" >&2; exit 2 ;;
    esac
done

if [[ -z "$target" ]]; then
    case "$(uname -s)" in
        Darwin)
            case "$(uname -m)" in
                arm64)  target="darwin-arm64" ;;
                x86_64) target="darwin-x64" ;;
                *) echo "unsupported macOS arch: $(uname -m)" >&2; exit 2 ;;
            esac ;;
        Linux)
            case "$(uname -m)" in
                aarch64) target="linux-arm64" ;;
                x86_64)  target="linux-x64" ;;
                *) echo "unsupported Linux arch: $(uname -m)" >&2; exit 2 ;;
            esac ;;
        *) echo "use stage-npm-package.ps1 on Windows" >&2; exit 2 ;;
    esac
fi

case "$target" in
    linux-x64|linux-arm64|darwin-x64|darwin-arm64) ;;
    *) echo "invalid --target: $target" >&2; exit 2 ;;
esac

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
package_dir="$repo/npm/code-cli"
prebuilt_dir="$package_dir/prebuilt/$target"
exe_name="code-cli"
built="$repo/target/release/$exe_name"
dest="$prebuilt_dir/$exe_name"

if (( skip_build == 0 )); then
    pushd "$repo" >/dev/null
    if (( tauri == 1 )); then
        cargo build --release --features tauri
    else
        cargo build --release
    fi
    popd >/dev/null
fi

if [[ ! -f "$built" ]]; then
    echo "Built binary not found: $built" >&2
    exit 1
fi

mkdir -p "$prebuilt_dir"
cp -f "$built" "$dest"
chmod +x "$dest"

echo "Staged $target binary:"
echo "  $dest"
echo
echo "Publish from:"
echo "  $package_dir"
