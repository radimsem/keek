//! History labels use the filed day and the Session Timeline's elapsed time.

use std::path::Path;

use chrono::{Datelike, NaiveDate};

use super::{EvidenceKind, EvidenceSize, HistoryEntry, HistoryVerdict, Record};
use crate::timeline::{CheckOutcome, Millis};
use crate::timeline_close::{ClosedCheck, SessionNote};
use crate::viewer::footer_view::duration;

pub fn day_heading(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        return "Today".into();
    }
    if today.pred_opt() == Some(date) {
        return "Yesterday".into();
    }
    let format = if date.year() == today.year() {
        "%-d %B"
    } else {
        "%-d %B %Y"
    };
    date.format(format).to_string()
}

pub fn ran_text(ran: Millis) -> String {
    duration(ran.0 / 1_000)
}

pub fn note_words(note: &SessionNote) -> String {
    match note {
        SessionNote::Attempt { number } if number.0 <= 3 => format!("attempt {} of 3", number.0),
        SessionNote::Attempt { number } => format!("attempt {}", number.0),
        SessionNote::SavedSignIns => "saved sign-ins".into(),
        SessionNote::StoppedFromBar => "stopped from the bar".into(),
    }
}

pub fn row_detail(entry: &HistoryEntry) -> String {
    match &entry.record {
        Record::Full { close, .. } => close
            .notes
            .iter()
            .map(note_words)
            .collect::<Vec<_>>()
            .join(" · "),
        Record::NamesOnly { .. } => String::new(),
        Record::Unreadable { .. } => "Timeline unreadable".into(),
    }
}

pub fn size_text(size: EvidenceSize) -> String {
    match size {
        EvidenceSize::Bytes(bytes) if bytes >= 1_000_000_000 => {
            format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
        }
        EvidenceSize::Bytes(bytes) if bytes >= 1_000_000 => {
            format!("{} MB", bytes / 1_000_000)
        }
        EvidenceSize::Bytes(bytes) if bytes >= 1_000 => format!("{} KB", bytes / 1_000),
        EvidenceSize::Bytes(bytes) => format!("{} B", bytes.max(1)),
        EvidenceSize::Files(1) => "1 file".into(),
        EvidenceSize::Files(files) => format!("{files} files"),
    }
}

pub fn subtitle(entry: &HistoryEntry, today: NaiveDate) -> String {
    let project = &entry.project;
    let day = day_heading(entry.date, today);
    match &entry.record {
        Record::Full { close, ran_ms } => {
            let verb = match entry.verdict {
                HistoryVerdict::Pass => "Verified",
                HistoryVerdict::NeedsFixes
                | HistoryVerdict::PartlyVerified
                | HistoryVerdict::Incomplete => "Checked",
            };
            let revision = &close.revision;
            let branch = revision.branch.as_deref().unwrap_or("detached HEAD");
            let commit = revision.commit.get(..7).unwrap_or(&revision.commit);
            let dirty = if revision.dirty {
                " + uncommitted changes"
            } else {
                ""
            };
            let ran = ran_text(*ran_ms);
            format!("{project} · {verb} {branch} at {commit}{dirty} · {day} · ran {ran}")
        }
        Record::NamesOnly {
            branch: Some(branch),
        } => format!("{project} · {branch} · {day}"),
        Record::NamesOnly { branch: None } | Record::Unreadable { .. } => {
            format!("{project} · {day}")
        }
    }
}

pub fn tally(entry: &HistoryEntry) -> String {
    let close = match &entry.record {
        Record::Full { close, .. } => close,
        Record::NamesOnly { .. } | Record::Unreadable { .. } => return String::new(),
    };
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    for check in &close.checks {
        match check.outcome {
            Some(CheckOutcome::Passed) => passed += 1,
            Some(CheckOutcome::Failed) => failed += 1,
            Some(CheckOutcome::Skipped) => skipped += 1,
            None => {}
        }
    }
    if entry.verdict == HistoryVerdict::Incomplete {
        let checked = passed + failed + skipped;
        return format!("{checked} of {} checked", close.checks.len());
    }

    let mut parts = Vec::new();
    if entry.verdict != HistoryVerdict::NeedsFixes && passed > 0 {
        parts.push(format!("{passed} passed"));
    }
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    let mut text = parts.join(", ");
    if entry.verdict == HistoryVerdict::NeedsFixes
        && let Some(attempt) = close
            .notes
            .iter()
            .find(|note| matches!(note, SessionNote::Attempt { .. }))
    {
        text.push_str(" · ");
        text.push_str(&note_words(attempt));
    }
    text
}

/// The start of the Check's chapter, or its mark in a session filed before chapters.
/// Both refer to the Verification Video. A Raw Recording uses a different clock.
pub fn play_start(entry: &HistoryEntry, check: &ClosedCheck) -> Option<Millis> {
    entry.file(EvidenceKind::VerificationVideo)?;
    match check.outcome? {
        CheckOutcome::Passed | CheckOutcome::Failed => check.chapter_ms.or(check.video_ms),
        CheckOutcome::Skipped => None,
    }
}

pub fn play_at(entry: &HistoryEntry, check: &ClosedCheck) -> Option<String> {
    Some(format!("Play at {}", ran_text(play_start(entry, check)?)))
}

pub fn header_count(count: usize, days: i64) -> String {
    let sessions = if count == 1 { "session" } else { "sessions" };
    format!("{count} {sessions} · last {days} days")
}

pub fn evidence_heading(folder: &Path, home: Option<&Path>) -> String {
    let path = match home.and_then(|home| folder.strip_prefix(home).ok()) {
        Some(relative) => Path::new("~").join(relative),
        None => folder.to_owned(),
    };
    format!(
        "Evidence · {}/",
        path.to_string_lossy().trim_end_matches('/')
    )
}
