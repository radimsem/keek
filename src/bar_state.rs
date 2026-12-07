use crate::{
    checklist::{Mark, SessionEnd, Verdict},
    ipc::{ControlState, SessionSnapshot, SessionState, TakeoverPhase, WaitId},
    session_folder::SessionName,
    timeline::CheckOutcome,
    viewer::{
        SessionInfo, WaitingInfo,
        footer_view::{SessionColour, action_words},
        rail_view::{ShowKeys, for_rail},
    },
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub const BAR_STATE_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum BarStateError {
    #[error(
        "The bar state could not be written to {}: {source}. Check that $XDG_RUNTIME_DIR/keek is writable.",
        path.display()
    )]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "The bar state at {} could not be removed: {source}. Check that $XDG_RUNTIME_DIR/keek is writable.",
        path.display()
    )]
    Remove {
        path: PathBuf,
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BarState {
    pub version: u32,
    pub sessions: Vec<BarSession>,
    pub waiting: Vec<BarWaiting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BarWaiting {
    pub id: WaitId,
    pub project: String,
    pub branch: Option<String>,
    pub waiting_since: DateTime<Utc>,
}

pub(crate) fn bar_waiting(info: &WaitingInfo) -> BarWaiting {
    BarWaiting {
        id: info.id,
        project: info.project.clone(),
        branch: info.branch.clone(),
        waiting_since: info.since,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BarSession {
    pub n: usize,
    pub id: SessionName,
    pub project: String,
    pub branch: Option<String>,
    pub color: &'static str,
    pub opened_at: DateTime<Utc>,
    pub state: BarSessionState,
    pub verdict: Option<BarVerdict>,
    pub detail: String,
    pub checks: String,
    pub in_focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BarSessionState {
    Opening,
    Working,
    NeedsYou,
    Takeover,
    TakeoverPaused,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BarVerdict {
    Pass,
    NeedsFixes,
    PartlyVerified,
    Incomplete,
}

pub fn bar_session(
    info: &SessionInfo,
    snapshot: &SessionSnapshot,
    in_focus: bool,
    now: DateTime<Utc>,
) -> BarSession {
    let (state, verdict) = match &snapshot.state {
        SessionState::Ended(ended) => (BarSessionState::Ended, Some(verdict(&ended.end))),
        SessionState::Opening => (BarSessionState::Opening, None),
        SessionState::Open | SessionState::Closing | SessionState::Rendering { .. } => {
            (control_state(&snapshot.control), None)
        }
    };
    // bar.json is rewritten only on events, so `detail` carries no age that would go stale.
    let rail_line = || for_rail(info, snapshot, now, None, false, ShowKeys::default()).line;
    let open = snapshot.state == SessionState::Open;
    let detail = match (&snapshot.control, state) {
        (ControlState::HelpRequest { reason, .. }, BarSessionState::NeedsYou) => reason.clone(),
        (
            ControlState::Takeover { .. },
            BarSessionState::Takeover | BarSessionState::TakeoverPaused,
        ) => String::new(),
        (ControlState::Verifier, BarSessionState::Working) => match &snapshot.last_action {
            Some(action) if open && !snapshot.reminded => action_words(&action.tool).into(),
            Some(_) | None => rail_line(),
        },
        (ControlState::HandBack { end_ms, .. }, BarSessionState::Working) => {
            match &snapshot.last_action {
                Some(action) if open && action.time_ms > *end_ms => {
                    action_words(&action.tool).into()
                }
                Some(_) | None => rail_line(),
            }
        }
        (
            ControlState::HelpRequest { .. }
            | ControlState::Verifier
            | ControlState::Takeover { .. }
            | ControlState::HandBack { .. },
            BarSessionState::Opening
            | BarSessionState::Working
            | BarSessionState::NeedsYou
            | BarSessionState::Takeover
            | BarSessionState::TakeoverPaused
            | BarSessionState::Ended,
        ) => rail_line(),
    };
    BarSession {
        n: info.slot.0 + 1,
        id: info.name.clone(),
        project: info.project.clone(),
        branch: info.branch.clone(),
        color: SessionColour::for_slot(info.slot).color(),
        opened_at: info.opened,
        state,
        verdict,
        detail,
        checks: snapshot
            .checks
            .iter()
            .map(|check| letter(&check.mark))
            .collect(),
        in_focus,
    }
}

fn control_state(control: &ControlState) -> BarSessionState {
    match control {
        ControlState::HelpRequest { .. } => BarSessionState::NeedsYou,
        ControlState::Takeover {
            phase: TakeoverPhase::Paused { .. },
            ..
        } => BarSessionState::TakeoverPaused,
        ControlState::Takeover {
            phase: TakeoverPhase::Running,
            ..
        } => BarSessionState::Takeover,
        ControlState::Verifier | ControlState::HandBack { .. } => BarSessionState::Working,
    }
}

fn verdict(end: &SessionEnd) -> BarVerdict {
    match end {
        SessionEnd::Verdict(Verdict::Pass) => BarVerdict::Pass,
        SessionEnd::Verdict(Verdict::NeedsFixes) => BarVerdict::NeedsFixes,
        SessionEnd::Verdict(Verdict::PartlyVerified) => BarVerdict::PartlyVerified,
        SessionEnd::Incomplete(_) => BarVerdict::Incomplete,
    }
}

fn letter(mark: &Mark) -> char {
    match mark {
        Mark::Unmarked => '-',
        Mark::Outcome { outcome, .. } => match outcome {
            CheckOutcome::Passed => 'p',
            CheckOutcome::Failed => 'f',
            CheckOutcome::Skipped => 's',
        },
    }
}

pub fn write(path: &Path, state: &BarState) -> Result<(), BarStateError> {
    let fail = |source| BarStateError::Write {
        path: path.to_owned(),
        source,
    };
    let bytes = serde_json::to_vec(state).map_err(|e| fail(e.into()))?;
    let temporary = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(fail)?;
    file.write_all(&bytes).map_err(fail)?;
    std::fs::rename(&temporary, path).map_err(fail)
}

pub fn remove(path: &Path) -> Result<(), BarStateError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BarStateError::Remove {
            path: path.to_owned(),
            source: e,
        }),
    }
}

#[cfg(test)]
#[path = "bar_state_tests.rs"]
mod tests;
