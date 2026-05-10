# `code-cli serve` Multi-Tenant Roadmap

This document captures the gap between the current `code-cli serve` (single-user
local automation surface) and the multi-user / team-host shape it would need to
become a viable backend for CI pipelines, shared developer instances, and
self-hosted Claude-Code-style installs. **Status: not started.** Listed here so
a future PR series can pick it up without re-discovering the design.

## Why this exists

`code-cli serve` is the only external entrypoint to code-cli now that IDE
integration is explicitly off the roadmap. The product positioning shift is:

> "The coding agent server you self-host on your team's machine."

That positioning requires multi-tenant primitives (per-user identity, isolation,
audit, quota) that the current `serve` does not have.

## Current state (as of v2 RAG Graph completion)

See `docs/API.md` for the full API. Server-shape facts relevant to this
roadmap:

| Surface | Current behaviour | Shortfall for team use |
|---|---|---|
| Auth | One bearer token via `--auth-token` / `CODE_CLI_AUTH_TOKEN`. Required for non-loopback bind, optional for loopback. | No way to issue / revoke per-user tokens. |
| Sessions | In-memory `HashMap<SessionId, Engine>`. Anyone holding the single token can read every session. | No ownership, no isolation. |
| Provider keys | Process env vars (`ANTHROPIC_API_KEY`, ...). Every request shares the same upstream key. | No per-user billing split, no key rotation per user. |
| Workspace (`cwd`) | One process, one `cwd`. | No way to scope user A to `/repos/A` and user B to `/repos/B`. |
| Rate limits | None server-side. | A single user can exhaust the shared upstream quota. |
| Audit | None. | No record of who called which tool when. |
| TLS | None — relies on external reverse proxy. | Friction for trial / single-machine team deployments. |
| Persistence | In-memory; `POST /api/sessions/save` is opt-in and manual. | Restarts lose state. |

## Target architecture

### Identity model

A single config file describes users; tokens are stored as **hashes** so the
plaintext never lives on disk after issuance.

```toml
# ~/.code-cli/serve.toml (new file — owned by the server, not the engine)
[server]
host = "0.0.0.0"
port = 3100
audit_log = "~/.code-cli/audit.log"
session_persist_dir = "~/.code-cli/sessions/serve"

[users.alice]
token_hash = "sha256:abcd…"       # plaintext supplied at issuance time only
provider = "anthropic"
api_key_env = "ALICE_ANTHROPIC_KEY"
allowed_workspaces = ["/repos/alice"]
hourly_token_cap = 100000

[users.bob]
token_hash = "sha256:efgh…"
provider = "openai"
api_key_env = "BOB_OPENAI_KEY"
allowed_workspaces = ["/repos/bob", "/repos/shared"]
```

A single `User` row resolves to: identity, upstream provider, upstream key
source, allowed cwd whitelist, hourly token cap.

### Request lifecycle

```text
HTTP request
  → Authorization: Bearer <plaintext token>
  → middleware hashes token, looks up user
       → 401 if no match
  → resolve {provider, api_key, allowed_cwd[], quota}
  → create-or-fetch Engine instance from a per-user pool
       → Engine inherits the user's provider + cwd whitelist
  → call audit_log.append({user, ts, route, tool?, outcome})
  → run engine
  → quota meter increments
```

### Session ownership

Sessions are namespaced by user id. The HTTP layer rejects any session id whose
owner ≠ requesting user. In-memory representation:

```rust
struct ServerSessionPool {
    by_user: HashMap<UserId, HashMap<SessionId, Arc<Engine>>>,
    // Inverted index for fast (session_id → user) ownership checks:
    owner_of: HashMap<SessionId, UserId>,
}
```

### Workspace containment

`Engine::new` already takes a `cwd`. The new requirement is that every per-user
session's cwd resolves inside one of the user's `allowed_workspaces`. Tools that
take paths (`Read`, `Write`, `Edit`, `Bash`, `Glob`, `Grep`) already pass through
`validate_file_path` — extend it to also reject paths outside the user's
allowed list.

### Quota enforcement

Per-user atomic `(window_start, tokens_used)` counter; checked on each
`PreMessage` hook. When over cap the request returns
`429 Too Many Requests` with the next reset time.

### Audit log

Append-only newline-delimited JSON at `~/.code-cli/audit.log`. One record per:
- session create / delete,
- prompt submission,
- tool call (name, success/failure, target if file path),
- permission denied,
- quota exceeded.

Rotation is the operator's responsibility (logrotate, etc.) — scope creep
otherwise.

## PR breakdown

Five PRs cover A–E from the priority table; F–H come after.

| PR | Scope | Dependencies | Risk |
|---|---|---|---|
| **A** | `serve.toml` schema, `User` resolution, hashed-token middleware. Rejects unauthorised. Single-user mode (current behaviour) preserved when `serve.toml` is absent. | none | Low — additive |
| **B** | Per-user session ownership in `ServerSessionPool`. Cross-user GET/DELETE returns 404 (not 403, to avoid existence oracle). | A | Medium — must add owner check on **every** session route |
| **C** | Workspace whitelist enforcement. `User.allowed_workspaces` + path validator hook in `code-cli-tools/src/traits.rs::validate_file_path`. | A | Medium — touches the file-tool security boundary, regression test required |
| **D** | Append-only audit log. Hook into `PreToolUse`/`PostToolUse` + session create/delete + auth events. | A | Low |
| **E** | Per-user hourly token-cap counter. `429` response when exhausted. | A, D | Low |
| F | TLS termination via `--tls-cert`/`--tls-key`. | none | Low |
| G | OpenAPI 3 schema export at `GET /api/openapi.json`. | none | Low |
| H | Automatic session persistence (write-through to `session_persist_dir`). | A, B | Medium — restart resilience needs a recovery path |

## Security gates

Every PR in this series **must**:

1. Add a regression test that confirms the boundary it introduces (auth bypass,
   cross-user session access, path escape, quota under-count).
2. Pass `cargo clippy --workspace --all-targets -- -D warnings`.
3. Document the threat it mitigates in its PR description so a reviewer can
   confirm the test really covers the boundary.

The current `validate_file_path` test pattern in `code-cli-tools` is the model
to follow: the test pretends to be a malicious caller and asserts the
boundary holds.

## Out of scope (intentional)

- **OIDC / SSO integration.** Static token hashes only for v1. Keep the auth
  surface tiny.
- **In-band token issuance API.** Tokens are minted offline (`code-cli
  admin issue-token <user>` CLI subcommand is fine; an HTTP `POST /admin/users`
  endpoint is not).
- **Web UI.** This is a backend; UIs build on top.
- **Cluster mode / multi-process.** Single binary, single host. Horizontal
  scaling is a separate document.

## Open questions to resolve before PR A starts

1. Where do we store the plaintext token at issuance time? Assumption: emit
   to stdout once, never persist. Operator's job to put it in a password
   manager.
2. How is `serve.toml` reloaded? Hot-reload on SIGHUP, restart-only, or
   filesystem-watch? Restart-only is simplest and matches the current
   "config changes require restart" rule for `~/.code-cli/config.toml`.
3. Do we add a `[users.<name>.disabled_tools]` per-user override for the tool
   registry? It composes with the existing `[project].disabled_tools` rule
   but adds another decision point. Recommendation: defer until a real
   request justifies the complexity.

## Related

- `docs/API.md` — current single-token API.
- `crates/code-cli-server/` — server crate (the surface that grows).
- `crates/code-cli-tools/src/traits.rs` (`validate_file_path`) — the existing path
  containment primitive that PR C extends.
