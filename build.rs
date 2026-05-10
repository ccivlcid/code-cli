// Workspace-root build script for the `code-cli` binary.
//
// Embeds a Windows side-by-side manifest declaring a dependency on
// Common-Controls 6.0.0.0 when `--features tauri` is on. Tauri/wry
// transitively import `TaskDialogIndirect` from comctl32.dll, which lives
// only in the v6 SxS comctl32. Without the manifest the Windows loader
// resolves comctl32.dll to the v5 binary in System32 (which lacks
// TaskDialogIndirect) and the process dies with STATUS_ENTRYPOINT_NOT_FOUND
// before `main` runs.
//
// `tauri-build` already embeds an equivalent manifest into binaries that
// live in a Tauri app crate (the spike binary in `code-cli-pen-shell`), so
// this build script only fixes the workspace-root `code-cli` binary. The
// default `new_manifest` from `embed-manifest` already declares the
// Common-Controls 6.0.0.0 dependency we need.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    {
        if std::env::var_os("CARGO_FEATURE_TAURI").is_some() {
            use embed_manifest::{embed_manifest, new_manifest};
            embed_manifest(new_manifest("CodeCli.Agent.Cli"))
                .expect("embed Windows manifest for code-cli");
        }
    }
}
