//! Direct HTTP API providers (no managed CLI).
//!
//! - [`anthropic`]: Anthropic Claude API native SSE.
//! - [`openai`]: OpenAI Chat Completions and any OpenAI-compatible endpoint
//!   (Ollama, vLLM, Azure, generativelanguage.googleapis.com/openai, etc.).

pub mod anthropic;
pub mod openai;
