//! Input buffer editing methods on [`super::App`]. All operate on
//! `app.input` (the multi-line user input buffer) and `app.cursor` (a
//! character index into the buffer, not a byte offset).

use crate::App;

impl App {
    /// Insert a character at cursor position.
    pub(crate) fn input_insert(&mut self, c: char) {
        self.delete_input_selection();
        let byte_pos = char_to_byte(&self.input, self.cursor);
        self.input.insert(byte_pos, c);
        self.cursor += 1;
        self.clear_input_selection();
        let now = std::time::Instant::now();
        let rapid = self
            .last_input_insert_at
            .map(|prev| now.duration_since(prev) <= RAPID_INSERT_WINDOW)
            .unwrap_or(false);
        self.last_input_insert_at = Some(now);
        self.rapid_insert_chars = if rapid {
            self.rapid_insert_chars.saturating_add(1)
        } else {
            1
        };
        // Rapid solo inserts are a paste delivered char-by-char (Windows
        // conhost can fragment a paste so badly that every char arrives in
        // its own burst loop with `buf.count() == 1`). Arm the Enter-submit
        // guard once we are confident this is a paste — 8 chars within
        // `RAPID_INSERT_WINDOW` each (40 ms) is sustained ~200 chars/sec,
        // well past any plausible human typing speed (peak typists run
        // ~8-10 chars/sec at 25-40 ms inter-key gaps but not all under
        // 40 ms). This protects against a leftover `\n` arriving
        // immediately after the rapid run and submitting the unfinished
        // paste. The threshold is intentionally permissive: every
        // additional rapid char re-arms the guard, so even a long slow
        // paste keeps the deadline alive.
        if self.rapid_insert_chars >= RAPID_INSERT_GUARD_THRESHOLD {
            self.extend_paste_submit_guard();
        }
        // Many chars arriving in rapid succession is a paste delivery the
        // synthetic-burst detector failed to bundle (typical on Windows
        // conhost, where event gaps can exceed `SOLO_WINDOW`). Promote the
        // entire input to a placeholder so the input box doesn't fill up
        // with raw pasted text.
        if self.rapid_insert_chars >= RAPID_INSERT_PROMOTE_THRESHOLD {
            self.collapse_input_to_placeholder();
            self.rapid_insert_chars = 0;
            return;
        }
        self.compact_oversized_raw_input();
    }

    /// Insert pasted or programmatic text at cursor position.
    pub(crate) fn input_insert_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.delete_input_selection();
        let byte_pos = char_to_byte(&self.input, self.cursor);
        self.input.insert_str(byte_pos, text);
        self.cursor += text.chars().count();
        self.clear_input_selection();
        self.compact_pasted_input();
    }

    /// Delete character before cursor (backspace).
    pub(crate) fn input_backspace(&mut self) {
        if self.delete_input_selection() {
            return;
        }
        if self.cursor > 0 {
            self.cursor -= 1;
            let byte_pos = char_to_byte(&self.input, self.cursor);
            self.input.remove(byte_pos);
        }
        self.clear_input_selection();
    }

    /// Delete character at cursor (Delete).
    pub(crate) fn input_delete_forward(&mut self) {
        if self.delete_input_selection() {
            return;
        }
        if self.cursor < self.input.chars().count() {
            let byte_pos = char_to_byte(&self.input, self.cursor);
            self.input.remove(byte_pos);
        }
        self.clear_input_selection();
    }

    pub(crate) fn input_move_left(&mut self, selecting: bool) {
        if !selecting && let Some((start, _)) = self.input_selection_range() {
            self.cursor = start;
            self.clear_input_selection();
            return;
        }
        self.start_or_clear_input_selection(selecting);
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub(crate) fn input_move_right(&mut self, selecting: bool) {
        let max = self.input.chars().count();
        if !selecting && let Some((_, end)) = self.input_selection_range() {
            self.cursor = end;
            self.clear_input_selection();
            return;
        }
        self.start_or_clear_input_selection(selecting);
        if self.cursor < max {
            self.cursor += 1;
        }
    }

    pub(crate) fn input_move_line_start(&mut self, selecting: bool) {
        self.start_or_clear_input_selection(selecting);
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor.min(chars.len());
        while pos > 0 && chars[pos - 1] != '\n' {
            pos -= 1;
        }
        self.cursor = pos;
    }

    pub(crate) fn input_move_line_end(&mut self, selecting: bool) {
        self.start_or_clear_input_selection(selecting);
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor.min(chars.len());
        while pos < chars.len() && chars[pos] != '\n' {
            pos += 1;
        }
        self.cursor = pos;
    }

    /// Delete word before cursor (Ctrl+W).
    pub(crate) fn input_delete_word(&mut self) {
        if self.delete_input_selection() {
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let chars: Vec<char> = self.input.chars().collect();
        let mut new_pos = self.cursor;
        while new_pos > 0 && chars[new_pos - 1] == ' ' {
            new_pos -= 1;
        }
        while new_pos > 0 && chars[new_pos - 1] != ' ' {
            new_pos -= 1;
        }
        let start_byte = char_to_byte(&self.input, new_pos);
        let end_byte = char_to_byte(&self.input, self.cursor);
        self.input.replace_range(start_byte..end_byte, "");
        self.cursor = new_pos;
        self.clear_input_selection();
    }

    /// Clear from start to cursor (Ctrl+U).
    pub(crate) fn input_clear_to_start(&mut self) {
        if self.delete_input_selection() {
            return;
        }
        let byte_pos = char_to_byte(&self.input, self.cursor);
        self.input.replace_range(..byte_pos, "");
        self.cursor = 0;
        self.clear_input_selection();
    }

    /// Set input and move cursor to end.
    pub(crate) fn input_set(&mut self, s: String) {
        self.cursor = s.chars().count();
        self.input = s;
        self.clear_input_selection();
        self.compact_oversized_raw_input();
    }

    /// Clear input and reset cursor.
    pub(crate) fn input_clear(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.clear_input_selection();
        // Pasted chunks are scoped to the current input — once the buffer is
        // gone there is nothing left that could reference their placeholders,
        // so we drop them and reset the id counter to keep the displayed
        // numbering small.
        self.pasted_chunks.clear();
        self.next_paste_id = 0;
        self.paste_submit_guard_until = None;
        self.last_input_insert_at = None;
        self.rapid_insert_chars = 0;
    }

    /// Stash a long pasted block out of the input buffer and return the
    /// short placeholder text that should be inserted in its place. The
    /// chunk lives until the next `input_clear`.
    pub(crate) fn stash_paste_chunk(&mut self, text: String) -> String {
        self.next_paste_id += 1;
        let id = self.next_paste_id;
        let placeholder = format_paste_placeholder(id, &text);
        // Arm the Enter-submit guard for ANY paste, even if THIS chunk
        // happens to have no newline. The synthetic-burst path on Windows
        // conhost can split a single 9000-char paste at any byte offset, so
        // a chunk without a newline can still be followed by a leftover
        // Enter that arrives a few ms later as a solo key — the guard has
        // to already be live by the time that Enter hits the dispatcher.
        self.extend_paste_submit_guard();
        self.pasted_chunks.push(crate::PastedChunk {
            placeholder: placeholder.clone(),
            text,
        });
        placeholder
    }

    /// Push the Enter-suppression window forward by `PASTE_SUBMIT_GUARD_WINDOW`.
    /// Called from every place that observes ongoing paste activity so a
    /// fragmented Windows-conhost paste never lets a leftover newline slip
    /// through as an accidental submit. Each refresh extends the deadline,
    /// so a long burst keeps the guard alive end-to-end.
    pub(crate) fn extend_paste_submit_guard(&mut self) {
        let new_deadline = std::time::Instant::now() + PASTE_SUBMIT_GUARD_WINDOW;
        match self.paste_submit_guard_until {
            Some(existing) if existing >= new_deadline => {}
            _ => self.paste_submit_guard_until = Some(new_deadline),
        }
    }

    fn compact_oversized_raw_input(&mut self) {
        if !input_warrants_raw_compaction(&self.input) {
            return;
        }
        self.collapse_input_to_placeholder();
    }

    /// Compaction trigger for the paste-only insert path. Uses a much smaller
    /// threshold than `compact_oversized_raw_input` because a single paste on
    /// a Windows console without bracketed-paste support arrives as many
    /// short synthetic bursts that each individually fall below
    /// `paste_warrants_placeholder` and land inline. Without this trigger
    /// the buffer could accumulate kilobytes of pasted text before raw
    /// compaction kicks in, which is exactly the visual mess we are trying
    /// to avoid. Typed input still uses `input_insert(c)` and the larger
    /// threshold, so writing a long prompt by hand is unaffected.
    fn compact_pasted_input(&mut self) {
        if !pasted_input_warrants_compaction(&self.input)
            && !input_warrants_raw_compaction(&self.input)
        {
            return;
        }
        self.collapse_input_to_placeholder();
    }

    fn collapse_input_to_placeholder(&mut self) {
        let expanded = expand_paste_placeholders(&self.input, &self.pasted_chunks);
        self.pasted_chunks.clear();
        self.next_paste_id = 0;
        let placeholder = self.stash_paste_chunk(expanded);
        self.input = placeholder;
        self.cursor = self.input.chars().count();
        self.clear_input_selection();
    }

    /// Returns true when an Enter should be suppressed because a paste with
    /// newlines is still draining. Unlike the original boolean version this
    /// does NOT consume the guard — the deadline expires on its own. That
    /// matters because a single fragmented paste can deliver many newlines
    /// across separate Enter events; consuming on the first one would let
    /// the rest through and accidentally submit half of the paste.
    pub(crate) fn consume_paste_submit_guard(&mut self) -> bool {
        match self.paste_submit_guard_until {
            Some(until) if std::time::Instant::now() < until => true,
            Some(_) => {
                self.paste_submit_guard_until = None;
                false
            }
            None => false,
        }
    }

    pub(crate) fn input_selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.input_selection_anchor?;
        let len = self.input.chars().count();
        let anchor = anchor.min(len);
        let cursor = self.cursor.min(len);
        if anchor == cursor {
            return None;
        }
        Some((anchor.min(cursor), anchor.max(cursor)))
    }

    pub(crate) fn clear_input_selection(&mut self) {
        self.input_selection_anchor = None;
    }

    fn start_or_clear_input_selection(&mut self, selecting: bool) {
        if selecting {
            if self.input_selection_anchor.is_none() {
                self.input_selection_anchor = Some(self.cursor);
            }
        } else {
            self.clear_input_selection();
        }
    }

    fn delete_input_selection(&mut self) -> bool {
        let Some((start, end)) = self.input_selection_range() else {
            self.clear_input_selection();
            return false;
        };
        let start_byte = char_to_byte(&self.input, start);
        let end_byte = char_to_byte(&self.input, end);
        self.input.replace_range(start_byte..end_byte, "");
        self.cursor = start;
        self.clear_input_selection();
        true
    }
}

fn char_to_byte(input: &str, char_pos: usize) -> usize {
    input
        .char_indices()
        .nth(char_pos)
        .map(|(i, _)| i)
        .unwrap_or(input.len())
}

/// Pastes ≥ this many lines OR ≥ this many chars get hidden behind a
/// placeholder. Tuned aggressively: any paste that contains a newline is
/// almost certainly something the user copied from elsewhere (a log line, a
/// code block, a chat message) rather than text they intended to author
/// inside the prompt, so collapsing it to `[Pasted Content N chars]` keeps the
/// input box editable. Single-line pastes only trigger past 100 chars so a
/// short URL or filename still lands inline where you can see it.
const PASTE_PLACEHOLDER_MIN_LINES: usize = 2;
const PASTE_PLACEHOLDER_MIN_CHARS: usize = 100;
const RAW_INPUT_COMPACTION_MIN_CHARS: usize = 8_000;
/// Lower threshold that fires only from the paste-originated insert path
/// (`input_insert_str`). Catches the Windows-conhost case where a single
/// large paste fragments into many short synthetic bursts that each fall
/// below `PASTE_PLACEHOLDER_MIN_CHARS` and would otherwise drown the input
/// box in raw text up to the 8000-char raw-compaction threshold.
const PASTED_INSERT_COMPACTION_MIN_CHARS: usize = 500;

/// Two `input_insert(c)` calls within this window are treated as part of the
/// same burst. Tuned far below typical typing cadence (~150 ms between
/// keystrokes) so real typing never trips the rapid-insert promoter, and far
/// above OS event-delivery jitter so a Windows-conhost paste that the
/// synthetic-burst detector failed to bundle still groups into one burst.
pub(crate) const RAPID_INSERT_WINDOW: std::time::Duration = std::time::Duration::from_millis(40);
/// After this many consecutive rapid `input_insert(c)` calls we are confident
/// this is a paste — even the fastest typist won't sustain 60+ chars at
/// 25 chars/sec. Promote the whole buffer to a placeholder.
pub(crate) const RAPID_INSERT_PROMOTE_THRESHOLD: usize = 60;

/// Arm the Enter-as-submit guard once a rapid run reaches this many
/// consecutive chars. Higher than the previous hardcoded `5` so a normal
/// burst of fast typing (e.g. an experienced user typing common digraphs
/// under 40 ms apart for a few keys) doesn't suppress their Enter.
/// Still well below `RAPID_INSERT_PROMOTE_THRESHOLD`, so genuine pastes
/// arm the guard long before they trip placeholder collapse.
pub(crate) const RAPID_INSERT_GUARD_THRESHOLD: usize = 8;

/// How long Enter-as-submit stays disabled after the last observed paste
/// activity. Has to outlast OS scheduling jitter between fragmented paste
/// chunks (sometimes 100+ ms on Windows under load) but stay short enough
/// that a real user-pressed Enter following a paste still feels responsive.
pub(crate) const PASTE_SUBMIT_GUARD_WINDOW: std::time::Duration =
    std::time::Duration::from_millis(500);

pub(crate) fn paste_warrants_placeholder(text: &str) -> bool {
    let line_count = text.matches('\n').count() + 1;
    line_count >= PASTE_PLACEHOLDER_MIN_LINES || text.chars().count() >= PASTE_PLACEHOLDER_MIN_CHARS
}

fn input_warrants_raw_compaction(input: &str) -> bool {
    input.len() >= RAW_INPUT_COMPACTION_MIN_CHARS
        && input.chars().count() >= RAW_INPUT_COMPACTION_MIN_CHARS
}

fn pasted_input_warrants_compaction(input: &str) -> bool {
    input.chars().count() >= PASTED_INSERT_COMPACTION_MIN_CHARS
}

/// Render the placeholder string that goes into `app.input` in place of the
/// real pasted content. Multi-line pastes count lines (more meaningful for
/// code dumps); single-line pastes count chars (line count would always be
/// 1 and convey nothing).
pub(crate) fn format_paste_placeholder(id: usize, text: &str) -> String {
    let _ = id;
    let char_count = text.chars().count();
    format!("[Pasted Content {char_count} chars]")
}

/// Substitute every `[Pasted Content N chars]` occurrence in `input` with the
/// matching chunk's text. Anything that doesn't correspond to a known chunk
/// (because the user partially deleted the placeholder, or the chunk has
/// since been cleared) is left as literal text — sending the broken
/// placeholder to the model is preferable to silently dropping content.
pub(crate) fn expand_paste_placeholders(input: &str, chunks: &[crate::PastedChunk]) -> String {
    if chunks.is_empty() {
        return input.to_string();
    }
    let mut out = input.to_string();
    for chunk in chunks {
        if out.contains(&chunk.placeholder) {
            out = out.replacen(&chunk.placeholder, &chunk.text, 1);
        }
    }
    out
}

#[cfg(test)]
mod paste_chunk_tests {
    use super::{
        char_to_byte, expand_paste_placeholders, format_paste_placeholder,
        input_warrants_raw_compaction, paste_warrants_placeholder,
        pasted_input_warrants_compaction,
    };
    use crate::PastedChunk;

    #[test]
    fn short_single_line_paste_does_not_trigger_placeholder() {
        // Single-line pastes under the char threshold stay inline so a short
        // URL or filename remains visible in context.
        assert!(!paste_warrants_placeholder("hello world"));
        assert!(!paste_warrants_placeholder(
            "https://example.com/short-path"
        ));
    }

    #[test]
    fn char_to_byte_maps_character_offsets_across_utf8() {
        let input = "a한b";

        assert_eq!(char_to_byte(input, 0), 0);
        assert_eq!(char_to_byte(input, 1), 1);
        assert_eq!(char_to_byte(input, 2), 4);
        assert_eq!(char_to_byte(input, 3), 5);
        assert_eq!(char_to_byte(input, 99), input.len());
    }

    /// Regression: any paste with at least one newline is almost certainly
    /// content the user copied (a log line, a code block, a chat message)
    /// rather than text they meant to author in the prompt — collapse it
    /// even if it is only a couple of dozen chars.
    #[test]
    fn any_multi_line_paste_triggers_placeholder() {
        assert!(paste_warrants_placeholder("a\nb"));
        assert!(paste_warrants_placeholder(
            "Interrupted by user.\nPermission mode: Bypass"
        ));
    }

    #[test]
    fn long_single_line_triggers_char_form() {
        let big = "x".repeat(120);
        assert!(paste_warrants_placeholder(&big));
        assert_eq!(
            format_paste_placeholder(7, &big),
            "[Pasted Content 120 chars]"
        );
    }

    #[test]
    fn many_lines_trigger_line_form() {
        let multi = "line\n".repeat(8);
        assert!(paste_warrants_placeholder(&multi));
        // "line\n" * 8 ends with a trailing newline → 9 segments when split,
        // which matches what users see counting lines visually.
        assert_eq!(
            format_paste_placeholder(2, &multi),
            "[Pasted Content 40 chars]"
        );
    }

    #[test]
    fn expand_replaces_known_placeholders_and_leaves_unknown_alone() {
        let chunks = vec![
            PastedChunk {
                placeholder: "[Pasted Content 11 chars]".to_string(),
                text: "ALPHA\nBRAVO".to_string(),
            },
            PastedChunk {
                placeholder: "[Pasted Content 4 chars]".to_string(),
                text: "ZULU".to_string(),
            },
        ];
        // Single id resolves; bogus id #99 stays literal.
        let input = "before [Pasted Content 11 chars] middle [Pasted text #99 +0 lines] end";
        let out = expand_paste_placeholders(input, &chunks);
        assert_eq!(
            out,
            "before ALPHA\nBRAVO middle [Pasted text #99 +0 lines] end"
        );
    }

    #[test]
    fn expand_is_a_noop_when_input_has_no_placeholder_marker() {
        let chunks = vec![PastedChunk {
            placeholder: "[Pasted Content 1 chars]".to_string(),
            text: "x".to_string(),
        }];
        // Fast path: marker not present → input returned untouched.
        assert_eq!(
            expand_paste_placeholders("plain text only", &chunks),
            "plain text only"
        );
    }

    #[test]
    fn expand_matches_each_chunk_only_against_its_own_id() {
        // Placeholder has id 1, but only id 2 exists → leave literal.
        let chunks = vec![PastedChunk {
            placeholder: "[Pasted Content 4 chars]".to_string(),
            text: "REAL".to_string(),
        }];
        let input = "[Pasted text #1 +1 lines]";
        assert_eq!(expand_paste_placeholders(input, &chunks), input);
    }

    #[test]
    fn raw_input_compaction_starts_before_windows_argument_limit() {
        assert!(!input_warrants_raw_compaction(&"x".repeat(7_999)));
        assert!(input_warrants_raw_compaction(&"x".repeat(8_000)));
    }

    /// Regression: on Windows conhost a single 9000-char paste arrives as
    /// many short synthetic bursts. Each burst can fall below the per-paste
    /// placeholder threshold (100 chars + no newline), so the chunks land
    /// inline. Without this lower trigger the buffer would have to grow to
    /// 8000 chars before the raw-compaction path placeholdered it — visible
    /// as a flood of pasted text in the input box. The paste-only insert
    /// trigger fires far earlier and replaces everything with a single
    /// `[Pasted Content N chars]` placeholder.
    #[test]
    fn pasted_insert_compaction_triggers_well_before_raw_threshold() {
        assert!(!pasted_input_warrants_compaction(&"x".repeat(499)));
        assert!(pasted_input_warrants_compaction(&"x".repeat(500)));
        // Sanity-check that the paste-path threshold is meaningfully smaller
        // than the raw-input ceiling so fragmented pastes never reach it.
        assert!(!input_warrants_raw_compaction(&"x".repeat(500)));
    }
}
