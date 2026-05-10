//! OpenAI Chat Completions provider.
//!
//! Supports OpenAI API and any OpenAI-compatible endpoint (Ollama, vLLM,
//! Azure, generativelanguage.googleapis.com/openai, etc.) by overriding the
//! base URL and provider label. Per-concern logic lives in submodules:
//!
//! - [`endpoint`]: chat completions URL routing for varying API prefixes.
//! - [`limits`]: per-model context window / max output token tables.
//! - [`request`]: request body construction, including tool calls and images.
//! - [`streaming`]: SSE → StreamEvent translation with incremental tool-call
//!   assembly across delta chunks.

use crate::traits::{LlmProvider, StreamResult};
use crate::types::{
    CompletionRequest, ProviderCapabilities, ProviderError, is_prompt_too_long_error,
};
use async_trait::async_trait;

mod endpoint;
mod limits;
mod models;
mod request;
mod streaming;

/// Output-token field used by OpenAI-compatible chat-completions APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxTokensField {
    MaxCompletionTokens,
    MaxTokens,
}

impl MaxTokensField {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "max_completion_tokens" => Some(Self::MaxCompletionTokens),
            "max_tokens" => Some(Self::MaxTokens),
            _ => None,
        }
    }

    fn wire_name(self) -> &'static str {
        match self {
            Self::MaxCompletionTokens => "max_completion_tokens",
            Self::MaxTokens => "max_tokens",
        }
    }
}

pub struct OpenAiProvider {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
    provider_label: String,
    context_window_override: Option<u32>,
    max_output_tokens_override: Option<u32>,
    max_tokens_field: MaxTokensField,
}

impl OpenAiProvider {
    pub fn new(api_key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
            base_url: "https://api.openai.com".to_string(),
            provider_label: "openai".to_string(),
            context_window_override: None,
            max_output_tokens_override: None,
            max_tokens_field: MaxTokensField::MaxCompletionTokens,
        }
    }

    /// Override the base URL (for Ollama, vLLM, Azure, etc.)
    pub fn with_base_url(mut self, url: String) -> Self {
        self.base_url = url.trim_end_matches('/').to_string();
        self
    }

    /// Override the provider label (e.g. "ollama", "custom")
    pub fn with_label(mut self, label: String) -> Self {
        self.provider_label = label;
        self
    }

    /// Override context limits for custom/local OpenAI-compatible endpoints.
    pub fn with_token_limits(
        mut self,
        context_window: Option<u32>,
        max_output_tokens: Option<u32>,
    ) -> Self {
        self.context_window_override = context_window;
        self.max_output_tokens_override = max_output_tokens;
        self
    }

    /// Override the output-token field used in the request body.
    pub fn with_max_tokens_field(mut self, field: MaxTokensField) -> Self {
        self.max_tokens_field = field;
        self
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    fn name(&self) -> &str {
        &self.provider_label
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let url = endpoint::chat_completions_url_for_base(&self.base_url);
        // Only known prompt-cache-key honoring providers receive the hint.
        // Gemini (OpenAI-compat) uses its own `cachedContents` API and
        // custom/local OpenAI-compat servers may reject unknown fields.
        let send_prompt_cache_key = matches!(self.provider_label.as_str(), "openai" | "cursor");
        let body =
            request::build_request_body(&request, self.max_tokens_field, send_prompt_cache_key);

        let mut request_builder = self
            .client
            .post(&url)
            .header("Content-Type", "application/json")
            .json(&body);
        if !self.api_key.is_empty() {
            request_builder =
                request_builder.header("Authorization", format!("Bearer {}", self.api_key));
        }
        let response = request_builder
            .send()
            .await
            .map_err(ProviderError::Network)?;

        let status = response.status().as_u16();
        if status != 200 {
            return Err(map_error_response(response, status).await);
        }

        let rate_limits =
            crate::rate_limit::openai_headers(&self.provider_label, response.headers());
        Ok(streaming::build_stream(response, rate_limits))
    }

    fn context_window(&self, model: &str) -> u32 {
        self.context_window_override
            .unwrap_or_else(|| limits::context_window(model))
    }

    fn max_output_tokens(&self, model: &str) -> u32 {
        self.max_output_tokens_override
            .unwrap_or_else(|| limits::max_output_tokens(model))
    }

    fn capabilities(&self) -> ProviderCapabilities {
        if self.provider_label == "custom" {
            ProviderCapabilities::custom_api()
        } else {
            ProviderCapabilities::native_api(&self.provider_label)
        }
    }

    async fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        models::fetch_model_ids(&self.client, &self.base_url, &self.api_key).await
    }
}

async fn map_error_response(response: reqwest::Response, status: u16) -> ProviderError {
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5);

    let body_text = response.text().await.unwrap_or_default();

    if is_prompt_too_long_error(status, &body_text) {
        return ProviderError::PromptTooLong;
    }

    match status {
        429 => ProviderError::RateLimit {
            retry_after_ms: retry_after * 1000,
        },
        401 => ProviderError::Authentication(format!("OpenAI auth failed: {}", body_text)),
        _ => ProviderError::Api {
            status,
            message: body_text,
        },
    }
}
