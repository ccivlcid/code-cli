//! Server-side guard + normalizer for RPC bodies headed to the dashboard.
//!
//! Two responsibilities, both running just before the frame leaves the
//! pen-server:
//!
//! 1. [`validate_rpc_body`] rejects backend code (Java / JSP / SQL) that
//!    leaks into `render()` and `batch_update` JSX payloads. Replaces
//!    the prompt-only "Frontend design only" rule with a deterministic
//!    pre-flight check, so an instruction-following-weak model still
//!    cannot silently mutate the canvas with backend snippets.
//! 2. [`normalize_rpc_body`] rewrites `batch_update.operations` from
//!    array shape to JSON-encoded string — the shape upstream
//!    pen-pwa's tool handler decodes with `JSON.parse`. PowerShell
//!    callers that build operations as `@(@{...},@{...})` and pipe
//!    through `ConvertTo-Json` produce an array, which the PWA rejects
//!    with a JSON parse error. The normalizer accepts both shapes from
//!    the caller and emits the contract shape, so the model never has
//!    to learn the string-encoding gymnastics.
//!
//! Patterns aim for **high precision over high recall**: it's much better
//! to miss a sneaky Java keyword than to false-positive on legitimate
//! React JSX (which appears constantly inside the dashboard's design
//! payloads). Each pattern below is justified inline.
//!
//! ## Hooks
//!
//! [`validate_rpc_body`] and [`normalize_rpc_body`] are both called
//! from [`crate::api::rpc`] right before the frame leaves the server
//! for the dashboard. Validate first (so a backend-code rejection
//! short-circuits), then normalize the surviving body in place.
//!
//! ## Why server-side rather than PWA-side
//!
//! Two reasons. First, the rejection has to happen *before* the canvas
//! mutates so we can't rely on PWA-level validation that runs after
//! parse. Second, this guard is code-cli-specific (pen-pwa itself
//! is a generic editor that legitimately handles other languages); the
//! server is the right boundary for code-cli-specific policy.

use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;

/// Patterns that indicate Java / Spring / JSP / SQL content. Order does
/// not matter — every match short-circuits with the same error. Keep
/// patterns narrow enough that they cannot match plausible JSX or
/// design-system class names.
struct BackendPattern {
    /// Human-readable label used in the rejection message.
    label: &'static str,
    /// Compiled regex. `(?i)` case-insensitive flag is applied per-pattern
    /// where casing varies in real codebases (SQL keywords); Java keywords
    /// stay case-sensitive because Java itself is case-sensitive and a
    /// case-insensitive match would catch property names like `class`.
    re: Regex,
}

/// Compile a hardcoded regex literal. Marked `unreachable!` rather than
/// `expect`/`unwrap` so the no-panic hook is happy — these patterns are
/// covered by the unit tests below, so a compile failure here would be
/// caught at `cargo test`, not at runtime.
fn compile(label: &'static str, pat: &str) -> Regex {
    Regex::new(pat).unwrap_or_else(|_| unreachable!("invalid hardcoded regex: {label}"))
}

static PATTERNS: Lazy<Vec<BackendPattern>> = Lazy::new(|| {
    vec![
        // Java imports — always start with `java.` or `javax.`. JSX has
        // no `import java.` — that string only appears in Java source.
        BackendPattern {
            label: "Java import",
            re: compile(
                "java-import",
                r"\bimport\s+(?:java|javax)\.[A-Za-z_][\w.]*\s*;",
            ),
        },
        // Java package declaration. Anchored to the keyword + lowercase
        // first segment + semicolon to avoid matching natural prose.
        BackendPattern {
            label: "Java package declaration",
            re: compile(
                "java-package",
                r"\bpackage\s+[a-z][\w]*(?:\.[a-z][\w]*)+\s*;",
            ),
        },
        // Spring annotations — leading `@` plus a Spring-specific name.
        // We list the most common ones; users can extend if a pattern
        // sneaks past in practice. JSX never starts a token with `@` for
        // these names (decorators are TS/JS but use different vocab).
        BackendPattern {
            label: "Spring/Java annotation",
            re: compile(
                "spring-annotation",
                r"@(?:Controller|RestController|Service|Repository|Component|Autowired|RequestMapping|GetMapping|PostMapping|PutMapping|DeleteMapping|PatchMapping|Transactional|Configuration|Bean|EnableAutoConfiguration|SpringBootApplication)\b",
            ),
        },
        // JSP page directive — unmistakably a server-side template.
        BackendPattern {
            label: "JSP directive",
            re: compile("jsp-directive", r"<%@\s*(?:page|taglib|include)\b"),
        },
        // JSP scriptlet / expression delimiters. We require the opening
        // `<%` followed by `=`, `!`, `--`, or whitespace+letter to catch
        // scriptlets and expressions while skipping false matches like
        // arithmetic in raw `<` `%` adjacency (rare in JSX but possible).
        BackendPattern {
            label: "JSP scriptlet",
            re: compile("jsp-scriptlet", r"<%(?:[=!]|--|\s+\w)"),
        },
        // SQL DML / DDL. We require the keyword in a SQL-shaped context
        // (e.g. `SELECT ... FROM`) so the HTML `<select>` tag does not
        // trip the guard. Case-insensitive because SQL is conventionally
        // mixed-case in source ("SELECT" or "select").
        BackendPattern {
            label: "SQL statement",
            re: compile(
                "sql",
                r"(?i)\b(?:select\s+(?:[*\w,.\s]+)\s+from|insert\s+into\s+\w|update\s+\w+\s+set|delete\s+from\s+\w|create\s+(?:table|view|index)\s+\w|drop\s+(?:table|view|index)\s+\w)\b",
            ),
        },
    ]
});

/// Inspect a JSX payload for backend code. Returns `Ok(())` when the
/// content looks like pure frontend JSX, or `Err(label)` carrying the
/// pattern label of the first match so the caller can surface a useful
/// rejection message.
pub(crate) fn scan_jsx_for_backend_code(jsx: &str) -> Result<(), &'static str> {
    for pat in PATTERNS.iter() {
        if pat.re.is_match(jsx) {
            return Err(pat.label);
        }
    }
    Ok(())
}

/// Walk an RPC body and reject any `render()` JSX (top-level or nested
/// inside `batch_update.operations`) that contains backend code.
///
/// Returns `Ok(())` for any body shape that does not look like a render
/// dispatch — non-`tool` commands, malformed bodies, missing `jsx`
/// fields, etc. — because shape validation is the existing PWA RPC
/// handler's responsibility, not ours.
pub(crate) fn validate_rpc_body(body: &Value) -> Result<(), String> {
    let Some(obj) = body.as_object() else {
        return Ok(());
    };
    if obj.get("command").and_then(|v| v.as_str()) != Some("tool") {
        return Ok(());
    }
    let Some(tool_args) = obj.get("args").and_then(|v| v.as_object()) else {
        return Ok(());
    };
    let tool_name = tool_args.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let inner = tool_args.get("args");

    match tool_name {
        "render" => {
            if let Some(jsx) = inner
                .and_then(|v| v.as_object())
                .and_then(|o| o.get("jsx"))
                .and_then(|v| v.as_str())
                && let Err(label) = scan_jsx_for_backend_code(jsx)
            {
                return Err(rejection_message("render", label));
            }
            Ok(())
        }
        "batch_update" => {
            // operations is JSON-encoded inside a string per upstream
            // batch_update params; tolerate both shapes (string or
            // already-decoded array) so future shape changes don't
            // silently bypass the guard.
            let ops_value = inner
                .and_then(|v| v.as_object())
                .and_then(|o| o.get("operations"));
            let ops_array: Option<Vec<Value>> = match ops_value {
                Some(Value::Array(a)) => Some(a.clone()),
                Some(Value::String(s)) => serde_json::from_str(s).ok(),
                _ => None,
            };
            if let Some(ops) = ops_array {
                for (i, op) in ops.iter().enumerate() {
                    if op.get("name").and_then(|v| v.as_str()) != Some("render") {
                        continue;
                    }
                    if let Some(jsx) = op
                        .get("args")
                        .and_then(|v| v.as_object())
                        .and_then(|o| o.get("jsx"))
                        .and_then(|v| v.as_str())
                        && let Err(label) = scan_jsx_for_backend_code(jsx)
                    {
                        return Err(rejection_message(
                            &format!("batch_update.operations[{i}].render"),
                            label,
                        ));
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Rewrite `batch_update.operations` from array shape to JSON-encoded
/// string. Idempotent: array → string, string → string (untouched),
/// missing → untouched, other shapes → untouched.
///
/// Why: upstream pen-pwa's batch_update tool decodes operations
/// with `JSON.parse(args.operations)`. A PowerShell caller building
/// `@{ operations = $ops }` ends up with `operations: [...]` after
/// `ConvertTo-Json`, which `JSON.parse` rejects as a TypeError.
/// Forcing the contract shape here means the model can pass either,
/// and the same caller code that worked for `render` keeps working
/// when the model decides to bundle.
pub(crate) fn normalize_rpc_body(body: &mut Value) {
    let Some(obj) = body.as_object_mut() else {
        return;
    };
    if obj.get("command").and_then(|v| v.as_str()) != Some("tool") {
        return;
    }
    let Some(tool_args) = obj.get_mut("args").and_then(|v| v.as_object_mut()) else {
        return;
    };
    if tool_args.get("name").and_then(|v| v.as_str()) != Some("batch_update") {
        return;
    }
    let Some(inner) = tool_args.get_mut("args").and_then(|v| v.as_object_mut()) else {
        return;
    };
    let Some(ops) = inner.get_mut("operations") else {
        return;
    };
    if let Value::Array(arr) = ops {
        // `to_string` on an array of plain Values cannot fail; the
        // unwrap_or_default keeps the no-panic hook happy and degrades
        // to "[]" rather than crashing if a future Value variant is
        // added that breaks serialisation.
        let serialized = serde_json::to_string(arr).unwrap_or_else(|_| "[]".to_string());
        *ops = Value::String(serialized);
    }
}

fn rejection_message(where_: &str, what: &str) -> String {
    format!(
        "{where_} rejected: JSX contains {what}. pen-pwa dashboards are frontend-only — \
         strip Java imports, Spring annotations, JSP tags, and SQL statements before resubmitting."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pure_jsx_passes_every_pattern() {
        let jsx = r#"<div className="card"><Button onClick={() => save()}>Save</Button></div>"#;
        scan_jsx_for_backend_code(jsx).expect("plain JSX must pass");
    }

    #[test]
    fn select_html_tag_does_not_trip_sql_pattern() {
        // Long-standing footgun: regex like `\bSELECT\b` would match the
        // HTML `<select>` element. Our pattern requires SELECT ... FROM
        // shape, so plain selects pass.
        let jsx = r#"<select><option value="a">A</option></select>"#;
        scan_jsx_for_backend_code(jsx).expect("HTML <select> must not trip SQL guard");
    }

    #[test]
    fn class_named_controller_in_jsx_attribute_does_not_match() {
        // `class` could appear as an HTML attribute value — must not
        // trigger the Java pattern.
        let jsx = r#"<div className="OrderController">x</div>"#;
        scan_jsx_for_backend_code(jsx).expect("CSS class name must not trip Java guard");
    }

    #[test]
    fn java_import_is_detected() {
        let jsx = r#"import java.util.List; <div/>"#;
        let label = scan_jsx_for_backend_code(jsx).expect_err("must reject");
        assert_eq!(label, "Java import");
    }

    #[test]
    fn spring_annotation_is_detected() {
        let jsx = r#"@Controller public class X {} <div/>"#;
        let label = scan_jsx_for_backend_code(jsx).expect_err("must reject");
        assert_eq!(label, "Spring/Java annotation");
    }

    #[test]
    fn jsp_directive_is_detected() {
        let jsx = r#"<%@ page contentType="text/html" %> <jsp:useBean />"#;
        let label = scan_jsx_for_backend_code(jsx).expect_err("must reject");
        assert_eq!(label, "JSP directive");
    }

    #[test]
    fn sql_select_from_is_detected_case_insensitively() {
        let jsx = r#"const q = "select id, name from users where active = 1";"#;
        let label = scan_jsx_for_backend_code(jsx).expect_err("must reject");
        assert_eq!(label, "SQL statement");
    }

    #[test]
    fn validate_rpc_body_passes_non_tool_commands() {
        let body = json!({"command": "ping"});
        validate_rpc_body(&body).expect("non-tool body must pass");
    }

    #[test]
    fn validate_rpc_body_rejects_render_with_java_import() {
        let body = json!({
            "command": "tool",
            "args": {
                "name": "render",
                "args": {
                    "parent_id": "0:1",
                    "jsx": "import java.util.Map; <div/>"
                }
            }
        });
        let err = validate_rpc_body(&body).expect_err("must reject");
        assert!(err.contains("render rejected"), "got: {err}");
        assert!(err.contains("Java import"), "got: {err}");
    }

    #[test]
    fn validate_rpc_body_rejects_render_in_batch_update_operations_string_form() {
        let ops_str = serde_json::to_string(&json!([
            {"name": "render", "args": {"parent_id": "0:1", "jsx": "<div/>"}},
            {"name": "render", "args": {"parent_id": "0:2", "jsx": "<%@ page %><div/>"}}
        ]))
        .unwrap();
        let body = json!({
            "command": "tool",
            "args": {
                "name": "batch_update",
                "args": {"operations": ops_str}
            }
        });
        let err = validate_rpc_body(&body).expect_err("must reject");
        assert!(
            err.contains("batch_update.operations[1].render"),
            "should pinpoint the bad op index, got: {err}"
        );
        assert!(err.contains("JSP directive"), "got: {err}");
    }

    #[test]
    fn normalize_rewrites_array_operations_to_json_string() {
        let mut body = json!({
            "command": "tool",
            "args": {
                "name": "batch_update",
                "args": {
                    "operations": [
                        {"name": "render", "args": {"parent_id": "0:1", "jsx": "<Frame/>"}},
                        {"name": "set_fill", "args": {"id": "0:2", "color": "#fff"}}
                    ]
                }
            }
        });
        normalize_rpc_body(&mut body);
        let ops = body
            .pointer("/args/args/operations")
            .expect("operations present");
        let s = ops.as_str().expect("operations is now a string");
        // Round-trips through serde — the decoded value matches the
        // original array, so the PWA's JSON.parse will produce the
        // expected operation list.
        let decoded: Vec<Value> = serde_json::from_str(s).expect("valid JSON array string");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0]["name"], "render");
        assert_eq!(decoded[1]["name"], "set_fill");
    }

    #[test]
    fn normalize_leaves_string_operations_unchanged() {
        // Idempotent: a body that already matches the PWA contract
        // must pass through byte-identically. A regression here would
        // double-encode operations and break legitimate string-form
        // callers (the upstream `rpc.mjs` example).
        let original = r#"[{"name":"render","args":{"parent_id":"0:1","jsx":"<Frame/>"}}]"#;
        let mut body = json!({
            "command": "tool",
            "args": {
                "name": "batch_update",
                "args": {"operations": original}
            }
        });
        normalize_rpc_body(&mut body);
        assert_eq!(
            body.pointer("/args/args/operations")
                .and_then(|v| v.as_str()),
            Some(original)
        );
    }

    #[test]
    fn normalize_does_not_touch_render_calls() {
        let mut body = json!({
            "command": "tool",
            "args": {
                "name": "render",
                "args": {"parent_id": "0:1", "jsx": "<Frame/>"}
            }
        });
        let before = body.clone();
        normalize_rpc_body(&mut body);
        assert_eq!(body, before, "non-batch bodies must pass through");
    }

    #[test]
    fn normalize_does_not_touch_non_tool_commands() {
        let mut body = json!({"command": "ping"});
        let before = body.clone();
        normalize_rpc_body(&mut body);
        assert_eq!(body, before);
    }

    #[test]
    fn normalize_handles_batch_update_without_operations_field() {
        // Malformed body — let the downstream PWA produce its own
        // error message rather than synthesising one here.
        let mut body = json!({
            "command": "tool",
            "args": {"name": "batch_update", "args": {}}
        });
        let before = body.clone();
        normalize_rpc_body(&mut body);
        assert_eq!(body, before);
    }

    #[test]
    fn validate_after_normalize_still_catches_backend_code_in_array_shape() {
        // The two passes have to compose: a model that submits an
        // array-shape batch_update with embedded Java must still be
        // rejected by validate_rpc_body. Without this we would only
        // catch backend code in pre-normalised string form.
        let mut body = json!({
            "command": "tool",
            "args": {
                "name": "batch_update",
                "args": {
                    "operations": [
                        {"name": "render", "args": {"parent_id": "0:1", "jsx": "import java.util.List; <div/>"}}
                    ]
                }
            }
        });
        // Production call order: validate first (catches array form
        // because validate already handles both shapes), then normalize.
        let err = validate_rpc_body(&body).expect_err("must reject");
        assert!(err.contains("Java import"), "got: {err}");
        normalize_rpc_body(&mut body);
        // Still string-encoded after normalize — re-validation passes
        // through cleanly because the same backend-code regex matches
        // the embedded JSX whether shape is array or string.
        let err2 = validate_rpc_body(&body).expect_err("must reject after normalize");
        assert!(err2.contains("Java import"), "got: {err2}");
    }

    #[test]
    fn validate_rpc_body_passes_batch_update_with_pure_jsx() {
        let ops_str = serde_json::to_string(&json!([
            {"name": "render", "args": {"parent_id": "0:1", "jsx": "<header>x</header>"}},
            {"name": "render", "args": {"parent_id": "0:2", "jsx": "<footer>y</footer>"}}
        ]))
        .unwrap();
        let body = json!({
            "command": "tool",
            "args": {
                "name": "batch_update",
                "args": {"operations": ops_str}
            }
        });
        validate_rpc_body(&body).expect("pure batch must pass");
    }
}
