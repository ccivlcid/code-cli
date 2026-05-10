# code-cli-pen-shell

Tauri 2.x webview shell for the pen-pwa dashboard.

See `docs/PEN_TAURI_PLAN.md` for the design rationale.

## Spike workflow (Step 1-2 verification)

Step 1-2 produce a standalone test binary that opens a Tauri window pointing at
the running pen-server. This is the spike harness from §7 Step 2 and §10
spike checklist of `docs/PEN_TAURI_PLAN.md`.

```powershell
# Terminal A — start pen-server on 9515
cargo run -p code-cli-pen-server --example serve

# Terminal B — open the Tauri shell
cargo run -p code-cli-pen-shell --bin code-cli-pen-shell-test
```

A Tauri window titled `pen-pwa — code-cli` opens and loads the dashboard
from `http://127.0.0.1:9515`. `/health` flips from `no_app` to `ok` with a
token within ~2s of the window appearing — that confirms the bundled PWA
loaded, the WebSocket upgrade succeeded, and the dashboard registered.

### Spike acceptance criteria (§10 of PEN_TAURI_PLAN.md)

Auto-verified by the harness:

- [x] PWA loads (no white screen)
- [x] WebSocket connects (`/health` → `{status: "ok", token: ...}`)

Manual checks remaining (do these inside the running webview):

- [ ] Canvas drawing works (mouse/touch input)
- [ ] `window.open` (e.g. clicking an external link) — does it route to OS browser or stay in webview?
- [ ] Clipboard write (Cmd/Ctrl+C on a selection)
- [ ] File picker (drag-drop or upload button)
- [ ] DevTools open with right-click → Inspect (debug build only)

Issues found during spike should be filed and the design may need to fall back
to Option 2 or 3 from §2 of `PEN_TAURI_PLAN.md` if PWA compatibility is broken.

### Spike findings

Two structural fixes were required during the Step 2 run-through and are
captured below for reference:

1. **`capabilities/default.json` needs `remote.urls`.** The bundled
   pen-pwa imports `@tauri-apps/api`'s `event` module (it ships with
   `assets/event-*.js`), so even though no IPC commands are registered
   on the Rust side, the PWA's window-lifecycle hooks call
   `event.listen`. Tauri's default ACL only applies `core:default` to
   `local` URLs, so an http://127.0.0.1 page tripped the deny. The
   capability now allows `http://127.0.0.1:*` and `http://localhost:*`.
2. **`code-cli-pen-server::static_assets::serve_root` upgrades root WS.**
   The vendored pen-pwa opens its WebSocket against `ws://host:port/`,
   inheriting the upstream pen-pwa shape, while the Rust port had
   only registered `/ws`. `serve_root` now sniffs the `Upgrade` header
   and dispatches into `ws::handle_socket` when the request is a WS
   upgrade — `/ws` still works as a stable URL for tests and external
   clients. Regression is `ws_upgrade_at_root_path_succeeds_for_vendored_pwa`
   in `crates/code-cli-pen-server/tests/ws.rs`.

## Building prebuilt binaries

Tauri does not cross-compile cleanly on Windows hosts (wry/tao link against
host SDKs), so each platform's prebuilt is produced on a host of that
platform.

| Host | Output |
|---|---|
| Windows 11 (x64) | `npm/code-cli/prebuilt/win32-x64/code-cli.exe` via `scripts/stage-npm-package.ps1 -Tauri` |
| macOS (arm64) | `npm/code-cli/prebuilt/darwin-arm64/code-cli` via `bash scripts/stage-npm-package.sh --tauri` |
| macOS (x64, Intel) | `npm/code-cli/prebuilt/darwin-x64/code-cli` via `bash scripts/stage-npm-package.sh --tauri --target darwin-x64` |
| Linux (x64) | `npm/code-cli/prebuilt/linux-x64/code-cli` via `bash scripts/stage-npm-package.sh --tauri` |

The `embed-manifest` build step is gated on `cfg(target_os = "windows")` in
the workspace `build.rs`, so macOS/Linux builds skip it cleanly. WebView2 on
Windows, WKWebView on macOS, and WebKitGTK on Linux are picked up at runtime
by `wry` — no extra DLL/dylib is shipped alongside `code-cli`.

## Status

| Step | Status |
|---|---|
| 1. Crate scaffold | ✓ compiles, clippy clean |
| 2. PWA in webview | ✓ runtime spike verified — see "Spike findings" above |
| 3. `open_dashboard()` abstraction | ✓ implemented in `code-cli-tools::dashboard`; honours `CODE_CLI_PEN_USE_BROWSER=1` opt-out |
| 4. Lifecycle integration | ✓ shell slot + `shutdown_dashboard` wired through `src/main.rs::run_main` |
| 5. Build pipeline | ✓ `cargo build --release --features tauri` produces a runnable binary; `scripts/stage-npm-package.ps1 -Tauri` refreshes `npm/code-cli/prebuilt`. **No `cargo tauri build` required.** Workspace `build.rs` embeds the Common-Controls 6.0.0.0 manifest into the `code-cli` bin so `comctl32.dll!TaskDialogIndirect` resolves (without it, the loader binds to v5 comctl32 in System32 and the binary dies with `STATUS_ENTRYPOINT_NOT_FOUND` before `main`). |
| 6. WebView2 bootstrapper | not integrated — intentional. The `tauri.conf.json` `bundle.windows.webviewInstallMode = downloadBootstrapper` only fires from `cargo tauri bundle` (msi/nsis), and we ship a bare `code-cli.exe` over npm. Win10 hosts without WebView2 fall through to the OS-browser via `CODE_CLI_PEN_USE_BROWSER=1`. |
| 7. Documentation | ✓ `docs/RUNTIME_MODES.md` "pen-pwa Dashboard Surface" section + this README + `docs/PEN_TAURI_PLAN.md` §11 update. |
