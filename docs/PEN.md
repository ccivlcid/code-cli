# Pen — pen-pwa dashboard from code-cli

`code-cli` ships with a built-in pen-pwa dashboard. You drive it from
the TUI with `/pen-edit "<도메인 설명>"` and the model takes care of the
rest — `.jsx` stub, browser bind, canvas rendering, save round-trip.

No marketplace install. No Node sidecar. No external editor-server. The
entire pen-server is in-process Rust (axum + tokio-tungstenite) and the
dashboard front-end is a browser PWA at `http://127.0.0.1:9515`.

> The dashboard PWA itself is not yet bundled with the binary — that
> lands in Phase 2 of the integration plan. Until then, point any
> existing pen-pwa-compatible PWA at the URL above, or use the
> `/pen-edit-no-open` flow which prints the URL and waits for you to
> open it manually.

## Quick start

```text
code-cli
> /pen-edit "공지사항 화면"
```

What happens:

1. The TUI infers screen type (admin vs business) from your description
   and resolves a domain slug (`notice` for `공지사항 화면` after the
   model picks it).
2. Browser opens at `http://127.0.0.1:9515` (auto, unless suppressed —
   see [Browser open policy](#browser-open-policy)).
3. The model writes `docs/specs/images/<domain>/<domain>.jsx` as a
   minimal stub matching the screen-type sizing rules.
4. The model calls `Pen{action: open_jsx}` to bind that file as the
   current document.
5. The model grows the canvas section by section via `Pen{action: rpc}`
   (`render`, `set_fill`, `batch_update`, …).
6. You press `Ctrl+S` in the dashboard. The dashboard auto-saves through
   `/ai/save-jsx` to the bound `.jsx` path.
7. Done. The `.jsx` file is git-diffable; future `/pen-edit "공지사항
   디자인 수정"` rebinds the same file and continues.

## Slash commands

| Command                     | When to use                                                                         |
|-----------------------------|--------------------------------------------------------------------------------------|
| `/pen-edit <설명>`          | Default. Opens browser unless env or session signals say otherwise.                  |
| `/pen-edit-no-open <설명>`  | Manual. URL is shown in the system message; you open the browser yourself.           |

Both accept the same `<설명>` argument and run the same workflow
prompt. Only the browser-open decision differs.

## Browser open policy

Layered priority for `/pen-edit` (the smart variant):

```text
1. Slash variant
   /pen-edit-no-open  → never opens
   /pen-edit          → falls through to 2-3
2. ENV
   CODE_CLI_PEN_NO_OPEN=1 → skip
3. Headless detection
   - SSH_CONNECTION / SSH_TTY set
   - Linux: $DISPLAY and $WAYLAND_DISPLAY both empty
   - Windows: SESSIONNAME is non-Console
   any of the above → skip
4. Default → open
```

The system message tells you which branch fired (`opening browser`,
`skipped (CODE_CLI_PEN_NO_OPEN=1)`, `skipped (headless session)`,
`manual: open <url> in any browser`) so you can debug at a glance.

### SSH / headless

```text
ssh -L 9515:localhost:9515 user@server
code-cli
> /pen-edit "공지사항 화면"
○ /pen-edit (admin) docs/specs/images/notice/notice.jsx — skipped (headless session) → port-forward http://127.0.0.1:9515 and open locally
```

Open the forwarded URL in your local browser; the model will pick up the
connection on its next `Pen{action: health}` probe.

## Pen tool surface

The model sees `Pen` as one tool with four actions, picked via the
`action` field:

| Action     | Required             | Optional             | Returns                                  |
|------------|----------------------|----------------------|------------------------------------------|
| `health`   | —                    | —                    | `{status, token, url}`                   |
| `rpc`      | `command`            | `args`               | Whatever the dashboard returns           |
| `open_jsx` | `path`               | `projectRoot`        | `{ok, path, bytes, rootId}`              |
| `save_jsx` | `content`            | `path` (defaults to last opened) | `{ok, path, bytes}`           |

Wire details (the model handles these for you, but useful for debugging):

- `rpc` body becomes `{type: "request", id: <uuid>, command, args}` over
  the WebSocket. The dashboard responds with
  `{type: "response", id, ok, result | error}` and the matching id
  resolves the in-flight call.
- `open_jsx` reads the file off disk, sends a `load-jsx` command, then
  waits up to `open_jsx_ack_timeout` (3s default) for the dashboard to
  acknowledge with `rootId`. A null `rootId` means "dashboard didn't ack
  in time, but everything else is fine" — the call still succeeds.
- `save_jsx` writes through `tokio::fs::write` and remembers the path so
  the next `save_jsx` without an explicit `path` lands in the same file.

### Path validation

Every `.jsx` path goes through `validate_jsx_path`:

- Must be a non-empty string.
- No null byte (`\0`).
- Resolves relative paths against the server's cwd.
- Lexically normalized (`./` and `../` resolved without touching the
  filesystem).
- Must end in `.jsx` (case-insensitive).

This is defense-in-depth — the routes are localhost-only already, but
extension-pinning blocks accidental writes to config / script files.

## Project files generated

For each domain you design, files land under `docs/specs/images/<domain>/`:

```text
docs/specs/images/notice/
├── notice.jsx          # design source — git-diffable, refresh on save
├── notice.css          # (optional) implementation CSS
└── notice-*.png        # (optional) rendered captures
```

The `.jsx` is the source of truth: re-running `/pen-edit "<설명>"` for
the same domain rebinds and continues. Direct hand-edits to the file
also work — the dashboard re-renders when you bind it again.

## Hard rules the model follows

- **Frontend only.** The workflow prompt explicitly forbids generating
  Java, SQL, JSP, or any backend code. If you ask for backend, the
  model will refuse and remind you what `/pen-edit` is for.
- **No source files outside `docs/specs/images/`.** The `Pen` tool only
  writes `.jsx` files via `save_jsx`; implementation code is your job.
- **Asks once when ambiguous.** If the screen type isn't clear from
  your description (and no admin/business keywords match), the model
  asks before writing the stub.

## Configuration

`PenServerConfig` defaults (used by the registered tool):

| Field                    | Default              | What it controls                                          |
|--------------------------|----------------------|------------------------------------------------------------|
| `host`                   | `127.0.0.1`          | Bind interface. Localhost-only by design.                  |
| `port`                   | `9515`               | TCP port. Mirrors upstream pen-pwa.                   |
| `rpc_timeout`            | `30s`                | Per-call deadline for `Pen{action: rpc}` and `open_jsx`'s rpc map. |
| `open_jsx_ack_timeout`   | `3s`                 | Short ack window for the `load-jsx` round-trip.            |

These are programmatic only today — surfacing them as `~/.code-cli/config.toml`
keys is a Phase 5 follow-up.

## Troubleshooting

| Symptom                                              | Diagnosis                                                                                | Fix                                                                                       |
|------------------------------------------------------|------------------------------------------------------------------------------------------|-------------------------------------------------------------------------------------------|
| `Pen{action: rpc}` returns `Pen.rpc: dashboard is not connected.` | Browser not open or has not registered yet.                                              | Open `http://127.0.0.1:9515`. Reload if the tab was already open before code-cli started.   |
| `Pen.rpc: rpc timed out after 30s`                    | Dashboard accepted the request but didn't respond in time (heavy operation, or hung tab). | Reload the tab. If it persists, increase `rpc_timeout` (programmatic — see above).         |
| `Pen.open_jsx: read failed: …`                        | The `.jsx` file doesn't exist yet, or path is wrong.                                     | Step 1 of the workflow writes the stub before binding. If you skipped it, run `/pen-edit` again. |
| `Pen.save_jsx: write failed: …`                       | Disk full / permissions / antivirus.                                                     | Verify the target path is writable.                                                        |
| `Pen.save_jsx: invalid path: path must end with .jsx` | Caller passed a path with a different extension.                                         | Use a `.jsx` path. The save endpoint won't write `.txt`/`.json`/etc. by design.            |
| Browser opens but `health` keeps returning `no_app`   | Two code-cli instances racing for port 9515.                                              | Stop the other instance. Future config will let you change the port.                       |

## Internals

If you want to look under the hood:

- Pen-server: `crates/code-cli-pen-server/` (axum + tokio-tungstenite).
- Pen tool (model surface): `crates/code-cli-tools/src/pen.rs`.
- Slash commands: `crates/code-cli-tui/src/commands/pen_edit.rs`.
- Design rationale: [`docs/PEN_INTEGRATION_PLAN.md`](PEN_INTEGRATION_PLAN.md).

## Status

Implemented (this release):

- `code-cli-pen-server` with `/health`, `/ws`, `/rpc`, `/ai/open-jsx`,
  `/ai/save-jsx`, `/events`.
- In-process API: `PenServerHandle::{health, rpc, open_jsx, save_jsx,
  subscribe_events}`.
- `Pen` tool with `health`, `rpc`, `open_jsx`, `save_jsx` actions.
- `/pen-edit`, `/pen-edit-no-open` slash commands.

Not yet (planned):

- Bundled PWA assets via `rust-embed` (Phase 2). Today the server runs
  but does not serve the dashboard front-end; you point your existing
  pen-pwa-compatible PWA at the URL.
- `/pen-inspect`, `/pen-export`, `/pen-monitor` slash commands
  (Phase 5).
- `Pen{action: save_jsx}` integration with the standard `Write`
  permission gate (Phase 5).
- Korean → Romanized domain slug fallback (Phase 5; today empty
  ASCII slug falls back to `design`).
