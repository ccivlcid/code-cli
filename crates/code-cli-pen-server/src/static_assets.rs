//! Static-asset routes that serve the embedded pen-pwa PWA bundle.
//!
//! The bundle is materialised by `build.rs`, which mirrors
//! `<repo>/npm/pen-pwa/dist/` into `$OUT_DIR/pwa-bundle/` and writes a
//! sibling `<name>.br` for compressible assets. `rust-embed` then bakes the
//! bundle into the binary — every response is a zero-copy `Bytes::from`
//! over a `&'static [u8]`.
//!
//! ## Encoding negotiation
//! When the client's `Accept-Encoding` includes `br` and a `<name>.br`
//! variant was produced at build time, we serve that variant with
//! `Content-Encoding: br` and `Vary: Accept-Encoding`. Otherwise the raw
//! bytes are returned verbatim.
//!
//! ## Cache-Control
//! - `index.html`, `sw.js`, `manifest.webmanifest` → `no-cache` so the PWA
//!   can ship a new shell + service worker without users having to clear
//!   storage. This is the single most common PWA-update footgun.
//! - `/assets/*` (Vite's content-hashed bucket) →
//!   `public, max-age=31536000, immutable` — bytes never change for a given
//!   URL, so the browser can keep them forever.
//! - Everything else → `public, max-age=3600` as a safe middle ground.
//!
//! ## SPA fallback
//! Unknown paths return `index.html` (with `no-cache`) so the client-side
//! Vue router can take over without us hard-coding every route.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::extract::Path as AxumPath;
use axum::extract::Request;
use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

use crate::state::SharedState;
use crate::ws;

/// Tauri's bundled `@tauri-apps/api` and Vue both end up calling
/// `WebSocketUpgrade::from_request_parts`'s precondition (`Connection:
/// upgrade`, `Upgrade: websocket`); checking the upgrade header is enough
/// to disambiguate from a static-asset GET.
fn wants_ws_upgrade(headers: &HeaderMap) -> bool {
    headers
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

#[derive(Embed)]
#[folder = "$OUT_DIR/pwa-bundle/"]
struct PwaAssets;

const INDEX_HTML: &str = "index.html";
const ENC_BROTLI: &str = "br";

/// `GET /` — serves the PWA shell, or upgrades to a WebSocket when the
/// request carries the `Upgrade: websocket` header.
///
/// The vendored pen-pwa opens its WebSocket against `ws://host:port/`
/// (no path), inheriting the upstream pen-pwa editor-server
/// shape. The Rust port routes WS at `/ws`, so without this dual-purpose
/// handler the PWA's connection lands on the static asset response and
/// fails the upgrade with `Unexpected response code: 200`. `/ws`
/// remains as a stable URL for in-process tests and external clients.
///
/// Axum 0.8's `WebSocketUpgrade` does not implement
/// `OptionalFromRequestParts`, so we accept the full `Request` and pull
/// the upgrade extractor out manually only when the headers say so.
pub(crate) async fn serve_root(
    State(state): State<Arc<SharedState>>,
    request: Request,
) -> Response {
    let (mut parts, _body) = request.into_parts();
    if wants_ws_upgrade(&parts.headers) {
        return upgrade_root(&mut parts, state).await;
    }
    serve_named(INDEX_HTML, &parts.headers)
}

async fn upgrade_root(parts: &mut Parts, state: Arc<SharedState>) -> Response {
    match WebSocketUpgrade::from_request_parts(parts, &state).await {
        Ok(ws) => ws
            .on_upgrade(move |socket| ws::handle_socket(socket, state))
            .into_response(),
        Err(rejection) => rejection.into_response(),
    }
}

/// `GET /{*path}` — serves any embedded asset, falling back to
/// `index.html` so the SPA router can handle unknown routes.
pub(crate) async fn serve_path_handler(
    AxumPath(path): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let trimmed = path.trim_start_matches('/');
    if PwaAssets::get(trimmed).is_some() {
        serve_named(trimmed, &headers)
    } else {
        // SPA fallback — no-cache so route rewrites land immediately.
        serve_named(INDEX_HTML, &headers)
    }
}

fn serve_named(name: &str, headers: &HeaderMap) -> Response {
    let want_brotli = accepts_brotli(headers);
    if want_brotli && let Some(br) = PwaAssets::get(&format!("{name}.br")) {
        return build_response(name, br.data.into_owned(), Some(ENC_BROTLI));
    }
    match PwaAssets::get(name) {
        Some(file) => build_response(name, file.data.into_owned(), None),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn build_response(name: &str, body: Vec<u8>, encoding: Option<&str>) -> Response {
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime.as_ref())
        .header(header::CACHE_CONTROL, cache_control_for(name))
        .header(header::CONTENT_LENGTH, body.len());
    if let Some(enc) = encoding {
        builder = builder
            .header(header::CONTENT_ENCODING, enc)
            .header(header::VARY, "Accept-Encoding");
    }
    builder
        .body(Body::from(body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn cache_control_for(name: &str) -> &'static str {
    if matches!(name, INDEX_HTML | "sw.js" | "manifest.webmanifest") {
        return "no-cache";
    }
    if name.starts_with("assets/") {
        return "public, max-age=31536000, immutable";
    }
    "public, max-age=3600"
}

fn accepts_brotli(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(',')
                .map(|t| t.trim().split(';').next().unwrap_or("").trim())
                .any(|t| t.eq_ignore_ascii_case(ENC_BROTLI))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn header_map(accept_encoding: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_str(accept_encoding).unwrap(),
        );
        h
    }

    #[test]
    fn cache_control_uses_no_cache_for_pwa_shell_files() {
        assert_eq!(cache_control_for("index.html"), "no-cache");
        assert_eq!(cache_control_for("sw.js"), "no-cache");
        assert_eq!(cache_control_for("manifest.webmanifest"), "no-cache");
    }

    #[test]
    fn cache_control_marks_hashed_assets_as_immutable() {
        assert_eq!(
            cache_control_for("assets/index-Bx9k1Q.js"),
            "public, max-age=31536000, immutable"
        );
    }

    #[test]
    fn cache_control_default_one_hour() {
        assert_eq!(cache_control_for("favicon.ico"), "public, max-age=3600");
    }

    #[test]
    fn accepts_brotli_recognises_simple_advertisement() {
        assert!(accepts_brotli(&header_map("br")));
        assert!(accepts_brotli(&header_map("gzip, br, deflate")));
        assert!(accepts_brotli(&header_map("BR")));
    }

    #[test]
    fn accepts_brotli_handles_quality_values() {
        assert!(accepts_brotli(&header_map("br;q=0.9, gzip")));
    }

    #[test]
    fn accepts_brotli_returns_false_when_absent() {
        assert!(!accepts_brotli(&header_map("gzip, deflate")));
        assert!(!accepts_brotli(&HeaderMap::new()));
    }
}
