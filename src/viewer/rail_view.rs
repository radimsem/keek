use super::SessionInfo;
use super::footer_view::{CheckedView, Hover, StateLabel, Tick, check_ticks, for_session};
use crate::ipc::{ControlState, SessionSnapshot, SessionState};
use crate::slots::{RailShape, Slot};
use chrono::{DateTime, Utc};

pub const LOCKED_NOTE: &str = "Other sessions unlock when you press Done.";
pub(super) const HOVER_WIDTH: i32 = 440;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverSpot {
    LeftOf { x: i32, top: i32 },
    Above { x: i32, bottom: i32 },
}

pub fn hover_spot(card: Slot, shape: RailShape) -> HoverSpot {
    match shape {
        RailShape::Column => HoverSpot::LeftOf {
            x: card.x - HOVER_WIDTH - 12,
            top: card.y,
        },
        RailShape::Row => HoverSpot::Above {
            x: card.x,
            bottom: card.y - 12,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteSpot {
    pub x: i32,
    pub top: i32,
    pub width: i32,
}

pub fn locked_note_spot(rail: &[Slot], shape: RailShape) -> Option<NoteSpot> {
    let first = *rail.first()?;
    match shape {
        RailShape::Column => {
            let bottom = rail.iter().map(|card| card.y + card.height).max()?;
            Some(NoteSpot {
                x: first.x,
                top: bottom + 16,
                width: first.width,
            })
        }
        RailShape::Row => {
            let left = rail.iter().map(|card| card.x).min()?;
            let right = rail.iter().map(|card| card.x + card.width).max()?;
            Some(NoteSpot {
                x: left + 8,
                top: first.y + 8,
                width: right - left - 16,
            })
        }
    }
}

pub struct RailCardView {
    pub project: String,
    pub branch: String,
    pub elapsed: String,
    pub needs_you: Option<String>,
    pub line: String,
    pub verdict: Option<StateLabel>,
    pub checked: Option<CheckedView>,
    pub keys: Option<[String; 4]>,
    pub still: Option<String>,
    pub accessible: String,
    pub locked: bool,
    pub hover: RailHover,
}

#[derive(PartialEq, Eq)]
pub struct RailHover {
    pub goal: String,
    pub checks: Vec<HoverCheck>,
    pub hint: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverCheck {
    pub text: String,
    pub mark: HoverMark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverMark {
    Passed,
    Failed,
    Skipped,
    Unmarked,
    Checking,
}

const SHORTCUTS: usize = 4;
// Hyprland's modmask bits: Super 64, Ctrl 4, Alt 8.
const SUPER_CTRL_ALT: u64 = 76;

/// The Super+Ctrl+Alt+1 to Super+Ctrl+Alt+4 binds the developer has added; keek ships none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShowKeys([bool; SHORTCUTS]);

impl ShowKeys {
    pub fn from_binds(binds: &serde_json::Value) -> Self {
        Self(std::array::from_fn(|index| {
            crate::hypr::has_number_bind(binds, SUPER_CTRL_ALT, index + 1)
        }))
    }

    fn keys(self, slot: super::SlotId) -> Option<[String; 4]> {
        self.0.get(slot.0).copied()?.then(|| {
            [
                "Super".into(),
                "Ctrl".into(),
                "Alt".into(),
                (slot.0 + 1).to_string(),
            ]
        })
    }
}

pub fn rail_locked<'a>(snapshots: impl IntoIterator<Item = &'a SessionSnapshot>) -> bool {
    snapshots.into_iter().any(|snapshot| {
        snapshot.state == SessionState::Open
            && matches!(snapshot.control, ControlState::Takeover { .. })
    })
}

pub fn for_rail(
    info: &SessionInfo,
    snapshot: &SessionSnapshot,
    now: DateTime<Utc>,
    still_taken: Option<DateTime<Utc>>,
    locked: bool,
    show_keys: ShowKeys,
) -> RailCardView {
    let footer = for_session(info, snapshot, now, Hover::Away, None);
    let verdict = matches!(snapshot.state, SessionState::Ended(_)).then_some(footer.label);
    let needs_you = match &snapshot.control {
        ControlState::HelpRequest { reason, .. } if footer.label == StateLabel::NeedsYou => {
            Some(reason.clone())
        }
        ControlState::HelpRequest { .. }
        | ControlState::Verifier
        | ControlState::Takeover { .. }
        | ControlState::HandBack { .. } => None,
    };
    let still = still_taken.filter(|_| verdict.is_none()).map(|taken| {
        let seconds = (now - taken).num_seconds().max(0);
        if seconds < 60 {
            format!("Still · {seconds} s ago")
        } else {
            format!("Still · {} min ago", seconds / 60)
        }
    });
    RailCardView {
        accessible: format!("Show {}", footer.project),
        project: footer.project,
        branch: footer.branch,
        elapsed: footer.elapsed,
        needs_you,
        line: verdict.map_or(footer.detail, |label| label.text().into()),
        verdict,
        checked: footer.checked,
        keys: show_keys.keys(info.slot),
        still,
        locked,
        hover: RailHover {
            goal: footer.goal,
            checks: hover_checks(snapshot),
            hint: "Click to show this session.",
        },
    }
}

pub(super) fn hover_checks(snapshot: &SessionSnapshot) -> Vec<HoverCheck> {
    snapshot
        .checks
        .iter()
        .zip(check_ticks(snapshot))
        .map(|(check, tick)| HoverCheck {
            text: check.text.clone(),
            mark: match tick {
                Tick::Passed => HoverMark::Passed,
                Tick::Failed => HoverMark::Failed,
                Tick::Skipped => HoverMark::Skipped,
                Tick::Unmarked => HoverMark::Unmarked,
                Tick::InProgress => HoverMark::Checking,
            },
        })
        .collect()
}

#[cfg(test)]
#[path = "rail_view_tests.rs"]
mod tests;
