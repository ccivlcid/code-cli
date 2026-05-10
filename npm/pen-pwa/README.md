# Bundled pen-pwa PWA

This directory holds a vendored copy of the pen-pwa dashboard PWA build,
which `code-cli-pen-server` embeds into the `code-cli` binary via `rust-embed`.

When a user runs `/pen-edit` in the TUI:

1. The pen-server binds `127.0.0.1:9515` (lazy `OnceCell`).
2. The browser is opened to `http://127.0.0.1:9515/`.
3. axum serves the PWA from `dist/` straight out of the binary — no network,
   no extra install step.

## License

The vendored assets are MIT-licensed — see `LICENSE-pen-pwa`. Attribution
also appears in the project root `NOTICE.md`.

## Refreshing

To pick up a new pen-pwa release, run from the repo root:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/refresh-pen-pwa.ps1 -Build
```

```bash
scripts/refresh-pen-pwa.sh --build
```

The script builds pen-pwa (assumed to live at `../pen-pwa` or
`pen-pwa_DIR`), copies `dist/`, and rewrites `pen-pwa_VERSION`. Pass
`--no-build` (or omit `-Build`) when the dist is already current.

## Why vendor and embed?

- `cargo install code-cli` must work without Bun, Node, or git submodules.
- Air-gapped users get a working `/pen-edit` offline.
- Single source of truth: the binary either has the PWA or it doesn't.

The 20 MB cost (mostly `canvaskit.wasm`) is acceptable as a one-time install
expense; the build pipeline pre-compresses with Brotli so the in-binary size
and over-the-wire transfer are both around a third of the raw bytes.
