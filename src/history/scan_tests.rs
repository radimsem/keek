use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use chrono::NaiveDate;

use crate::history::{
    EvidenceKind, EvidenceSize, HistoryVerdict, Record, ScanRange, list_json, older_start, scan,
    window_start,
};
use crate::revision::Revision;
use crate::timeline::{Millis, SessionTimeline};
use crate::timeline_close::CloseRecord;

const VERSION_1: &[u8] = br#"{"schema_version":1,"video_lead_ms":0,"events":[]}"#;

fn put(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn kind(record: &Record) -> String {
    serde_json::to_value(record).unwrap()["kind"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn closed_timeline() -> Vec<u8> {
    let mut timeline = SessionTimeline::new(Millis(0));
    timeline.record_close(CloseRecord {
        goal: "Export PDF".into(),
        revision: Revision {
            branch: Some("feat/42-invoice-pdf".into()),
            commit: "9c0a713".into(),
            dirty: false,
        },
        opened_at: "2026-12-07T14:03:22+01:00".parse().unwrap(),
        ended_at: "2026-12-07T14:10:10+01:00".parse().unwrap(),
        checks: Vec::new(),
        notes: Vec::new(),
    });
    serde_json::to_vec(&timeline).unwrap()
}

#[test]
fn json_lists_sessions_with_their_record_and_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let today = date(2026, 12, 7);
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_needs-fixes_timeline.json",
        &closed_timeline(),
    );
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_needs-fixes_verification.mp4",
        &[0; 32],
    );

    let value: serde_json::Value =
        serde_json::from_str(&list_json(root, today, Some(10)).unwrap()).unwrap();
    assert_eq!(value["version"], 1);
    let first = &value["sessions"][0];
    assert_eq!(first["verdict"], "needs_fixes");
    assert_eq!(first["record"]["kind"], "full");
    assert_eq!(first["record"]["ran_ms"], 408_000);
    assert_eq!(
        first["record"]["close"]["revision"]["branch"],
        "feat/42-invoice-pdf"
    );
    assert_eq!(first["evidence"][0]["kind"], "verification_video");
}

#[test]
fn a_missing_keek_folder_lists_no_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let today = date(2026, 12, 7);
    assert_eq!(
        list_json(&temp.path().join("absent"), today, Some(10)).unwrap(),
        r#"{"version":1,"sessions":[]}"#
    );
}

#[test]
fn sessions_list_newest_first_with_their_record_kind() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(
        root,
        "myapp/2026-12-06/myapp_18-00-00_incomplete_timeline.json",
        b"{",
    );
    put(
        root,
        "billing/2026-12-07/billing_09-00-00_pass_timeline.json",
        VERSION_1,
    );
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_needs-fixes_timeline.json",
        &closed_timeline(),
    );

    let scan = scan(root, ScanRange::Since(date(2026, 11, 8))).unwrap();
    let kinds: Vec<_> = scan
        .entries
        .iter()
        .map(|entry| kind(&entry.record))
        .collect();
    let rows: Vec<_> = scan
        .entries
        .iter()
        .zip(&kinds)
        .map(|(entry, kind)| (entry.stem.as_str(), entry.verdict, kind.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "billing_14-03-22_needs-fixes",
                HistoryVerdict::NeedsFixes,
                "full"
            ),
            ("billing_09-00-00_pass", HistoryVerdict::Pass, "names_only"),
            (
                "myapp_18-00-00_incomplete",
                HistoryVerdict::Incomplete,
                "unreadable"
            ),
        ]
    );
    assert!(matches!(
        &scan.entries[0].record,
        Record::Full {
            ran_ms: Millis(408_000),
            ..
        }
    ));
}

#[test]
fn every_filed_kind_is_found_with_its_size() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let prefix = "billing/2026-12-07/billing_09-00-00_pass";
    let raw = format!("{prefix}_raw.mp4");
    put(root, &raw, &[0; 64]);
    put(root, &format!("{prefix}_report.md"), b"Pass");
    put(root, &format!("{prefix}_timeline.json"), VERSION_1);
    put(
        root,
        &format!("{prefix}_actions/turn-00001/action.json"),
        b"{}",
    );
    put(
        root,
        &format!("{prefix}_actions/turn-00002/action.json"),
        b"{}",
    );

    let result = scan(root, ScanRange::Newest(1)).unwrap();
    let entry = &result.entries[0];
    assert_eq!(
        entry.file(EvidenceKind::RawRecording).unwrap().size,
        EvidenceSize::Bytes(64)
    );
    assert_eq!(
        entry.file(EvidenceKind::VerdictReport).unwrap().size,
        EvidenceSize::Bytes(4)
    );
    assert_eq!(
        entry.file(EvidenceKind::SessionTimeline).unwrap().size,
        EvidenceSize::Bytes(VERSION_1.len() as u64)
    );
    assert_eq!(
        entry.file(EvidenceKind::ActionLog).unwrap().size,
        EvidenceSize::Files(2)
    );
    assert_eq!(entry.file(EvidenceKind::VerificationVideo), None);
    assert_eq!(entry.video(), Some(root.join(raw).as_path()));

    let verification = format!("{prefix}_verification.mp4");
    put(root, &verification, &[0; 32]);
    let result = scan(root, ScanRange::Newest(1)).unwrap();
    let entry = &result.entries[0];
    assert_eq!(
        entry.file(EvidenceKind::VerificationVideo).unwrap().size,
        EvidenceSize::Bytes(32)
    );
    assert_eq!(entry.video(), Some(root.join(verification).as_path()));
}

#[test]
fn since_reads_only_the_window_and_says_when_older_days_exist() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(
        root,
        "billing/2026-12-07/billing_09-00-00_pass_report.md",
        b"Pass",
    );
    put(
        root,
        "billing/2026-10-01/billing_09-00-00_pass_report.md",
        b"Pass",
    );

    let since = window_start(date(2026, 12, 7));
    assert_eq!(since, date(2026, 11, 8));
    assert_eq!(older_start(since), date(2026, 10, 9));
    let scan = scan(root, ScanRange::Since(since)).unwrap();
    assert_eq!(scan.entries.len(), 1);
    assert_eq!(scan.entries[0].date, date(2026, 12, 7));
    assert!(scan.has_older);
}

#[test]
fn newest_stops_after_the_limit_across_days() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(
        root,
        "billing/2026-12-06/billing_14-00-00_pass_report.md",
        b"Pass",
    );
    put(root, "web/2026-12-06/web_19-00-00_pass_report.md", b"Pass");
    put(
        root,
        "billing/2026-12-07/billing_09-00-00_pass_report.md",
        b"Pass",
    );

    let scan = scan(root, ScanRange::Newest(2)).unwrap();
    let stems: Vec<_> = scan
        .entries
        .iter()
        .map(|entry| entry.stem.as_str())
        .collect();
    assert_eq!(stems, ["billing_09-00-00_pass", "web_19-00-00_pass"]);
}

#[test]
fn a_missing_keek_folder_is_an_empty_scan() {
    let temp = tempfile::tempdir().unwrap();
    let scan = scan(&temp.path().join("absent"), ScanRange::Newest(1)).unwrap();
    assert!(scan.entries.is_empty());
    assert!(!scan.has_older);
}

#[test]
fn stray_files_and_odd_folders_are_ignored_and_a_group_without_a_timeline_is_unreadable() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(root, "billing/old/x_report.md", b"");
    put(
        root,
        "billing/2026-12-7/billing_13-00-00_pass_report.md",
        b"",
    );
    put(root, "billing/2026-12-07/notes.txt", b"");
    put(root, "billing/2026-12-07/renamed_timeline.json", VERSION_1);
    put(
        root,
        "billing/2026-12-07/other_10-00-00_pass_timeline.json",
        VERSION_1,
    );
    put(
        root,
        "billing/2026-12-07/billing_10-00-00_pass_report.md",
        b"Pass",
    );

    let scan = scan(root, ScanRange::Since(date(2026, 11, 8))).unwrap();
    assert_eq!(scan.entries.len(), 1);
    assert!(
        matches!(&scan.entries[0].record, Record::Unreadable { reason } if reason == "the Session Timeline is missing")
    );
}

#[test]
fn a_project_with_underscores_and_a_second_session_in_the_same_second_both_list() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(
        root,
        "my_app/2026-12-07/my_app_14-03-22_pass_report.md",
        b"Pass",
    );
    put(
        root,
        "my_app/2026-12-07/my_app_14-03-22-2_needs-fixes_report.md",
        b"Needs fixes",
    );

    let scan = scan(root, ScanRange::Newest(2)).unwrap();
    let stems: Vec<_> = scan
        .entries
        .iter()
        .map(|entry| entry.stem.as_str())
        .collect();
    assert_eq!(
        stems,
        ["my_app_14-03-22-2_needs-fixes", "my_app_14-03-22_pass"]
    );
}

#[test]
fn an_unsupported_timeline_version_is_unreadable() {
    let temp = tempfile::tempdir().unwrap();
    put(
        temp.path(),
        "billing/2026-12-07/billing_09-00-00_partly-verified_timeline.json",
        br#"{"schema_version":99,"video_lead_ms":0,"events":[]}"#,
    );

    let scan = scan(temp.path(), ScanRange::Newest(1)).unwrap();
    let entry = &scan.entries[0];
    assert_eq!(entry.verdict, HistoryVerdict::PartlyVerified);
    assert!(
        matches!(&entry.record, Record::Unreadable { reason } if reason.contains("version 99"))
    );
}

#[test]
fn scanning_ignores_symlinks_at_each_evidence_level() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("keek");
    let outside = temp.path().join("outside");
    put(
        &outside,
        "web/2026-12-07/web_19-00-00_pass_timeline.json",
        VERSION_1,
    );
    put(
        &outside,
        "web/2026-12-06/billing_19-00-00_pass_timeline.json",
        VERSION_1,
    );
    let prefix = "billing/2026-12-07/billing_09-00-00_pass";
    put(
        &root,
        &format!("{prefix}_actions/turn-00001/action.json"),
        b"{}",
    );
    let timeline = outside.join("web/2026-12-07/web_19-00-00_pass_timeline.json");
    symlink(&outside, temp.path().join("linked-root")).unwrap();
    symlink(outside.join("web"), root.join("web")).unwrap();
    symlink(
        outside.join("web/2026-12-06"),
        root.join("billing/2026-12-06"),
    )
    .unwrap();
    symlink(&timeline, root.join(format!("{prefix}_timeline.json"))).unwrap();
    symlink(&timeline, root.join(format!("{prefix}_actions/link.json"))).unwrap();
    symlink(outside, root.join(format!("{prefix}_actions/link-dir"))).unwrap();

    let linked = scan(&temp.path().join("linked-root"), ScanRange::Newest(10)).unwrap();
    assert!(linked.entries.is_empty());
    let scan = scan(&root, ScanRange::Newest(10)).unwrap();
    assert_eq!(scan.entries.len(), 1);
    let entry = &scan.entries[0];
    assert_eq!(entry.evidence.len(), 1);
    assert_eq!(
        entry.file(EvidenceKind::ActionLog).unwrap().size,
        EvidenceSize::Files(1)
    );
    assert!(matches!(&entry.record, Record::Unreadable { reason } if reason.contains("missing")));
}

#[test]
fn a_folder_the_developer_cannot_read_leaves_the_other_sessions_listed() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_pass_report.md",
        b"r",
    );
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_pass_actions/turn-1/a.json",
        b"a",
    );
    put(
        root,
        "billing/2026-12-07/billing_14-03-22_pass_actions/turn-2/b.json",
        b"b",
    );
    put(
        root,
        "billing/2026-12-06/billing_09-00-00_pass_report.md",
        b"r",
    );
    put(
        root,
        "locked/2026-12-07/locked_10-00-00_pass_report.md",
        b"r",
    );
    let locked = [
        root.join("billing/2026-12-07/billing_14-03-22_pass_actions/turn-2"),
        root.join("billing/2026-12-06"),
        root.join("locked"),
    ];
    for folder in &locked {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let result = scan(root, ScanRange::Since(date(2026, 11, 1)));
    for folder in &locked {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let scan = result.unwrap();
    assert_eq!(scan.entries.len(), 1);
    let actions = scan.entries[0].file(EvidenceKind::ActionLog).unwrap();
    assert_eq!(actions.size, EvidenceSize::Files(1));
}

#[test]
fn a_session_from_before_the_close_record_takes_its_branch_from_its_report() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let reports = [
        (
            "10-00-00",
            "# Goal\n\nVerified fix/128-laptop-widths at 0dcb344\n\nAgent Session: x\n",
        ),
        (
            "10-00-01",
            "# Goal\n\nVerified feat/7-sync at 9c0a713 + uncommitted changes\n\n",
        ),
        (
            "10-00-02",
            "# Goal\n\nVerified detached HEAD at 9c0a713\n\n",
        ),
        (
            "10-00-03",
            "# Goal\n\nThe developer rewrote this line on main.\n\n",
        ),
    ];
    for (time, report) in reports {
        let stem = format!("app/2026-12-07/app_{time}_pass");
        put(root, &format!("{stem}_timeline.json"), VERSION_1);
        put(root, &format!("{stem}_report.md"), report.as_bytes());
    }

    let entries = scan(root, ScanRange::Newest(10)).unwrap().entries;

    let branches: Vec<_> = entries.iter().map(|entry| entry.record.branch()).collect();
    assert_eq!(
        branches,
        [
            None,
            None,
            Some("feat/7-sync"),
            Some("fix/128-laptop-widths")
        ]
    );
    assert_eq!(kind(&entries[0].record), "names_only");
    let value: serde_json::Value =
        serde_json::from_str(&list_json(root, date(2026, 12, 7), Some(10)).unwrap()).unwrap();
    assert_eq!(
        value["sessions"][3]["record"]["branch"],
        "fix/128-laptop-widths"
    );
    assert!(value["sessions"][0]["record"].get("branch").is_none());
}
