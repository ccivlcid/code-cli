use code_cli_provider::api::openai::OpenAiProvider;
use code_cli_provider::{
    ApiMessage, CompletionRequest, ContentBlock, LlmProvider, ProviderRuntime, Role, StopReason,
    StreamEvent, ToolDefinition,
};
use futures::StreamExt;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

#[derive(Debug)]
struct CapturedRequest {
    start_line: String,
    body: serde_json::Value,
}

#[tokio::test]
async fn custom_openai_compatible_provider_smoke_streams_tools_usage_and_tool_results() {
    let (base_url, mut requests, server) =
        start_fake_openai_server(vec![tool_call_sse_response(), final_text_sse_response()]).await;
    let provider = OpenAiProvider::new(String::new())
        .with_base_url(base_url)
        .with_label("custom".to_string());

    assert_eq!(provider.capabilities().runtime, ProviderRuntime::CustomApi);

    let tool_events =
        collect_events(provider.stream_completion(tool_request()).await.unwrap()).await;
    let first_request = requests.recv().await.expect("first request captured");
    assert_chat_completion_request_path(&first_request);
    assert_first_request_shape(&first_request.body);
    assert_tool_call_stream(&tool_events);

    let final_events = collect_events(
        provider
            .stream_completion(tool_result_request())
            .await
            .unwrap(),
    )
    .await;
    let second_request = requests.recv().await.expect("second request captured");
    assert_chat_completion_request_path(&second_request);
    assert_tool_result_request_shape(&second_request.body);
    assert_final_text_stream(&final_events);

    server.await.expect("fake server task should finish");
}

async fn start_fake_openai_server(
    responses: Vec<String>,
) -> (
    String,
    mpsc::Receiver<CapturedRequest>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fake OpenAI-compatible server");
    let addr = listener.local_addr().expect("fake server local addr");
    let (tx, rx) = mpsc::channel(responses.len());
    let handle = tokio::spawn(async move {
        serve_fake_openai(listener, responses, tx)
            .await
            .expect("fake server should serve all responses");
    });
    (format!("http://{addr}"), rx, handle)
}

async fn serve_fake_openai(
    listener: TcpListener,
    responses: Vec<String>,
    tx: mpsc::Sender<CapturedRequest>,
) -> std::io::Result<()> {
    for response in responses {
        let (mut socket, _) = listener.accept().await?;
        let request = read_http_request(&mut socket).await?;
        let _ = tx.send(request).await;
        write_sse_response(&mut socket, &response).await?;
    }
    Ok(())
}

async fn read_http_request(socket: &mut TcpStream) -> std::io::Result<CapturedRequest> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0_u8; 1024];
    loop {
        let read = socket.read(&mut tmp).await?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..read]);
        if request_is_complete(&buf) {
            break;
        }
    }

    let header_end = find_header_end(&buf)
        .ok_or_else(|| std::io::Error::other("request headers were incomplete"))?;
    let headers = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let content_len = content_length(&headers)?;
    let body_start = header_end + 4;
    let body_end = body_start + content_len;
    let body = serde_json::from_slice(&buf[body_start..body_end])
        .map_err(|err| std::io::Error::other(err.to_string()))?;
    let start_line = headers.lines().next().unwrap_or_default().to_string();

    Ok(CapturedRequest { start_line, body })
}

fn request_is_complete(buf: &[u8]) -> bool {
    let Some(header_end) = find_header_end(buf) else {
        return false;
    };
    let headers = String::from_utf8_lossy(&buf[..header_end]);
    let Ok(content_len) = content_length(&headers) else {
        return false;
    };
    buf.len() >= header_end + 4 + content_len
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn content_length(headers: &str) -> std::io::Result<usize> {
    headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .ok_or_else(|| std::io::Error::other("missing content-length header"))
}

async fn write_sse_response(socket: &mut TcpStream, body: &str) -> std::io::Result<()> {
    socket
        .write_all(
            b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-cache\r\nconnection: close\r\n\r\n",
        )
        .await?;
    for block in body.split_inclusive("\n\n") {
        socket.write_all(block.as_bytes()).await?;
        socket.flush().await?;
    }
    socket.shutdown().await
}

async fn collect_events(mut stream: code_cli_provider::StreamResult) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    while let Some(event) = stream.next().await {
        events.push(event.expect("provider stream event should parse"));
    }
    events
}

fn tool_request() -> CompletionRequest {
    CompletionRequest {
        model: "fake-tool-model".to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "Read Cargo.toml".to_string(),
            }],
        }],
        system_prompt: "You are a coding agent.".to_string(),
        tools: vec![read_tool_definition()],
        max_tokens: 128,
        temperature: Some(0.0),
        permission_mode: "default".to_string(),
        cwd: None,
    }
}

fn tool_result_request() -> CompletionRequest {
    CompletionRequest {
        model: "fake-tool-model".to_string(),
        messages: vec![
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Read Cargo.toml".to_string(),
                }],
            },
            ApiMessage {
                role: Role::Assistant,
                content: vec![ContentBlock::ToolUse {
                    id: "call_read".to_string(),
                    name: "Read".to_string(),
                    input: json!({ "path": "Cargo.toml" }),
                }],
            },
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::ToolResult {
                    tool_use_id: "call_read".to_string(),
                    content: "[package]\nname = \"code-cli\"".to_string(),
                    is_error: false,
                }],
            },
        ],
        system_prompt: "You are a coding agent.".to_string(),
        tools: vec![read_tool_definition()],
        max_tokens: 128,
        temperature: Some(0.0),
        permission_mode: "default".to_string(),
        cwd: None,
    }
}

fn read_tool_definition() -> ToolDefinition {
    ToolDefinition {
        name: "Read".to_string(),
        description: "Read a file".to_string(),
        input_schema: json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        }),
    }
}

fn assert_chat_completion_request_path(request: &CapturedRequest) {
    assert!(
        request.start_line.starts_with("POST /v1/chat/completions "),
        "unexpected request line: {}",
        request.start_line
    );
}

fn assert_first_request_shape(body: &serde_json::Value) {
    assert_eq!(body["model"], "fake-tool-model");
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(body["tools"][0]["type"], "function");
    assert_eq!(body["tools"][0]["function"]["name"], "Read");
}

fn assert_tool_result_request_shape(body: &serde_json::Value) {
    let messages = body["messages"].as_array().expect("messages array");
    assert!(messages.iter().any(|message| {
        message["role"] == "assistant"
            && message["tool_calls"][0]["id"] == "call_read"
            && message["tool_calls"][0]["function"]["name"] == "Read"
    }));
    assert!(messages.iter().any(|message| {
        message["role"] == "tool"
            && message["tool_call_id"] == "call_read"
            && message["content"]
                .as_str()
                .is_some_and(|text| text.contains("code-cli"))
    }));
}

fn assert_tool_call_stream(events: &[StreamEvent]) {
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::ToolUseStart { id, name } if id == "call_read" && name == "Read"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::ToolUseComplete { id, name, input }
            if id == "call_read" && name == "Read" && input["path"] == "Cargo.toml"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::Usage(usage) if usage.input_tokens == 11 && usage.output_tokens == 7
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::MessageStop { stop_reason } if *stop_reason == StopReason::ToolUse
    )));
}

fn assert_final_text_stream(events: &[StreamEvent]) {
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::TextDelta { text } if text == "done"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::Usage(usage) if usage.input_tokens == 13 && usage.output_tokens == 2
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        StreamEvent::MessageStop { stop_reason } if *stop_reason == StopReason::EndTurn
    )));
}

fn tool_call_sse_response() -> String {
    [
        r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_read","function":{"name":"Read","arguments":"{\"path\""}}]},"finish_reason":null}]}"#,
        r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":":\"Cargo.toml\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":11,"completion_tokens":7}}"#,
        "data: [DONE]",
    ]
    .join("\n\n")
        + "\n\n"
}

fn final_text_sse_response() -> String {
    [
        r#"data: {"choices":[{"delta":{"content":"done"},"finish_reason":null}],"usage":{"prompt_tokens":13,"completion_tokens":2}}"#,
        r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
        "data: [DONE]",
    ]
    .join("\n\n")
        + "\n\n"
}
