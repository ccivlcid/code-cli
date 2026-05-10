//! Animated kaomoji face used by the prompt pet affordance.
//!
//! The pet is just a face — no body, no limbs, no silhouette. Three face
//! "personalities" (Cute, Cool, Hyper) each express the four workspace
//! moods through small character animations. Three rows × eleven columns.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::{ActivityStatus, clr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PetKind {
    #[default]
    Cute,
    Cool,
    Hyper,
}

impl PetKind {
    pub(crate) const ALL: &'static [PetKind] = &[PetKind::Cute, PetKind::Cool, PetKind::Hyper];

    pub(crate) fn name(self) -> &'static str {
        match self {
            PetKind::Cute => "cute",
            PetKind::Cool => "cool",
            PetKind::Hyper => "hyper",
        }
    }

    pub(crate) fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "cute" => Some(PetKind::Cute),
            "cool" => Some(PetKind::Cool),
            "hyper" | "excited" => Some(PetKind::Hyper),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Mood {
    Idle,
    Thinking,
    Working,
    Error,
}

fn mood_for(status: ActivityStatus, is_streaming: bool, has_workspace_activity: bool) -> Mood {
    match status {
        ActivityStatus::Error => Mood::Error,
        ActivityStatus::Interrupted => Mood::Error,
        ActivityStatus::Running if is_streaming => Mood::Thinking,
        ActivityStatus::Running if has_workspace_activity => Mood::Working,
        ActivityStatus::Running => Mood::Thinking,
        ActivityStatus::Success | ActivityStatus::Info => Mood::Idle,
    }
}

/// One frame: three rows, eleven columns. Top and bottom rows are blank so
/// the face floats centered with breathing room.
type Frame = [&'static str; 3];

#[cfg(test)]
const PET_HEIGHT: u16 = 3;
const BLANK: &str = "           "; // 11 spaces

#[rustfmt::skip]
fn frames(kind: PetKind, mood: Mood) -> &'static [Frame] {
    match (kind, mood) {
        // ── Cute: warm `^_^` style ─────────────────────────────────────
        (PetKind::Cute, Mood::Idle) => &[
            [BLANK, r" ( ^ _ ^ ) ", BLANK],
            [BLANK, r" ( - _ - ) ", BLANK],
            [BLANK, r" ( ^ _ ^ ) ", BLANK],
        ],
        (PetKind::Cute, Mood::Thinking) => &[
            [BLANK, r" ( o _ O ) ", BLANK],
            [BLANK, r" ( O _ o ) ", BLANK],
            [BLANK, r" ( ? . ? ) ", BLANK],
        ],
        (PetKind::Cute, Mood::Working) => &[
            [BLANK, r" ( ^ v ^ ) ", BLANK],
            [BLANK, r" ( ^ w ^ ) ", BLANK],
            [BLANK, r" ( ^ v ^ ) ", BLANK],
        ],
        (PetKind::Cute, Mood::Error) => &[
            [BLANK, r" ( T _ T ) ", BLANK],
            [BLANK, r" ( T . T ) ", BLANK],
            [BLANK, r" ( T _ T ) ", BLANK],
        ],

        // ── Cool: deadpan, narrow eyes ─────────────────────────────────
        (PetKind::Cool, Mood::Idle) => &[
            [BLANK, r" ( - _ - ) ", BLANK],
            [BLANK, r" ( = _ = ) ", BLANK],
            [BLANK, r" ( - _ - ) ", BLANK],
        ],
        (PetKind::Cool, Mood::Thinking) => &[
            [BLANK, r" ( o _ - ) ", BLANK],
            [BLANK, r" ( - _ o ) ", BLANK],
            [BLANK, r" ( . . . ) ", BLANK],
        ],
        (PetKind::Cool, Mood::Working) => &[
            [BLANK, r" ( = w = ) ", BLANK],
            [BLANK, r" ( - w - ) ", BLANK],
            [BLANK, r" ( = w = ) ", BLANK],
        ],
        (PetKind::Cool, Mood::Error) => &[
            [BLANK, r" ( ; _ ; ) ", BLANK],
            [BLANK, r" ( T _ T ) ", BLANK],
            [BLANK, r" ( ; _ ; ) ", BLANK],
        ],

        // ── Hyper: excited, sparkly eyes ───────────────────────────────
        (PetKind::Hyper, Mood::Idle) => &[
            [BLANK, r" ( > w < ) ", BLANK],
            [BLANK, r" ( ^ o ^ ) ", BLANK],
            [BLANK, r" ( > w < ) ", BLANK],
        ],
        (PetKind::Hyper, Mood::Thinking) => &[
            [BLANK, r" ( O w o ) ", BLANK],
            [BLANK, r" ( o w O ) ", BLANK],
            [BLANK, r" ( ? w ? ) ", BLANK],
        ],
        (PetKind::Hyper, Mood::Working) => &[
            [BLANK, r" ( * w * ) ", BLANK],
            [BLANK, r" ( ^ w ^ ) ", BLANK],
            [BLANK, r" ( * w * ) ", BLANK],
        ],
        (PetKind::Hyper, Mood::Error) => &[
            [BLANK, r" ( T _ T ) ", BLANK],
            [BLANK, r" ( > _ < ) ", BLANK],
            [BLANK, r" ( T _ T ) ", BLANK],
        ],
    }
}

/// Render the pet as three lines (blank / face / blank).
pub(crate) fn pet_lines(
    kind: PetKind,
    status: ActivityStatus,
    is_streaming: bool,
    has_workspace_activity: bool,
    frame_seq: u32,
    loved: bool,
) -> Vec<Line<'static>> {
    let mood = if loved {
        Mood::Working
    } else {
        mood_for(status, is_streaming, has_workspace_activity)
    };
    let bank = frames(kind, mood);
    let frame = &bank[(frame_seq as usize) % bank.len()];
    let color = if loved {
        ratatui::style::Color::Rgb(255, 105, 180)
    } else {
        match mood {
            Mood::Idle => clr().assistant,
            Mood::Thinking => clr().accent,
            Mood::Working => clr().success,
            Mood::Error => clr().error,
        }
    };
    let style = Style::default().fg(color).add_modifier(Modifier::BOLD);
    frame
        .iter()
        .map(|s| Line::from(Span::styled((*s).to_string(), style)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_name_round_trips() {
        for &kind in PetKind::ALL {
            assert_eq!(PetKind::from_name(kind.name()), Some(kind));
        }
        assert_eq!(PetKind::from_name("CUTE"), Some(PetKind::Cute));
        assert_eq!(PetKind::from_name(" cool "), Some(PetKind::Cool));
        assert_eq!(PetKind::from_name("excited"), Some(PetKind::Hyper));
        assert_eq!(PetKind::from_name("nope"), None);
    }

    #[test]
    fn pet_renders_full_height_for_every_state() {
        for &kind in PetKind::ALL {
            for status in [
                ActivityStatus::Success,
                ActivityStatus::Running,
                ActivityStatus::Error,
            ] {
                for streaming in [false, true] {
                    for activity in [false, true] {
                        let lines = pet_lines(kind, status, streaming, activity, 0, false);
                        assert_eq!(
                            lines.len(),
                            PET_HEIGHT as usize,
                            "kind={:?} status={:?}",
                            kind,
                            status
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_mood_has_at_least_three_frames() {
        for &kind in PetKind::ALL {
            for mood in [Mood::Idle, Mood::Thinking, Mood::Working, Mood::Error] {
                let bank = frames(kind, mood);
                assert!(
                    bank.len() >= 3,
                    "{:?} {:?} should have ≥3 frames",
                    kind,
                    mood
                );
            }
        }
    }

    #[test]
    fn every_frame_row_has_uniform_width() {
        for &kind in PetKind::ALL {
            for mood in [Mood::Idle, Mood::Thinking, Mood::Working, Mood::Error] {
                for (i, frame) in frames(kind, mood).iter().enumerate() {
                    let widths: Vec<usize> = frame.iter().map(|s| s.chars().count()).collect();
                    let first = widths[0];
                    assert!(
                        widths.iter().all(|&w| w == first),
                        "{:?} {:?} frame {} has uneven widths: {:?}",
                        kind,
                        mood,
                        i,
                        widths
                    );
                }
            }
        }
    }
}
