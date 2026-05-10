//! Async model-list discovery.
//!
//! After a provider is configured (key set, mode switched to API, provider
//! Arc rebuilt), we hit the provider's `/models` endpoint to learn which
//! model IDs are available for *this* key. Result is cached on the app and
//! used by `/model` instead of the static fallback table in
//! `crates/code-cli-tui/src/commands/model.rs`.
//!
//! The fetch runs on the tokio runtime so the UI never blocks. Results come
//! back via an `mpsc::UnboundedReceiver` polled in
//! `event/mod.rs::poll_model_fetch_results`. On success we open the model
//! picker automatically. On failure we still open the static fallback picker
//! so local endpoints can choose a Qwen/GLM/Llama-style model immediately.

use std::sync::Arc;

use crate::*;

pub(crate) struct ModelFetchOutcome {
    pub provider: String,
    pub result: Result<Vec<String>, String>,
}

/// Fire off a background task that fetches model IDs for the named provider.
///
/// We only spawn for providers known to support dynamic listing (everything
/// in API mode). For CLI mode we silently skip — the static `model_choices`
/// in `commands/model.rs` is the right fallback there.
pub(crate) fn spawn_model_fetch(app: &mut App, provider: String) {
    let is_api = matches!(
        app.config.provider.get(&provider).map(|e| e.mode.as_str()),
        Some("api")
    );
    if !is_api {
        return;
    }
    let provider_arc = match code_cli_core::provider_factory::create_provider_from_config(
        &app.config,
        &provider,
    ) {
        Ok(arc) => arc,
        Err(e) => {
            app.push_system_msg(format!("Cannot fetch models for {}: {}", provider, e));
            return;
        }
    };

    let tx = ensure_fetch_channel(app);
    tokio::spawn(run_fetch(provider_arc, provider, tx));
}

async fn run_fetch(
    provider_arc: Arc<dyn code_cli_provider::LlmProvider>,
    provider: String,
    tx: tokio::sync::mpsc::UnboundedSender<ModelFetchOutcome>,
) {
    let outcome = match provider_arc.list_models().await {
        Ok(ids) => ModelFetchOutcome {
            provider,
            result: Ok(ids),
        },
        Err(e) => ModelFetchOutcome {
            provider,
            result: Err(e.to_string()),
        },
    };
    let _ = tx.send(outcome);
}

fn ensure_fetch_channel(app: &mut App) -> tokio::sync::mpsc::UnboundedSender<ModelFetchOutcome> {
    if let Some(rx) = &app.bg_tasks.model_fetch_rx {
        // Reuse existing channel by cloning a new sender via an internal field
        // is not directly possible (Receiver doesn't expose its sender), so
        // we keep a paired sender on App. See `App::model_fetch_tx` below.
        let _ = rx;
    }
    if let Some(tx) = &app.bg_tasks.model_fetch_tx {
        return tx.clone();
    }
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    app.bg_tasks.model_fetch_rx = Some(rx);
    app.bg_tasks.model_fetch_tx = Some(tx.clone());
    tx
}

/// Drain incoming fetch outcomes from the background task. Called from the
/// main event loop alongside other `poll_*` functions.
pub(crate) fn poll_model_fetch_results(app: &mut App) {
    let mut delivered: Vec<ModelFetchOutcome> = Vec::new();
    if let Some(rx) = app.bg_tasks.model_fetch_rx.as_mut() {
        while let Ok(outcome) = rx.try_recv() {
            delivered.push(outcome);
        }
    }
    for outcome in delivered {
        handle_outcome(app, outcome);
    }
}

fn handle_outcome(app: &mut App, outcome: ModelFetchOutcome) {
    match outcome.result {
        Ok(models) if models.is_empty() => {
            app.push_system_msg(format!(
                "{}: provider returned an empty model list. Opening fallback picker...",
                outcome.provider
            ));
            if outcome.provider == app.provider_name {
                crate::commands::open_model_picker_with_cache(app);
            }
        }
        Ok(models) => {
            app.push_system_msg(format!(
                "\u{2713} {}: found {} models. Opening picker...",
                outcome.provider,
                models.len()
            ));
            app.model_list_cache
                .insert(outcome.provider.clone(), models);
            if outcome.provider == app.provider_name {
                crate::commands::open_model_picker_with_cache(app);
            }
        }
        Err(e) => {
            app.push_system_msg(format!(
                "Could not fetch models for {} ({}). Opening fallback picker...",
                outcome.provider, e
            ));
            if outcome.provider == app.provider_name {
                crate::commands::open_model_picker_with_cache(app);
            }
        }
    }
}
