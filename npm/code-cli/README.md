# code-cli

Installer and updater for the native `code-cli` coding agent.

Direct `npx` execution is intentionally disabled. Use `npx` only to install or
update the native binary:

```powershell
npx code-cli@latest install
npx code-cli@latest update
```

After installation:

```powershell
code-cli
```

The installer copies the platform-specific native binary to the user's npm
global binary directory when available. It also writes
`~/.code-cli/install.json`. Runtime configuration is still created by `code-cli`
on first launch.
