//! Anthropic `/v1/models` listing.
//!
//! Used by `AnthropicProvider::list_models()` to dynamically discover the
//! Claude model IDs the caller's API key can access. Anthropic's models
//! endpoint authenticates with `x-api-key` and the `anthropic-version` header
//! (same shape as `/v1/messages`).

use serde::Deserialize;

use crate::types::ProviderError;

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
    if api_key.is_empty() {
        return Err(ProviderError::Authentication(
            "Anthropic /models requires an API key".to_string(),
        ));
    }
    let url = format!("{}/v1/models?limit=1000", base_url.trim_end_matches('/'));
    let response = client
        .get(&url)
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(ProviderError::Network)?;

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
