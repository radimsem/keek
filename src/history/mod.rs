//! History reads filed Evidence without a daemon. The file names identify each session, and
//! the Session Timeline supplies the close record and duration when available.

use std::io;
use std::path::{Path, PathBuf};

use chrono::{Days, NaiveDate, NaiveTime};
use serde::Serialize;

use crate::timeline::Millis;
use crate::timeline_close::CloseRecord;

pub mod list_state;
pub mod play;
pub mod present;
mod scan;
pub mod workspace;

#[cfg(test)]
mod list_state_tests;
#[cfg(test)]
mod play_tests;
#[cfg(test)]
mod present_tests;

pub use scan::scan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryVerdict {
    Pass,
    NeedsFixes,
    PartlyVerified,
    Incomplete,
}

impl HistoryVerdict {
    pub fn from_file_word(word: &str) -> Option<Self> {
        match word {
            "pass" => Some(Self::Pass),
            "needs-fixes" => Some(Self::NeedsFixes),
            "partly-verified" => Some(Self::PartlyVerified),
            "incomplete" => Some(Self::Incomplete),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "Pass",
            Self::NeedsFixes => "Needs fixes",
            Self::PartlyVerified => "Partly verified",
            Self::Incomplete => "Incomplete",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    VerificationVideo,
    RawRecording,
    VerdictReport,
    SessionTimeline,
    ActionLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSize {
    Bytes(u64),
    Files(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EvidenceFile {
    pub kind: EvidenceKind,
    pub path: PathBuf,
    pub size: EvidenceSize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Record {
    Full {
        close: Box<CloseRecord>,
        ran_ms: Millis,
    },
    NamesOnly {
        #[serde(skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
    },
    Unreadable {
        reason: String,
    },
}

impl Record {
    #[must_use]
    pub fn branch(&self) -> Option<&str> {
        match self {
            Self::Full { close, .. } => close.revision.branch.as_deref(),
            Self::NamesOnly { branch } => branch.as_deref(),
            Self::Unreadable { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntry {
    pub project: String,
    pub date: NaiveDate,
    pub stem: String,
    pub verdict: HistoryVerdict,
    pub folder: PathBuf,
    pub evidence: Vec<EvidenceFile>,
    pub record: Record,
    #[serde(skip)]
    sort_key: (NaiveTime, u64),
}

impl HistoryEntry {
    pub fn file(&self, kind: EvidenceKind) -> Option<&EvidenceFile> {
        self.evidence.iter().find(|file| file.kind == kind)
    }

    pub fn video(&self) -> Option<&Path> {
        self.file(EvidenceKind::VerificationVideo)
            .or_else(|| self.file(EvidenceKind::RawRecording))
            .map(|file| file.path.as_path())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanRange {
    Since(NaiveDate),
    Newest(usize),
}

#[derive(Debug, Default)]
pub struct Scan {
    pub entries: Vec<HistoryEntry>,
    /// With `Since`, an earlier dated Evidence folder exists.
    pub has_older: bool,
}

#[derive(Debug, Serialize)]
pub struct HistoryList {
    pub version: u32,
    pub sessions: Vec<HistoryEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(
        "Cannot read {path}: {source}. Check that folder's permissions, then run keek history again."
    )]
    Read { path: PathBuf, source: io::Error },
    #[error(
        "Cannot list sessions as JSON ({0}). Check the Evidence paths, then run keek history again."
    )]
    Json(#[from] serde_json::Error),
}

/// With no limit, includes the last 30 days. With a limit, includes the newest sessions from any day.
pub fn list_json(
    keek_root: &Path,
    today: NaiveDate,
    limit: Option<usize>,
) -> Result<String, HistoryError> {
    let range = limit.map_or_else(|| ScanRange::Since(window_start(today)), ScanRange::Newest);
    let list = HistoryList {
        version: 1,
        sessions: scan(keek_root, range)?.entries,
    };
    Ok(serde_json::to_string(&list)?)
}

#[must_use]
pub fn window_start(today: NaiveDate) -> NaiveDate {
    today
        .checked_sub_days(Days::new(29))
        .unwrap_or(NaiveDate::MIN)
}

#[must_use]
pub fn older_start(since: NaiveDate) -> NaiveDate {
    since
        .checked_sub_days(Days::new(30))
        .unwrap_or(NaiveDate::MIN)
}
