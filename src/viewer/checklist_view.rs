use super::rail_view::{HoverCheck, HoverMark, HoverSpot, hover_checks};
use crate::{
    ipc::{SessionSnapshot, SessionState},
    slots::Slot,
};

pub(super) const PANEL_WIDTH: i32 = 500;
const GAP_ABOVE_FOOTER: i32 = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChecklistOpen {
    #[default]
    Closed,
    Previewing,
    Pinned,
}

/// A pointer position on the Checked column, in whole pixels of its own coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position(pub i32, pub i32);

impl Position {
    pub fn at(x: f64, y: f64) -> Self {
        Self(x.round() as i32, y.round() as i32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Enter(Position),
    Motion(Position),
    Leave,
    Click,
}

/// The Checked toggle, and whether it trusts the pointer yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Checklist {
    open: ChecklistOpen,
    arming: Arming,
}

// Hyprland can warp the pointer back to where it last was on a workspace when that workspace is
// shown again, so a pointer left resting on Checked meets it again without anyone moving it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Arming {
    #[default]
    Armed,
    /// Holds where the pointer entered, if it has, so a motion event at that same spot doesn't count.
    AwaitingMotion(Option<Position>),
}

impl Checklist {
    #[must_use]
    pub fn after(self, pointer: Pointer) -> Self {
        match (self.arming, pointer) {
            (Arming::Armed, _) => Self {
                open: self.open.after(pointer),
                ..self
            },
            (Arming::AwaitingMotion(_), Pointer::Enter(at)) => Self {
                arming: Arming::AwaitingMotion(Some(at)),
                ..self
            },
            (Arming::AwaitingMotion(entered), Pointer::Motion(at)) if entered == Some(at) => self,
            (Arming::AwaitingMotion(_), Pointer::Motion(at)) => Self {
                open: self.open.after(Pointer::Enter(at)),
                arming: Arming::Armed,
            },
            (Arming::AwaitingMotion(_), Pointer::Leave) => Self {
                open: self.open.after(Pointer::Leave),
                arming: Arming::Armed,
            },
            (Arming::AwaitingMotion(_), Pointer::Click) => self,
        }
    }

    /// The toggle on a workspace just shown: closed, and deaf to the pointer until it moves.
    #[must_use]
    pub fn shown(self) -> Self {
        Self {
            open: ChecklistOpen::Closed,
            arming: Arming::AwaitingMotion(None),
        }
    }

    #[must_use]
    pub fn closed(self) -> Self {
        Self {
            open: ChecklistOpen::Closed,
            ..self
        }
    }

    pub fn open(self) -> ChecklistOpen {
        self.open
    }
}

impl ChecklistOpen {
    #[must_use]
    pub fn after(self, pointer: Pointer) -> Self {
        match (self, pointer) {
            (Self::Closed | Self::Previewing, Pointer::Enter(_)) => Self::Previewing,
            (Self::Closed | Self::Previewing, Pointer::Leave) | (Self::Pinned, Pointer::Click) => {
                Self::Closed
            }
            (Self::Closed | Self::Previewing, Pointer::Click)
            | (Self::Pinned, Pointer::Enter(_) | Pointer::Leave) => Self::Pinned,
            (open, Pointer::Motion(_)) => open,
        }
    }

    pub fn is_open(self) -> bool {
        match self {
            Self::Closed => false,
            Self::Previewing | Self::Pinned => true,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ChecklistPanel {
    pub count: String,
    pub goal: String,
    pub checks: Vec<HoverCheck>,
    pub note: &'static str,
}

/// The Checked column's state, or `None` while it is no toggle because the session isn't running.
pub fn toggle(snapshot: &SessionSnapshot, open: ChecklistOpen) -> Option<ChecklistOpen> {
    (snapshot.state == SessionState::Open).then_some(open)
}

pub fn for_focus(
    snapshot: &SessionSnapshot,
    goal: &str,
    open: ChecklistOpen,
) -> Option<ChecklistPanel> {
    let note = match toggle(snapshot, open)? {
        ChecklistOpen::Closed => return None,
        ChecklistOpen::Previewing => "Click Checked to keep it open.",
        ChecklistOpen::Pinned => "Click Checked again to close.",
    };
    if snapshot.checks.is_empty() {
        return None;
    }
    let checks = hover_checks(snapshot);
    let marked = checks
        .iter()
        .filter(|check| match check.mark {
            HoverMark::Passed | HoverMark::Failed | HoverMark::Skipped => true,
            HoverMark::Unmarked | HoverMark::Checking => false,
        })
        .count();
    Some(ChecklistPanel {
        count: format!("{marked} of {}", checks.len()),
        goal: goal.into(),
        checks,
        note,
    })
}

/// `column_right` is the Checked column's right edge, measured from the footer's left edge.
pub fn panel_spot(footer: Slot, column_right: i32) -> HoverSpot {
    HoverSpot::Above {
        x: footer.x + (column_right - PANEL_WIDTH).max(0),
        bottom: footer.y - GAP_ABOVE_FOOTER,
    }
}

#[cfg(test)]
#[path = "checklist_view_tests.rs"]
mod tests;
