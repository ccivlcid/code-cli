use anyhow::Result;
use std::path::{Path, PathBuf};

/// `code-cli install` builds the release binary and copies it to `~/.cargo/bin`.
pub(crate) async fn run_install() -> Result<()> {
    let project_root = match find_project_root(std::env::current_dir()?) {
        Some(root) => root,
        None => {
            eprintln!("Error: Could not find the code-cli project root.");
            eprintln!(
                "Run this command from the project directory, or use: cargo install --path ."
            );
            std::process::exit(1);
        }
    };
    let manifest = project_root.join("Cargo.toml");
    if !manifest.exists() {
        eprintln!("Error: Cargo.toml not found at {}.", manifest.display());
        std::process::exit(1);
    };
    ensure_windows_msvc_linker_available()?;

    let cargo_bin = dirs::home_dir()
        .map(|h| h.join(".cargo").join("bin"))
        .ok_or_else(|| anyhow::anyhow!("Cannot find home directory"))?;
    std::fs::create_dir_all(&cargo_bin)?;

    let exe_name = if cfg!(windows) {
        "code-cli.exe"
    } else {
        "code-cli"
    };
    let target_path = cargo_bin.join(exe_name);

    // Always build with the `tauri` workspace feature so the installed
    // binary ships the `pen-shell` subcommand and `/pen-edit` can launch
    // the Tauri dashboard. Without this flag the binary silently falls
    // back to the OS browser, which used to make `/pen-edit` look "broken
    // on Tauri" even though Tauri code was simply absent from the build.
    println!("Building release binary (with Tauri pen-shell)...");
    let status = tokio::process::Command::new("cargo")
        .args(["build", "--release", "--features", "tauri"])
        .current_dir(&project_root)
        .status()
        .await?;

    if !status.success() {
        eprintln!("Build failed.");
        std::process::exit(status.code().unwrap_or(1));
    }

    rotate_existing_binary(&target_path)?;

    let built_path = project_root.join("target").join("release").join(exe_name);
    std::fs::copy(&built_path, &target_path)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&target_path, std::fs::Permissions::from_mode(0o755))?;
    }

    println!("\nDone! Installed to: {}", target_path.display());
    if path_contains_dir(&cargo_bin) {
        println!("You can now run 'code-cli' from anywhere.");
    } else {
        println!(
            "Warning: {} is not on PATH, so 'code-cli' may not run from other directories.",
            cargo_bin.display()
        );
        println!("Add this directory to PATH, then open a new terminal.");
    }
    Ok(())
}

fn rotate_existing_binary(target_path: &Path) -> Result<()> {
    if !target_path.exists() || std::fs::remove_file(target_path).is_ok() {
        return Ok(());
    }

    let old_path = target_path.with_extension(if cfg!(windows) { "exe.old" } else { "old" });
    let _ = std::fs::remove_file(&old_path);
    std::fs::rename(target_path, &old_path).map_err(|e| {
        anyhow::anyhow!(
            "Cannot remove existing binary at {}.\nClose all running code-cli instances and retry.\n({})",
            target_path.display(),
            e
        )
    })?;
    println!("Existing binary renamed to .old.");
    Ok(())
}

fn find_project_root(start: PathBuf) -> Option<PathBuf> {
    for dir in start.ancestors() {
        if is_code_cli_project_root(dir) {
            return Some(dir.to_path_buf());
        }
    }
    None
}

fn is_code_cli_project_root(dir: &Path) -> bool {
    let manifest = dir.join("Cargo.toml");
    let src_main = dir.join("src").join("main.rs");
    if !manifest.exists() || !src_main.exists() {
        return false;
    }
    std::fs::read_to_string(manifest)
        .map(|content| content.contains("[package]") && content.contains("name = \"code-cli\""))
        .unwrap_or(false)
}

fn path_contains_dir(dir: &Path) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|entry| same_path_for_env(&entry, dir))
}

fn same_path_for_env(left: &Path, right: &Path) -> bool {
    normalize_path_for_env(left) == normalize_path_for_env(right)
}

fn normalize_path_for_env(path: &Path) -> String {
    let normalized = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string();

    if cfg!(windows) {
        normalized.to_ascii_lowercase()
    } else {
        normalized
    }
}

#[cfg(windows)]
fn ensure_windows_msvc_linker_available() -> Result<()> {
    let output = std::process::Command::new("rustc").arg("-vV").output()?;
    let rustc_info = String::from_utf8_lossy(&output.stdout);
    if !rustc_info.lines().any(|line| {
        line.strip_prefix("host:")
            .map(|host| host.contains("msvc"))
            .unwrap_or(false)
    }) {
        return Ok(());
    }

    if std::process::Command::new("where")
        .arg("link.exe")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
    {
        return Ok(());
    }

    eprintln!(
        "Warning: MSVC linker 'link.exe' not found in PATH.\n\
         \n\
         If the build fails with a linker error, install Visual Studio Build\n\
         Tools 2022 with the 'Desktop development with C++' workload, then\n\
         restart your shell so PATH picks it up.\n\
         \n\
         Quick install (PowerShell, run as Administrator):\n\
           winget install --id Microsoft.VisualStudio.2022.BuildTools \\\n\
             --override \"--quiet --add Microsoft.VisualStudio.Workload.VCTools \\\n\
             --includeRecommended\"\n\
         \n\
         Or download the installer manually:\n\
           https://aka.ms/vs/17/release/vs_BuildTools.exe\n\
         \n\
         If you already have Visual Studio installed, run this command from a\n\
         'Developer PowerShell for VS 2022' so link.exe is on PATH."
    );
    Ok(())
}

#[cfg(not(windows))]
fn ensure_windows_msvc_linker_available() -> Result<()> {
    Ok(())
}
