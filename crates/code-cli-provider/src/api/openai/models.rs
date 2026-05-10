//! OpenAI-compatible `/models` listing.
//!
//! Used by `OpenAiProvider::list_models()` to dynamically discover available
//! model IDs at the configured base URL. Works against OpenAI itself
//! (`https://api.openai.com`), Ollama (`http://localhost:11434/v1`), Gemini
//! OpenAI-compat (`generativelanguage.googleapis.com/v1beta/openai`), vLLM,
//! LM Studio, OpenRouter and any other server that exposes `/v1/models`.

use serde::Deserialize;

use crate::types::ProviderError;

use super::endpoint::models_url_for_base;

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    id: String,
}

pub(super) async fn fetch_model_ids(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>, ProviderError> {
    let url = models_url_for_base(base_url);
    let mut request = client
        .get(&url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json");
    if !api_key.is_empty() {
        request = request.header("Authorization", format!("Bearer {api_key}"));
    }
    let response = request.send().await.map_err(ProviderError::Network)?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(map_error(response, status).await);
    }

    let body: ModelsResponse = response
        .json()
        .await
        .map_err(|e| ProviderError::Parse(format!("/models: {}", e)))?;

    let mut ids: Vec<String> = body
        .data
        .into_iter()
        .map(|entry| entry.id)
        .filter(|id| !id.trim().is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

async fn map_error(response: reqwest::Response, status: u16) -> ProviderError {
    let body_text = response.text().await.unwrap_or_default();
    match status {
        401 | 403 => ProviderError::Authentication(format!("/models {}: {}", status, body_text)),
        429 => ProviderError::RateLimit {
            retry_after_ms: 5_000,
        },
        _ => ProviderError::Api {
            status,
            message: body_text,
        },
    }
}
