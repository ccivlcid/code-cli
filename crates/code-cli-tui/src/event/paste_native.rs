//! OS-native paste detection (Windows).
//!
//! On Windows the console input buffer carries every keystroke as a
//! `KEY_EVENT_RECORD`. When the user presses a real key the record's
//! `wVirtualKeyCode` field is set to the corresponding VK code; when the
//! console "paste" code injects clipboard contents into the same buffer,
//! every record uses `wVirtualKeyCode == 0` because no real key was
//! pressed. That single byte is the only signal the OS gives us, but it
//! is unambiguous — so we can drain a paste burst from the input queue
//! ourselves and hand it back as a single `Event::Paste(text)`, no matter
//! how the OS schedules the events.
//!
//! This bypasses crossterm's timing-based synthetic-burst detector
//! entirely on Windows: the previous heuristic broke whenever the OS
//! scheduled paste events with > 30 ms gaps (slow CPU, RDP, or running
//! inside a wrapper), letting leftover newlines slip through as
//! "user-pressed Enter" submits. Reading the queue directly removes the
//! race.
//!
//! On non-Windows platforms the entry point is a no-op stub so the call
//! site stays platform-agnostic — bracketed paste + crossterm's normal
//! event flow already handles those cases.

#[cfg(windows)]
mod imp {
    use crossterm::event::Event;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::{
        GetStdHandle, INPUT_RECORD, KEY_EVENT, KEY_EVENT_RECORD, PeekConsoleInputW,
        ReadConsoleInputW, STD_INPUT_HANDLE,
    };

    /// Peek/drain threshold. We only treat a sequence as a paste once at
    /// least this many consecutive paste-injected key-down events sit at
    /// the head of the queue. Below this, the events probably came from
    /// real keystrokes (or from a small paste that crossterm's normal
    /// path already handles cleanly).
    const MIN_PASTE_EVENTS: usize = 4;
    /// Number of records we look at per `PeekConsoleInputW` call. Has to
    /// be large enough to confidently classify a paste vs a typing run
    /// without doing many syscalls in the hot path.
    const PEEK_BUFFER_SIZE: usize = 256;

    /// Try to drain a paste burst from the console input queue. Returns
    /// `Some(Event::Paste(text))` if at least `MIN_PASTE_EVENTS`
    /// consecutive paste-injected key events were waiting; the returned
    /// text reassembles every UTF-16 unit (including surrogate pairs)
    /// emitted by those events. Returns `None` when no paste burst is
    /// pending so the caller falls back to crossterm's `event::read`.
    pub(crate) fn try_drain_paste() -> Option<Event> {
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        if handle.is_null() || handle == invalid_handle() {
            return None;
        }
        // First peek decides whether the queue starts with a paste run.
        // If not, do nothing — the caller will read normally. If yes,
        // drain in a loop because the OS can deliver more paste events
        // after our initial peek (especially for very large pastes).
        let mut peek_buf = [empty_record(); PEEK_BUFFER_SIZE];
        let initial_paste_run = count_paste_prefix(handle, &mut peek_buf)?;
        if initial_paste_run < MIN_PASTE_EVENTS {
            return None;
        }

        let mut units: Vec<u16> = Vec::with_capacity(initial_paste_run * 2);
        drain_paste_run(handle, initial_paste_run, &mut peek_buf, &mut units);

        // Keep draining as long as the queue still starts with paste-
        // injected events. New ones can arrive between our peek and our
        // read because clipboards on Windows post their contents in
        // chunks; this loop stitches those chunks together so the entire
        // paste is one `Event::Paste` from the caller's perspective.
        loop {
            let next_run = count_paste_prefix(handle, &mut peek_buf).unwrap_or(0);
            if next_run == 0 {
                break;
            }
            drain_paste_run(handle, next_run, &mut peek_buf, &mut units);
        }

        if units.is_empty() {
            return None;
        }
        let text: String = char::decode_utf16(units).filter_map(Result::ok).collect();
        if text.is_empty() {
            return None;
        }
        Some(Event::Paste(text))
    }

    fn count_paste_prefix(handle: HANDLE, buf: &mut [INPUT_RECORD]) -> Option<usize> {
        let mut peeked = 0u32;
        let ok =
            unsafe { PeekConsoleInputW(handle, buf.as_mut_ptr(), buf.len() as u32, &mut peeked) };
        if ok == 0 || peeked == 0 {
            return Some(0);
        }
        let mut count = 0usize;
        for record in &buf[..peeked as usize] {
            if is_paste_injected_key(record) {
                count += 1;
            } else {
                break;
            }
        }
        Some(count)
    }

    fn drain_paste_run(
        handle: HANDLE,
        run_len: usize,
        scratch: &mut [INPUT_RECORD],
        units: &mut Vec<u16>,
    ) {
        let mut remaining = run_len;
        while remaining > 0 {
            let to_read = remaining.min(scratch.len());
            let mut read = 0u32;
            let ok = unsafe {
                ReadConsoleInputW(handle, scratch.as_mut_ptr(), to_read as u32, &mut read)
            };
            if ok == 0 || read == 0 {
                return;
            }
            for record in &scratch[..read as usize] {
                if let Some(unit) = paste_unit(record) {
                    units.push(unit);
                }
            }
            remaining = remaining.saturating_sub(read as usize);
        }
    }

    /// `wVirtualKeyCode == 0` is the OS-level signal that this record was
    /// injected by paste, not produced by a real keystroke. We additionally
    /// require the key-down half of the up/down pair so we don't double-
    /// count, and a non-zero unicode unit so empty filler records are
    /// ignored.
    fn is_paste_injected_key(record: &INPUT_RECORD) -> bool {
        if record.EventType != KEY_EVENT as u16 {
            return false;
        }
        let key: &KEY_EVENT_RECORD = unsafe { &record.Event.KeyEvent };
        key.bKeyDown != 0 && key.wVirtualKeyCode == 0 && unsafe { key.uChar.UnicodeChar } != 0
    }

    fn paste_unit(record: &INPUT_RECORD) -> Option<u16> {
        if record.EventType != KEY_EVENT as u16 {
            return None;
        }
        let key: &KEY_EVENT_RECORD = unsafe { &record.Event.KeyEvent };
        if key.bKeyDown == 0 {
            return None;
        }
        let unit = unsafe { key.uChar.UnicodeChar };
        if unit == 0 {
            return None;
        }
        Some(unit)
    }

    fn empty_record() -> INPUT_RECORD {
        // `INPUT_RECORD` does not implement `Default` (the inner union has
        // no default), so we zero a small buffer manually; the OS will
        // overwrite every field PeekConsoleInputW actually returns.
        // SAFETY: a fully-zeroed `INPUT_RECORD` is a valid representation
        // (`EventType == 0` is invalid for the OS but valid for us as an
        // initial state, and the union zeroes one variant which is also
        // valid for read-only inspection until the API writes real data).
        unsafe { std::mem::zeroed() }
    }

    fn invalid_handle() -> HANDLE {
        // `INVALID_HANDLE_VALUE` from windows-sys equals -1 cast to HANDLE.
        -1isize as HANDLE
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::System::Console::{FOCUS_EVENT, KEY_EVENT_RECORD_0, MOUSE_EVENT};

        fn key_record(is_down: bool, virtual_key_code: u16, unicode_char: u16) -> INPUT_RECORD {
            let mut rec: INPUT_RECORD = unsafe { std::mem::zeroed() };
            rec.EventType = KEY_EVENT as u16;
            let mut key: KEY_EVENT_RECORD = unsafe { std::mem::zeroed() };
            key.bKeyDown = if is_down { 1 } else { 0 };
            key.wRepeatCount = 1;
            key.wVirtualKeyCode = virtual_key_code;
            key.uChar = KEY_EVENT_RECORD_0 {
                UnicodeChar: unicode_char,
            };
            rec.Event.KeyEvent = key;
            rec
        }

        fn non_key_record(event_type: u16) -> INPUT_RECORD {
            let mut rec: INPUT_RECORD = unsafe { std::mem::zeroed() };
            rec.EventType = event_type;
            rec
        }

        /// `wVirtualKeyCode == 0` plus key-down plus a real unicode unit is
        /// the OS signature for "the console pasted this, no key was pressed."
        /// All three have to be true — the previous ad-hoc burst detector
        /// could not see this signal at all.
        #[test]
        fn paste_injected_key_is_keydown_with_zero_vk_and_unit() {
            let paste = key_record(true, 0, b'a' as u16);
            assert!(is_paste_injected_key(&paste));
            assert_eq!(paste_unit(&paste), Some(b'a' as u16));
        }

        /// A real keystroke always carries the virtual-key code that the
        /// keyboard driver reported. Even with the same unicode payload, a
        /// non-zero VK means a human pressed a key — never a paste.
        #[test]
        fn real_keystroke_with_nonzero_vk_is_not_classified_as_paste() {
            let typed = key_record(true, 0x41 /* VK_A */, b'a' as u16);
            assert!(!is_paste_injected_key(&typed));
        }

        /// Each console key event arrives as a key-down + key-up pair.
        /// Counting both would double-count every pasted char, so the
        /// detector has to skip key-up records (and `paste_unit` follows
        /// the same rule).
        #[test]
        fn keyup_record_is_skipped_even_when_paste_injected() {
            let up = key_record(false, 0, b'a' as u16);
            assert!(!is_paste_injected_key(&up));
            assert_eq!(paste_unit(&up), None);
        }

        /// Empty unicode-unit records are filler that the console emits in
        /// some scenarios; treating them as paste content would corrupt the
        /// reassembled text.
        #[test]
        fn zero_unicode_unit_is_not_paste_content() {
            let blank = key_record(true, 0, 0);
            assert!(!is_paste_injected_key(&blank));
            assert_eq!(paste_unit(&blank), None);
        }

        /// Mouse / focus / window events live in the same input queue as
        /// key events, so the detector must reject them outright — they are
        /// never paste payload.
        #[test]
        fn non_key_event_types_are_never_paste() {
            let mouse = non_key_record(MOUSE_EVENT as u16);
            let focus = non_key_record(FOCUS_EVENT as u16);
            assert!(!is_paste_injected_key(&mouse));
            assert!(!is_paste_injected_key(&focus));
            assert_eq!(paste_unit(&mouse), None);
            assert_eq!(paste_unit(&focus), None);
        }

        /// Surrogate-pair regression: emoji and other supplementary-plane
        /// chars arrive as TWO consecutive paste-injected records (high +
        /// low surrogate). Stitching them through `char::decode_utf16` is
        /// what makes "📋" round-trip; concatenating them naively would
        /// produce a replacement char.
        #[test]
        fn supplementary_plane_chars_round_trip_via_utf16_decode() {
            let high = 0xD83D_u16;
            let low = 0xDCCB_u16;
            let units = vec![high, low];
            let text: String = char::decode_utf16(units).filter_map(Result::ok).collect();
            assert_eq!(text, "\u{1F4CB}");
        }
    }
}

#[cfg(windows)]
pub(crate) use imp::try_drain_paste;

#[cfg(not(windows))]
pub(crate) fn try_drain_paste() -> Option<crossterm::event::Event> {
    None
}
