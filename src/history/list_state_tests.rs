use chrono::NaiveDate;

use super::list_state::{ListState, VerdictFilter};
use super::present_tests::{date, needs_fixes_entry};
use super::{HistoryEntry, HistoryVerdict, Record, Scan};

fn names_only(project: &str, date: NaiveDate, verdict: HistoryVerdict) -> HistoryEntry {
    HistoryEntry {
        project: project.into(),
        date,
        verdict,
        record: Record::NamesOnly { branch: None },
        ..needs_fixes_entry()
    }
}

fn today_scan() -> Scan {
    let today = date(2026, 12, 7);
    let yesterday = date(2026, 12, 6);
    let mut billing = needs_fixes_entry();
    let Record::Full { close, .. } = &mut billing.record else {
        panic!("expected a close record");
    };
    close.revision.branch = Some("fix/63-export".into());
    let mut web = names_only("web", yesterday, HistoryVerdict::NeedsFixes);
    web.record = Record::NamesOnly {
        branch: Some("feat/90-web-search".into()),
    };
    Scan {
        entries: vec![
            billing,
            names_only("portal", today, HistoryVerdict::Pass),
            web,
            names_only("reports", yesterday, HistoryVerdict::Pass),
        ],
        has_older: true,
    }
}

fn rows(state: &ListState) -> Vec<usize> {
    state
        .groups()
        .into_iter()
        .flat_map(|group| group.rows)
        .collect()
}

#[test]
fn search_matches_project_branch_and_check_text_ignoring_case() {
    let mut state = ListState::new(today_scan(), date(2026, 12, 7));
    for (query, expected) in [
        ("PORTAL", &[1][..]),
        ("  INVOICE  ", &[0][..]),
        ("FIX/63", &[0][..]),
        ("feat/90", &[2][..]),
        ("  ", &[0, 1, 2, 3][..]),
    ] {
        state.set_query(query);
        assert_eq!(rows(&state), expected);
    }
}

#[test]
fn a_verdict_chip_shows_only_that_verdict_and_keeps_day_groups() {
    let mut state = ListState::new(today_scan(), date(2026, 12, 7));
    state.set_filter(VerdictFilter::Only(HistoryVerdict::Pass));
    let groups: Vec<_> = state
        .groups()
        .into_iter()
        .map(|group| (group.heading, group.rows))
        .collect();
    assert_eq!(
        groups,
        [("Today".into(), vec![1]), ("Yesterday".into(), vec![3])]
    );
}

#[test]
fn hiding_the_selected_session_selects_the_first_visible_one() {
    let mut state = ListState::new(today_scan(), date(2026, 12, 7));
    assert_eq!(state.selected().unwrap().project, "billing");
    state.select(1);
    assert_eq!(state.selected().unwrap().project, "portal");
    state.set_filter(VerdictFilter::Only(HistoryVerdict::NeedsFixes));
    assert_eq!(state.selected().unwrap().project, "billing");
    state.set_query("web");
    assert_eq!(state.selected().unwrap().project, "web");
    state.set_query("portal");
    assert!(state.selected().is_none());
}

#[test]
fn show_older_appends_the_next_30_days() {
    let mut state = ListState::new(today_scan(), date(2026, 12, 7));
    assert_eq!(state.since(), date(2026, 11, 8));
    assert!(state.has_older());
    state.select(1);
    let mut older = today_scan();
    older
        .entries
        .push(names_only("older", date(2026, 11, 7), HistoryVerdict::Pass));
    older.has_older = false;
    state.add_older(older);
    assert_eq!(state.since(), date(2026, 10, 9));
    assert!(!state.has_older());
    assert_eq!(rows(&state), [0, 1, 2, 3, 4]);
    assert_eq!(state.selected().unwrap().project, "portal");
    state.select(4);
    assert_eq!(state.selected().unwrap().project, "older");
}
