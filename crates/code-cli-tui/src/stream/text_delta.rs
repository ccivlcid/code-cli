//! Process model text deltas into the streaming response buffer and the
//! incremental stable-line cache used by `render/streaming`.

use crate::*;

pub(super) fn handle_text_delta(app: &mut App, text: &str) {
    if app.streaming_cache.response.is_empty() {
        app.set_turn_notice(
            ActivityStatus::Running,
            "Writing response",
            "Streaming the model output",
            None,
        );
    }
    let chunk_start = app.streaming_cache.response.len();
    app.streaming_cache.response.push_str(text);
    // Search the just-appended chunk only — `streaming_cache.response` may be hundreds
    // of KB into a long turn, and the last newline (if any) is by definition
    // inside `text`, so scanning the full buffer with `streaming_cache.response.rfind`
    // does the same work the chunk does plus an O(buffer) backward walk.
    if let Some(rel_nl) = text.rfind('\n') {
        let new_stable_end = chunk_start + rel_nl + 1;
        if new_stable_end > app.streaming_cache.stable_len {
            let new_stable =
                &app.streaming_cache.response[app.streaming_cache.stable_len..new_stable_end];
            crate::render::render_streaming_content(
                &mut app.streaming_cache.render_state,
                new_stable,
                &mut app.streaming_cache.stable_lines,
            );
            app.streaming_cache.stable_len = new_stable_end;
        }
    }
}
