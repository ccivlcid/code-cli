//! Build-time PWA bundling.
//!
//! Mirrors `npm/pen-pwa/dist/` into `$OUT_DIR/pwa-bundle/` and writes a
//! Brotli-compressed sibling (`<name>.br`) for every text-y / wasm asset. The
//! runtime in `static_assets.rs` then `rust-embed`s `$OUT_DIR/pwa-bundle/` so
//! the binary ships everything needed to serve `/pen-edit`'s dashboard
//! offline, with `Content-Encoding: br` for clients that advertise it.
//!
//! Why pre-compress at build time rather than on every request?
//! - canvaskit.wasm (~7 MB raw) compresses ~3-4x with Brotli but is far too
//!   expensive to compress per-request on a hot path.
//! - Pre-compression turns the per-request cost into zero-copy `&'static`
//!   slice reads from the binary.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use brotli::enc::BrotliEncoderParams;
use walkdir::WalkDir;

/// Brotli window (lgwin). 22 = 4 MiB sliding window — fits the largest
/// asset (canvaskit.wasm) and matches typical CDN defaults.
const BROTLI_WINDOW: i32 = 22;

/// Brotli quality picked from the active cargo profile. Quality 11 is
/// the maximum (slowest, smallest); 8 is ~3× faster and still produces
/// near-optimal output for our wasm/text mix. Dev iteration was paying
/// 5+ minutes for q=11 on a cold rebuild — release builds keep q=11 so
/// the shipped binary stays as small as possible.
fn brotli_quality() -> i32 {
    let profile = std::env::var("PROFILE").unwrap_or_default();
    if profile == "release" { 11 } else { 8 }
}

/// Files smaller than this aren't worth compressing — the .br header alone
/// is ~5 bytes and decoding overhead can outweigh transfer savings on tiny
/// JSON manifests. The threshold also avoids spamming `_redirects` or empty
/// files into the bundle.
const COMPRESS_MIN_BYTES: u64 = 256;

/// Extensions whose content benefits from extra Brotli on top of whatever
/// internal compression they may already have.
const COMPRESSIBLE_EXTS: &[&str] = &[
    "js",
    "mjs",
    "cjs",
    "css",
    "html",
    "htm",
    "wasm",
    "json",
    "svg",
    "ttf",
    "otf",
    "txt",
    "map",
    "webmanifest",
    "xml",
];

fn main() {
    let manifest_dir = PathBuf::from(env_or_panic("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env_or_panic("OUT_DIR"));
    let bundle_dir = out_dir.join("pwa-bundle");

    // Source lives at <repo>/npm/pen-pwa/dist/.
    let src = manifest_dir.join("../../npm/pen-pwa/dist");
    let src = src.canonicalize().unwrap_or(src);

    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed=build.rs");

    // Always reset the bundle dir so a deleted source file disappears from
    // the binary on the next build.
    if bundle_dir.exists() {
        let _ = fs::remove_dir_all(&bundle_dir);
    }
    fs::create_dir_all(&bundle_dir).expect("create OUT_DIR/pwa-bundle");

    if !src.join("index.html").exists() {
        // Don't fail the build — emit a loud warning and ship a stub so the
        // crate compiles. /pen-edit will surface the missing bundle to the
        // user at runtime via static_assets.rs.
        println!(
            "cargo:warning=code-cli-pen-server: npm/pen-pwa/dist/index.html missing. \
             Run scripts/refresh-pen-pwa.ps1 to vendor the pen-pwa PWA. \
             /pen-edit will return 404 until then."
        );
        write_stub(&bundle_dir);
        return;
    }

    let mut total = 0u64;
    let mut compressed_total = 0u64;
    let mut compressed_count = 0usize;

    for entry in WalkDir::new(&src).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(&src)
            .expect("walkdir under src")
            .to_path_buf();
        let dest = bundle_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).expect("create asset parent");
        }
        fs::copy(entry.path(), &dest).expect("copy asset");
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        total += bytes;

        if should_compress(&rel, bytes)
            && let Some(br) = compress_brotli(&dest)
        {
            compressed_total += br;
            compressed_count += 1;
        }
    }

    println!(
        "cargo:warning=code-cli-pen-server: bundled PWA — {raw_mb:.2} MiB raw, \
         {n} assets brotli-compressed ({br_mb:.2} MiB)",
        raw_mb = total as f64 / (1024.0 * 1024.0),
        n = compressed_count,
        br_mb = compressed_total as f64 / (1024.0 * 1024.0),
    );
}

fn should_compress(rel: &Path, bytes: u64) -> bool {
    if bytes < COMPRESS_MIN_BYTES {
        return false;
    }
    let Some(ext) = rel.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    COMPRESSIBLE_EXTS.iter().any(|c| *c == ext)
}

fn compress_brotli(path: &Path) -> Option<u64> {
    let mut input = match fs::File::open(path) {
        Ok(f) => f,
        Err(err) => {
            println!(
                "cargo:warning=code-cli-pen-server: failed to open {}: {err}",
                path.display()
            );
            return None;
        }
    };
    let mut buf = Vec::new();
    if input.read_to_end(&mut buf).is_err() {
        return None;
    }
    let params = BrotliEncoderParams {
        quality: brotli_quality(),
        lgwin: BROTLI_WINDOW,
        ..Default::default()
    };

    let mut br_path = path.to_path_buf();
    let new_name = format!(
        "{}.br",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("asset"),
    );
    br_path.set_file_name(new_name);

    let mut out = match fs::File::create(&br_path) {
        Ok(f) => f,
        Err(_) => return None,
    };
    let mut input_slice: &[u8] = &buf;
    if brotli::BrotliCompress(&mut input_slice, &mut out, &params).is_err() {
        let _ = fs::remove_file(&br_path);
        return None;
    }
    if out.flush().is_err() {
        return None;
    }
    let len = fs::metadata(&br_path).map(|m| m.len()).unwrap_or(0);
    // Drop the .br variant when it ends up larger than the raw asset (rare —
    // happens for already-compressed payloads we incorrectly classified).
    if len >= buf.len() as u64 {
        let _ = fs::remove_file(&br_path);
        return None;
    }
    Some(len)
}

fn write_stub(bundle_dir: &Path) {
    let stub = "<!doctype html><meta charset=utf-8><title>code-cli pen-edit</title>\
                <body style=\"font-family:system-ui;padding:2rem;max-width:48rem\">\
                <h1>pen-pwa PWA bundle is missing</h1>\
                <p>The <code>code-cli</code> binary was built without the vendored \
                PWA at <code>npm/pen-pwa/dist/</code>.</p>\
                <p>From the repo root, run <code>scripts/refresh-pen-pwa.ps1</code> \
                (or <code>scripts/refresh-pen-pwa.sh</code>) and rebuild.</p>\
                </body>";
    let _ = fs::write(bundle_dir.join("index.html"), stub);
}

fn env_or_panic(key: &str) -> String {
    match std::env::var(key) {
        Ok(v) => v,
        Err(_) => panic!("expected {key} to be set by cargo"),
    }
}
