use std::path::Path;

use chrono::{NaiveDate, NaiveTime};

use super::present::{
    day_heading, note_words, play_at, play_start, ran_text, row_detail, size_text, subtitle, tally,
};
use super::{EvidenceFile, EvidenceKind, EvidenceSize, HistoryEntry, HistoryVerdict, Record};
use crate::attempts::Attempt;
use crate::revision::Revision;
use crate::timeline::{CheckId, CheckOutcome, Millis};
use crate::timeline_close::{CloseRecord, ClosedCheck, SessionNote};

pub(super) fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

pub(super) fn needs_fixes_entry() -> HistoryEntry {
    let date = date(2026, 12, 7);
    let folder = Path::new("/home/test/Videos/keek/billing/2026-12-07");
    let stem = "billing_14-03-22_needs-fixes";
    let close = CloseRecord {
        goal: "Export PDF".into(),
        revision: Revision {
            branch: Some("feat/42-invoice-pdf".into()),
            commit: "9c0a713d".into(),
            dirty: false,
        },
        opened_at: "2026-12-07T14:03:22+01:00".parse().unwrap(),
        ended_at: "2026-12-07T14:10:10+01:00".parse().unwrap(),
        checks: vec![
            ClosedCheck {
                id: CheckId(1),
                text: "Check the invoice total".into(),
                added: false,
                outcome: Some(CheckOutcome::Failed),
                comment: Some("The total is missing".into()),
                video_ms: Some(Millis(72_000)),
                chapter_ms: None,
            },
            ClosedCheck {
                id: CheckId(2),
                text: "Check the page count".into(),
                added: false,
                outcome: Some(CheckOutcome::Skipped),
                comment: Some("No PDF was available".into()),
                video_ms: Some(Millis(83_000)),
                chapter_ms: None,
            },
            ClosedCheck {
                id: CheckId(3),
                text: "Open the export dialog".into(),
                added: false,
                outcome: Some(CheckOutcome::Passed),
                comment: None,
                video_ms: Some(Millis(60_000)),
                chapter_ms: None,
            },
        ],
        notes: vec![SessionNote::Attempt { number: Attempt(1) }],
    };
    HistoryEntry {
        project: "billing".into(),
        date,
        stem: stem.into(),
        verdict: HistoryVerdict::NeedsFixes,
        folder: folder.into(),
        evidence: vec![
            EvidenceFile {
                kind: EvidenceKind::VerificationVideo,
                path: folder.join(format!("{stem}_verification.mp4")),
                size: EvidenceSize::Bytes(18_400_000),
            },
            EvidenceFile {
                kind: EvidenceKind::RawRecording,
                path: folder.join(format!("{stem}_raw.mp4")),
                size: EvidenceSize::Bytes(20_000_000),
            },
        ],
        record: Record::Full {
            ran_ms: close.ran(),
            close: Box::new(close),
        },
        sort_key: (NaiveTime::from_hms_opt(14, 3, 22).unwrap(), 1),
    }
}

#[test]
fn day_headings_read_today_yesterday_then_the_date() {
    let today = date(2026, 12, 7);
    assert_eq!(day_heading(today, today), "Today");
    assert_eq!(day_heading(date(2026, 12, 6), today), "Yesterday");
    assert_eq!(day_heading(date(2026, 12, 5), today), "5 December");
    assert_eq!(day_heading(date(2025, 12, 30), today), "30 December 2025");
    assert_eq!(
        day_heading(date(2025, 12, 31), date(2026, 1, 1)),
        "Yesterday"
    );
}

#[test]
fn notes_read_as_the_row_shows_them() {
    let mut entry = needs_fixes_entry();
    let Record::Full { close, .. } = &mut entry.record else {
        panic!("expected a close record");
    };
    close.notes.push(SessionNote::SavedSignIns);
    assert_eq!(row_detail(&entry), "attempt 1 of 3 · saved sign-ins");
    assert_eq!(
        note_words(&SessionNote::Attempt { number: Attempt(4) }),
        "attempt 4"
    );
    assert_eq!(
        note_words(&SessionNote::StoppedFromBar),
        "stopped from the bar"
    );

    entry.record = Record::Unreadable {
        reason: "missing timeline".into(),
    };
    assert_eq!(row_detail(&entry), "Timeline unreadable");
    entry.record = Record::NamesOnly { branch: None };
    assert_eq!(row_detail(&entry), "");
}

#[test]
fn the_detail_header_matches_the_end_card() {
    let today = date(2026, 12, 7);
    let mut entry = needs_fixes_entry();
    assert_eq!(
        subtitle(&entry, today),
        "billing · Checked feat/42-invoice-pdf at 9c0a713 · Today · ran 6:48"
    );
    assert_eq!(tally(&entry), "1 failed, 1 skipped · attempt 1 of 3");
    assert_eq!(ran_text(Millis(3_723_999)), "1:02:03");

    let Record::Full { close, .. } = &mut entry.record else {
        panic!("expected a close record");
    };
    close.revision.branch = None;
    close.revision.dirty = true;
    entry.verdict = HistoryVerdict::Pass;
    assert_eq!(
        subtitle(&entry, today),
        "billing · Verified detached HEAD at 9c0a713 + uncommitted changes · Today · ran 6:48"
    );
    assert_eq!(tally(&entry), "1 passed, 1 failed, 1 skipped");
    entry.verdict = HistoryVerdict::Incomplete;
    assert_eq!(tally(&entry), "3 of 3 checked");
    entry.record = Record::NamesOnly { branch: None };
    assert_eq!(subtitle(&entry, today), "billing · Today");
    entry.record = Record::NamesOnly {
        branch: Some("fix/128-laptop-widths".into()),
    };
    assert_eq!(
        subtitle(&entry, today),
        "billing · fix/128-laptop-widths · Today"
    );
    assert_eq!(tally(&entry), "");
}

#[test]
fn sizes_read_in_whole_units() {
    assert_eq!(size_text(EvidenceSize::Bytes(512)), "512 B");
    assert_eq!(size_text(EvidenceSize::Bytes(4_096)), "4 KB");
    assert_eq!(size_text(EvidenceSize::Bytes(18_400_000)), "18 MB");
    assert_eq!(size_text(EvidenceSize::Bytes(1_200_000_000)), "1.2 GB");
    assert_eq!(size_text(EvidenceSize::Files(1)), "1 file");
    assert_eq!(size_text(EvidenceSize::Files(88)), "88 files");
}

#[test]
fn without_a_verification_video_play_at_is_hidden_and_play_video_takes_the_raw_recording() {
    let mut entry = needs_fixes_entry();
    let Record::Full { close, .. } = &entry.record else {
        panic!("expected a close record");
    };
    let check = &close.checks[0];
    assert_eq!(play_at(&entry, check).as_deref(), Some("Play at 1:12"));
    entry
        .evidence
        .retain(|file| file.kind == EvidenceKind::RawRecording);
    assert_eq!(play_at(&entry, check), None);
    let raw = entry.folder.join("billing_14-03-22_needs-fixes_raw.mp4");
    assert_eq!(entry.video(), Some(raw.as_path()));
}

#[test]
fn play_at_starts_at_the_checks_chapter() {
    let mut entry = needs_fixes_entry();
    let Record::Full { close, .. } = &mut entry.record else {
        panic!("expected a close record");
    };
    let mut check = close.checks[0].clone();
    check.chapter_ms = Some(Millis(60_000));
    assert_eq!(play_start(&entry, &check), Some(Millis(60_000)));
    assert_eq!(play_at(&entry, &check).as_deref(), Some("Play at 1:00"));
}

#[test]
fn a_check_filed_before_chapters_plays_at_its_mark() {
    let entry = needs_fixes_entry();
    let Record::Full { close, .. } = &entry.record else {
        panic!("expected a close record");
    };
    assert_eq!(play_start(&entry, &close.checks[0]), Some(Millis(72_000)));
}

#[test]
fn a_skipped_check_has_no_play_at() {
    let entry = needs_fixes_entry();
    let Record::Full { close, .. } = &entry.record else {
        panic!("expected a close record");
    };
    assert_eq!(close.checks[1].outcome, Some(CheckOutcome::Skipped));
    assert_eq!(play_start(&entry, &close.checks[1]), None);
    assert_eq!(play_at(&entry, &close.checks[1]), None);
}
