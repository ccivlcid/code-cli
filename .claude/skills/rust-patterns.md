---
name: rust-patterns
description: Advanced Rust patterns for code-cli — ownership, lifetimes, performance, concurrency, error handling idioms. Auto-applied during code writing.
trigger: code-change
---

# Rust Advanced Patterns for code-cli

## Ownership & Borrowing

### Prefer borrowing over cloning
```rust
// BAD: unnecessary clone
fn process(data: String) { ... }
process(my_string.clone());

// GOOD: borrow when you don't need ownership
fn process(data: &str) { ... }
process(&my_string);
```

### Use `Cow<str>` when ownership is conditional
```rust
use std::borrow::Cow;

fn normalize(input: &str) -> Cow<str> {
    if input.contains('\t') {
        Cow::Owned(input.replace('\t', "    "))
    } else {
        Cow::Borrowed(input) // zero-cost if no modification needed
    }
}
```

### Clone budget
- `Arc::clone()` — always OK (cheap reference count increment)
- `String::clone()` — OK for small strings, avoid in hot loops
- `Vec<T>::clone()` — avoid. Pass `&[T]` or use iterators
- `.to_string()` on `&str` — OK at boundaries, avoid in inner loops

## Lifetimes

### Don't fight the borrow checker — redesign
```rust
// BAD: fighting lifetimes with self-referential struct
struct Bad<'a> {
    data: String,
    slice: &'a str, // can't reference data
}

// GOOD: use indices or separate ownership
struct Good {
    data: String,
    start: usize,
    end: usize,
}
```

### Lifetime elision rules
- Don't annotate lifetimes unless the compiler asks
- When needed, use descriptive names: `'input`, `'session` not `'a`, `'b`

## Concurrency Patterns

### Arc + Mutex vs Arc + RwLock
```rust
// Use Mutex when writes are frequent or critical sections are short
let state = Arc::new(Mutex::new(AppState::new()));

// Use RwLock when reads vastly outnumber writes
let config = Arc::new(RwLock::new(Config::load()?));
```

### Prefer tokio::sync over std::sync in async code
```rust
// BAD: std Mutex in async context (blocks the executor thread)
use std::sync::Mutex;

// GOOD: tokio Mutex (yields the task, not the thread)
use tokio::sync::Mutex;

// EXCEPTION: std Mutex is OK if the lock is held for very short,
// non-async operations (no .await while holding the lock)
```

### Channel selection
| Use case | Channel type |
|----------|-------------|
| Event stream (TUI events, SSE) | `mpsc::unbounded_channel` |
| Backpressure needed | `mpsc::channel(capacity)` |
| Single value (one-shot response) | `oneshot::channel` |
| Broadcast to multiple receivers | `broadcast::channel` |
| Watch a single value | `watch::channel` |

## Error Handling Idioms

### Layer errors properly
```rust
// Library crate: specific error types with thiserror
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("file not found: {path}")]
    FileNotFound { path: String },
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

// Application crate: anyhow for convenience
async fn handle_request() -> anyhow::Result<Response> {
    let result = tool.call(input).await
        .context("failed to execute tool")?;
    Ok(result)
}
```

### Error context — always add it at boundaries
```rust
// BAD: raw error propagation
let content = fs::read_to_string(path)?;

// GOOD: add context for debugging
let content = fs::read_to_string(path)
    .with_context(|| format!("failed to read file: {}", path))?;
```

## Performance Patterns

### String building
```rust
// BAD: repeated allocation
let mut s = String::new();
s = s + "hello" + " " + "world";

// GOOD: pre-allocate when size is known
let mut s = String::with_capacity(128);
write!(s, "hello {}", "world")?;

// GOOD: for joining
let parts: Vec<&str> = vec!["hello", "world"];
let result = parts.join(" ");
```

### Iterator chains over collect
```rust
// BAD: collect then iterate again
let filtered: Vec<_> = items.iter().filter(|x| x.active).collect();
for item in &filtered { ... }

// GOOD: lazy iterator chain
for item in items.iter().filter(|x| x.active) {
    ...
}
```

### Avoid allocation in hot paths
- Use `&str` instead of `String`
- Use `&[T]` instead of `Vec<T>`
- Use `SmallVec` for small, stack-allocated collections
- Use `format_args!()` instead of `format!()` when possible

## Type System Patterns

### Newtype for type safety
```rust
// BAD: both are just strings, easy to mix up
fn connect(host: &str, port: &str) { ... }

// GOOD: compiler catches mistakes
struct Host(String);
struct Port(u16);
fn connect(host: &Host, port: Port) { ... }
```

### Builder pattern for complex construction
```rust
pub struct ToolContextBuilder {
    cwd: Option<PathBuf>,
    timeout: Option<Duration>,
}

impl ToolContextBuilder {
    pub fn new() -> Self { Self { cwd: None, timeout: None } }
    pub fn cwd(mut self, cwd: PathBuf) -> Self { self.cwd = Some(cwd); self }
    pub fn timeout(mut self, t: Duration) -> Self { self.timeout = Some(t); self }
    pub fn build(self) -> Result<ToolContext> { ... }
}
```

### Enum state machines
```rust
// Make illegal states unrepresentable
enum SessionState {
    Idle,
    WaitingForInput,
    Processing { turn_id: u64, cancel: CancellationToken },
    Error { message: String, recoverable: bool },
}
// Can't be Processing without a cancel token. Compiler enforces it.
```

## Testing Patterns

### Test module structure
```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Happy path first
    #[test]
    fn parses_valid_input() { ... }

    // Then edge cases
    #[test]
    fn handles_empty_input() { ... }

    // Then error cases
    #[test]
    fn rejects_invalid_input() { ... }
}

// Async test
#[tokio::test]
async fn streams_sse_events() { ... }
```

### Test helpers — keep them local
```rust
#[cfg(test)]
mod tests {
    fn make_test_context() -> ToolContext {
        // Helper stays in test module, not a separate file
        ToolContext { cwd: PathBuf::from("/tmp"), ..Default::default() }
    }
}
```
