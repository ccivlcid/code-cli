//! MCP / JSON-RPC 2.0 wire types for the stdio transport.
//!
//! Spec references:
//! - JSON-RPC 2.0: <https://www.jsonrpc.org/specification>
//! - MCP 2024-11-05: <https://modelcontextprotocol.io/specification/>
//!
//! The deserialization shapes here intentionally accept extra/unknown fields
//! to stay compatible with future MCP revisions; only fields the runtime
//! actually consumes are decoded strictly.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// ── JSON-RPC framing ────────────────────────────────────────

/// JSON-RPC 2.0 protocol version literal. Always `"2.0"` on the wire.
pub const JSONRPC_VERSION: &str = "2.0";

/// Outgoing client→server request. `id` is required so the response can be
/// correlated.
#[derive(Debug, Serialize)]
pub struct JsonRpcRequest<'a> {
    pub jsonrpc: &'static str,
    pub id: u64,
    pub method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// Outgoing client→server notification. No `id`, no response is expected.
#[derive(Debug, Serialize)]
pub struct JsonRpcNotification<'a> {
    pub jsonrpc: &'static str,
    pub method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// Unified incoming server→client message. Discriminate by inspecting
/// `id`/`method`:
/// - `id.is_some()` → response to a prior request
/// - `method.is_some() && id.is_none()` → server-initiated notification
#[derive(Debug, Deserialize)]
pub struct JsonRpcMessage {
    #[serde(default)]
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub params: Option<Value>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcMessage {
    /// Whether this message correlates to a previous request.
    pub fn is_response(&self) -> bool {
        self.id.is_some()
    }

    /// Whether this message is a server-initiated notification.
    pub fn is_notification(&self) -> bool {
        self.id.is_none() && self.method.is_some()
    }
}

/// JSON-RPC error object. `code` follows the standard ranges below.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcError {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
    /// Reserved for implementation-defined server errors. Range: -32000…-32099.
    pub const SERVER_ERROR_RANGE: std::ops::RangeInclusive<i64> = -32099..=-32000;

    pub fn is_method_not_found(&self) -> bool {
        self.code == Self::METHOD_NOT_FOUND
    }

    pub fn is_invalid_params(&self) -> bool {
        self.code == Self::INVALID_PARAMS
    }

    pub fn is_server_error(&self) -> bool {
        Self::SERVER_ERROR_RANGE.contains(&self.code)
    }
}

// ── MCP capabilities ────────────────────────────────────────

/// Top-level capabilities object the server reports during `initialize`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct ServerCapabilities {
    #[serde(default)]
    pub tools: Option<ToolsCapability>,
    #[serde(default)]
    pub resources: Option<Value>,
    #[serde(default)]
    pub prompts: Option<Value>,
    #[serde(default)]
    pub logging: Option<Value>,
    #[serde(default)]
    pub experimental: Option<Value>,
}

/// Sub-capability for the tools surface. `list_changed = true` means the
/// server will send `notifications/tools/list_changed` when its tool list
/// changes; we use that to refresh our cached tool list automatically.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsCapability {
    #[serde(default)]
    pub list_changed: bool,
}

// ── Tool definitions ────────────────────────────────────────

/// One tool advertised by the MCP server. The `input_schema` is a JSON Schema
/// object that the LLM-side caller is expected to honor.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDefinition {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub input_schema: Value,
    /// MCP 2024-11-05 tool annotations. Hints about safety/idempotency that
    /// the runtime can use to relax permission prompts and concurrency.
    #[serde(default)]
    pub annotations: Option<ToolAnnotations>,
}

/// Tool behavior hints (all optional). The runtime treats `None` as "unknown,
/// assume unsafe" — only an explicit `Some(true)` for read-only/idempotent
/// triggers any relaxation.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolAnnotations {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub read_only_hint: Option<bool>,
    #[serde(default)]
    pub destructive_hint: Option<bool>,
    #[serde(default)]
    pub idempotent_hint: Option<bool>,
    #[serde(default)]
    pub open_world_hint: Option<bool>,
}

impl ToolAnnotations {
    /// Conservative read-only check: only true if the server explicitly says so.
    pub fn is_read_only(&self) -> bool {
        self.read_only_hint == Some(true)
    }

    /// Concurrency-safe iff server marks it read-only OR (idempotent AND not
    /// known destructive). Errs on the side of caution.
    pub fn is_concurrency_safe(&self) -> bool {
        if self.read_only_hint == Some(true) {
            return true;
        }
        let idempotent = self.idempotent_hint == Some(true);
        let known_destructive = self.destructive_hint == Some(true);
        idempotent && !known_destructive
    }
}

// ── Tool call results ───────────────────────────────────────

/// Result of a `tools/call` request. The `is_error` field on the wire is the
/// camelCase `isError` per spec — the rename below was a long-standing bug
/// in the previous implementation.
#[derive(Debug, Clone, Deserialize)]
pub struct McpToolResult {
    #[serde(default)]
    pub content: Vec<McpContent>,
    #[serde(default, rename = "isError")]
    pub is_error: bool,
}

/// One content block returned by a tool call. Internally tagged on `type`.
/// Unknown content types fall through to `Unknown` so a single forward-compat
/// content block does not poison the whole response.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpContent {
    Text {
        text: String,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    Audio {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    Resource {
        resource: Value,
    },
    ResourceLink {
        uri: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default, rename = "mimeType")]
        mime_type: Option<String>,
    },
    /// Catch-all for content types the runtime does not know yet.
    #[serde(other)]
    Unknown,
}

impl McpContent {
    /// Best-effort flat-text rendering for chat-style consumers. Image/audio
    /// blocks become `[image: mime-type]` placeholders; resources become a
    /// human-readable URI line. `None` for the catch-all `Unknown`.
    pub fn as_display_text(&self) -> Option<String> {
        match self {
            McpContent::Text { text } => Some(text.clone()),
            McpContent::Image { mime_type, .. } => Some(format!("[image · {}]", mime_type)),
            McpContent::Audio { mime_type, .. } => Some(format!("[audio · {}]", mime_type)),
            McpContent::Resource { resource } => Some(format!("[resource · {}]", resource)),
            McpContent::ResourceLink {
                uri,
                name,
                mime_type,
                ..
            } => {
                let label = name.as_deref().unwrap_or(uri);
                let mime = mime_type
                    .as_deref()
                    .map(|m| format!(" · {}", m))
                    .unwrap_or_default();
                Some(format!("[link: {}{}]", label, mime))
            }
            McpContent::Unknown => None,
        }
    }
}

// ── Server info / handshake ─────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    pub capabilities: ServerCapabilities,
    pub server_info: ServerInfo,
    pub protocol_version: String,
}

// ── Tests ───────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn message_distinguishes_response_and_notification() {
        let response: JsonRpcMessage = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": 7,
            "result": { "ok": true }
        }))
        .unwrap();
        assert!(response.is_response());
        assert!(!response.is_notification());

        let notification: JsonRpcMessage = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "method": "notifications/tools/list_changed",
            "params": {}
        }))
        .unwrap();
        assert!(notification.is_notification());
        assert!(!notification.is_response());
    }

    #[test]
    fn message_with_error_is_still_a_response() {
        let raw: JsonRpcMessage = serde_json::from_value(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": { "code": -32601, "message": "Method not found" }
        }))
        .unwrap();
        assert!(raw.is_response());
        let err = raw.error.unwrap();
        assert!(err.is_method_not_found());
    }

    #[test]
    fn rpc_error_classifies_server_range() {
        let e = JsonRpcError {
            code: -32050,
            message: "boom".into(),
            data: None,
        };
        assert!(e.is_server_error());
        assert!(!e.is_method_not_found());
    }

    #[test]
    #[allow(non_snake_case)]
    fn tool_result_isError_is_camelcase_on_the_wire() {
        // 핵심 회귀 가드: 기존 코드는 snake_case `is_error`로 deserialize 시도해서
        // 실제 wire의 `isError` 값을 영영 못 받는 버그가 있었다.
        // (테스트 이름은 wire field와 동일하게 camelCase 유지 — 의도적.)
        let parsed: McpToolResult = serde_json::from_value(json!({
            "content": [{ "type": "text", "text": "boom" }],
            "isError": true
        }))
        .unwrap();
        assert!(parsed.is_error);
    }

    #[test]
    #[allow(non_snake_case)]
    fn tool_result_isError_defaults_to_false_when_omitted() {
        let parsed: McpToolResult = serde_json::from_value(json!({
            "content": [{ "type": "text", "text": "ok" }]
        }))
        .unwrap();
        assert!(!parsed.is_error);
    }

    #[test]
    fn content_parses_text_image_and_resource_link() {
        let parsed: Vec<McpContent> = serde_json::from_value(json!([
            { "type": "text", "text": "hello" },
            { "type": "image", "data": "base64", "mimeType": "image/png" },
            { "type": "resource_link", "uri": "file:///x", "name": "x", "mimeType": "text/plain" }
        ]))
        .unwrap();
        assert_eq!(parsed.len(), 3);
        assert!(matches!(parsed[0], McpContent::Text { .. }));
        assert!(matches!(parsed[1], McpContent::Image { .. }));
        assert!(matches!(parsed[2], McpContent::ResourceLink { .. }));
    }

    #[test]
    fn content_unknown_variant_is_forward_compatible() {
        let parsed: Vec<McpContent> = serde_json::from_value(json!([
            { "type": "future_thing", "blob": 42 }
        ]))
        .unwrap();
        assert!(matches!(parsed[0], McpContent::Unknown));
    }

    #[test]
    fn content_display_text_renders_each_variant() {
        assert_eq!(
            McpContent::Text {
                text: "hello".into()
            }
            .as_display_text(),
            Some("hello".into())
        );
        assert!(
            McpContent::Image {
                data: "x".into(),
                mime_type: "image/png".into(),
            }
            .as_display_text()
            .unwrap()
            .contains("image/png")
        );
        assert!(
            McpContent::ResourceLink {
                uri: "u".into(),
                name: Some("n".into()),
                description: None,
                mime_type: None,
            }
            .as_display_text()
            .unwrap()
            .contains("n")
        );
        assert!(McpContent::Unknown.as_display_text().is_none());
    }

    #[test]
    fn annotations_default_is_unsafe() {
        // None 힌트는 `unknown` → 무조건 unsafe 가정. 기본값 보호 가드.
        let a = ToolAnnotations::default();
        assert!(!a.is_read_only());
        assert!(!a.is_concurrency_safe());
    }

    #[test]
    fn annotations_idempotent_only_if_not_destructive() {
        let safe = ToolAnnotations {
            idempotent_hint: Some(true),
            ..Default::default()
        };
        assert!(safe.is_concurrency_safe());

        let destructive = ToolAnnotations {
            idempotent_hint: Some(true),
            destructive_hint: Some(true),
            ..Default::default()
        };
        assert!(!destructive.is_concurrency_safe());
    }

    #[test]
    fn annotations_read_only_implies_concurrency_safe() {
        let a = ToolAnnotations {
            read_only_hint: Some(true),
            ..Default::default()
        };
        assert!(a.is_read_only());
        assert!(a.is_concurrency_safe());
    }

    #[test]
    fn tool_definition_parses_annotations_and_schema() {
        let parsed: McpToolDefinition = serde_json::from_value(json!({
            "name": "echo",
            "description": "echo input",
            "inputSchema": { "type": "object" },
            "annotations": { "readOnlyHint": true }
        }))
        .unwrap();
        assert_eq!(parsed.name, "echo");
        assert!(parsed.annotations.unwrap().is_read_only());
    }

    #[test]
    fn server_capabilities_tolerates_extra_fields() {
        let parsed: ServerCapabilities = serde_json::from_value(json!({
            "tools": { "listChanged": true },
            "resources": {},
            "experimental": { "code-cli": "1.0" },
            "futureField": 12345
        }))
        .unwrap();
        assert!(parsed.tools.unwrap().list_changed);
    }
}
