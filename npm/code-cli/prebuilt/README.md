# Prebuilt Binaries

Publish builds must stage platform binaries here before `npm publish`.

Expected layout:

```text
prebuilt/
  win32-x64/code-cli.exe
  win32-arm64/code-cli.exe
  linux-x64/code-cli
  linux-arm64/code-cli
  darwin-x64/code-cli
  darwin-arm64/code-cli
```

Only publish platforms that are ready to support. The installer fails with a
clear error when a user's platform binary is missing.
