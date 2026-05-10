#!/usr/bin/env bash
# Sync the vendored pen-pwa PWA bundle from a local sibling clone.
# Usage:
#   scripts/refresh-pen-pwa.sh [--build] [--source PATH]
# Env: pen-pwa_DIR overrides default source path.

set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dest="$repo/npm/pen-pwa/dist"
source_dir="${pen-pwa_DIR:-$repo/../pen-pwa}"
do_build=0

while (( $# )); do
    case "$1" in
        --build) do_build=1; shift ;;
        --source) source_dir="$2"; shift 2 ;;
        --no-build) do_build=0; shift ;;
        -h|--help)
            sed -n '2,7p' "$0"; exit 0 ;;
        *) echo "unknown arg: $1" >&2; exit 2 ;;
    esac
done

if [[ ! -d "$source_dir" ]]; then
    echo "pen-pwa source not found: $source_dir" >&2
    echo "Pass --source PATH or set pen-pwa_DIR." >&2
    exit 1
fi

if (( do_build )); then
    pushd "$source_dir" >/dev/null
    [[ -d node_modules ]] || bun install
    bun run build
    popd >/dev/null
fi

# vite outputs to packages/editor-server/public when bundling for the
# embedded editor-server. Prefer that path; fall back to dist/ for older
# checkouts where the bundle still landed in <repo>/dist/.
candidate="$source_dir/packages/editor-server/public"
[[ -f "$candidate/index.html" ]] || candidate="$source_dir/dist"
if [[ ! -f "$candidate/index.html" ]]; then
    echo "Source dist not found in $source_dir. Re-run with --build." >&2
    exit 1
fi

mkdir -p "$dest"
rm -rf "$dest"/*
cp -R "$candidate/." "$dest/"

# Re-apply code-cli ACP_AGENTS + filter patches.
constants=$(ls "$dest"/assets/constants-*.js 2>/dev/null | head -1)
if [[ -n "$constants" ]]; then
    needle='},{id:`gemini-cli`,name:`Gemini CLI`,command:`gemini`,args:[`--acp`]}]'
    replacement='},{id:`gemini-cli`,name:`Gemini CLI`,command:`gemini`,args:[`--acp`]},{id:`code-cli`,name:`code-cli`,command:`code-cli`,args:[`--print`,`--output-format`,`stream-json`,`-p`]}]'
    if grep -q -F -- "$needle" "$constants"; then
        perl -i -pe 'BEGIN{undef $/;} s/\Q'"$needle"'\E/'"$replacement"'/g' "$constants"
        echo "Applied ACP_AGENTS patch -> code-cli entry registered"
    else
        echo "WARN: ACP_AGENTS needle not found in $(basename "$constants"); code-cli entry NOT registered." >&2
    fi
fi
# The browser-mode filter needle used to live in index-*.js, but lazy-loading
# ChatPanel can move it to ChatPanel-*.js (or any chunk that pulls in
# use-chat). Search every JS chunk and patch the first one that carries it.
needle2='.filter(e=>e.id===`claude-code`)'
replacement2='.filter(e=>e.id===`claude-code`||e.id===`code-cli`)'
filter_target=$(grep -l -F -- "$needle2" "$dest"/assets/*.js 2>/dev/null | head -1)
if [[ -n "$filter_target" ]]; then
    perl -i -pe 'BEGIN{undef $/;} s/\Q'"$needle2"'\E/'"$replacement2"'/g' "$filter_target"
    echo "Applied browser-mode filter patch in $(basename "$filter_target") -> code-cli visible in dropdown"
else
    echo "WARN: Browser-mode filter needle not found in any chunk; code-cli WILL NOT appear in dropdown." >&2
fi

# Regenerate the favicon family from logo.svg. Upstream public/ ships
# 26 B text-stub placeholders ("../desktop/icons/32x32.png" etc) that vite
# copies into dist/ as-is, so without this step the dashboard's app logo
# (AppMenu.vue:79 `<img src="/favicon-32.png">`) renders as a broken-image
# icon. The regenerator uses @resvg/resvg-js (pure WASM, no native deps).
favicon_script="$repo/scripts/favicon-tool/regenerate.mjs"
if [[ -f "$favicon_script" ]]; then
    if bun run "$favicon_script"; then
        echo "Regenerated favicon-32/128, apple-touch-icon, favicon.ico from logo.svg"
    else
        echo "WARN: Favicon regeneration failed; dist/favicon-*.png will remain broken stubs." >&2
    fi
else
    echo "WARN: scripts/favicon-tool/regenerate.mjs missing; favicons WILL stay as broken stubs from upstream." >&2
fi

version=$(node -p "require('$source_dir/package.json').version" 2>/dev/null || \
          grep -o '"version":[^,]*' "$source_dir/package.json" | head -1 | tr -d ' ",' | cut -d: -f2)
sha=$(git -C "$source_dir" rev-parse HEAD)
date=$(git -C "$source_dir" show -s --format=%cI HEAD)

cat > "$repo/npm/pen-pwa/pen-pwa_VERSION" <<EOF
pen-pwa-app v$version
commit: $sha
date:   $date
source: $source_dir
EOF

count=$(find "$dest" -type f | wc -l | tr -d ' ')
size=$(du -sh "$dest" 2>/dev/null | cut -f1)
echo
echo "OK  Synced PWA bundle"
echo "    Source : $source_dir"
echo "    Version: v$version  ($sha)"
echo "    Files  : $count ($size)"
echo
echo "Next: cargo build --release  &&  code-cli"
