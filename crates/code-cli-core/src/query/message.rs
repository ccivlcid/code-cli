use code_cli_provider::{ApiMessage, ContentBlock, Role, TokenUsage};

use super::{EventTx, ResponseMetrics, TurnEvent};

pub(super) fn send_turn_complete(event_tx: &EventTx, usage: &TokenUsage, metrics: ResponseMetrics) {
    let _ = event_tx.send(TurnEvent::TurnComplete {
        usage: usage.clone(),
        metrics,
    });
}

pub(super) fn send_status(event_tx: &EventTx, message: impl Into<String>) {
    let _ = event_tx.send(TurnEvent::Error(message.into()));
}

pub(super) fn text_message(role: Role, text: &str) -> ApiMessage {
    ApiMessage {
        role,
        content: vec![ContentBlock::Text {
            text: text.to_string(),
        }],
    }
}
