use super::*;
use crate::sign_ins::host::HostProfile;
use crate::sign_ins::{Browser, Domain, cookie::DomainSummary};
use chrono::{DateTime, TimeDelta, Utc};
use std::path::PathBuf;

fn now() -> DateTime<Utc> {
    "2026-12-07T12:00:00Z".parse().unwrap()
}

fn profile(browser: Browser, name: &str, default: bool) -> HostProfile {
    HostProfile {
        browser,
        name: name.into(),
        folder: PathBuf::from("/made-up/profile"),
        default,
    }
}

fn summary(domain: &str, cookies: usize, days_ago: i64) -> DomainSummary {
    DomainSummary {
        domain: Domain::from_host(domain),
        cookies,
        last_used: now() - TimeDelta::days(days_ago),
    }
}

fn domains() -> Vec<DomainSummary> {
    vec![
        summary("anthropic.com", 6, 0),
        summary("claude.ai", 14, 0),
        summary("console.anthropic.com", 1, 2),
    ]
}

fn state(context: ImportContext) -> PickerState {
    let mut state = PickerState::new(
        "claude-desktop".into(),
        context,
        vec![
            profile(Browser::Chromium, "Default", true),
            profile(Browser::Firefox, "default-release", false),
        ],
    );
    state.lists[0] = ProfileList::Loaded(domains());
    state.lists[1] = ProfileList::Loaded(vec![summary("github.com", 31, 2)]);
    state
}

fn pick(state: &mut PickerState, domain: &str) {
    state.toggle(&Domain::from_host(domain));
}

#[test]
fn nothing_is_picked_when_the_picker_opens() {
    let view = view(&state(ImportContext::Session), now());
    assert_eq!(view.title, "Import sign-in");
    assert_eq!(view.subtitle, "claude-desktop");
    assert_eq!(view.picked_label, "0 of 3 picked");
    assert!(view.rows.iter().all(|row| !row.picked));
    assert_eq!(view.cta, "Import 0 domains");
    assert!(!view.cta_enabled);
    assert_eq!(view.cta_reason, None);
    assert_eq!(
        view.description,
        "Copies cookies for the domains you pick into this Project's saved sign-ins. This session and later ones start signed in."
    );
    assert_eq!(
        view.footnote,
        "Only picked domains are copied, into a folder only you can read. keek deletes saved sign-ins that go unused for 30 days. The Verification Video may show the signed-in account."
    );
}

#[test]
fn the_omarchy_default_browser_is_selected_first_and_tagged() {
    let view = view(&state(ImportContext::Session), now());
    let first = &view.browsers[0];
    assert_eq!(
        (first.name, first.profile.as_str(), first.count.as_str()),
        ("Chromium", "Default", "3 domains")
    );
    assert!(first.selected);
    assert_eq!(first.tag, Some("Omarchy default"));
    let second = &view.browsers[1];
    assert_eq!(
        (
            second.name,
            second.count.as_str(),
            second.tag,
            second.selected
        ),
        ("Firefox", "1 domain", None, false)
    );
}

#[test]
fn a_profile_still_loading_has_no_count_and_says_so_in_the_list() {
    let mut state = state(ImportContext::Session);
    state.lists[1] = ProfileList::Loading;
    state.selected = 1;
    let view = view(&state, now());
    assert_eq!(view.browsers[1].count, "");
    assert!(view.rows.is_empty());
    assert_eq!(view.list_note.as_deref(), Some("Reading the cookie store."));
    state.lists[1] = ProfileList::Failed("keek can't copy the cookie store.".into());
    let view = view_of(&state);
    assert_eq!(view.browsers[1].count, "");
    assert_eq!(
        view.list_note.as_deref(),
        Some("keek can't copy the cookie store.")
    );
}

fn view_of(state: &PickerState) -> PickerView {
    view(state, now())
}

#[test]
fn the_import_button_counts_picked_domains() {
    let mut state = state(ImportContext::Session);
    pick(&mut state, "claude.ai");
    let view = view_of(&state);
    assert_eq!(view.cta, "Import 1 domain");
    assert!(view.cta_enabled);
    assert_eq!(view.picked_label, "1 of 3 picked");
    pick(&mut state, "anthropic.com");
    assert_eq!(view_of(&state).cta, "Import 2 domains");
    pick(&mut state, "claude.ai");
    assert_eq!(view_of(&state).cta, "Import 1 domain");
}

#[test]
fn the_filter_keeps_domains_containing_its_text_and_keeps_hidden_picks() {
    let mut state = state(ImportContext::Session);
    pick(&mut state, "claude.ai");
    state.filter = "ANTHROPIC".into();
    let view = view_of(&state);
    let hosts: Vec<&str> = view.rows.iter().map(|row| row.host.as_str()).collect();
    assert_eq!(hosts, ["anthropic.com", "console.anthropic.com"]);
    assert_eq!(view.picked_label, "1 of 3 picked");
    assert_eq!(view.cta, "Import 1 domain");
}

#[test]
fn picks_count_only_for_the_selected_browser() {
    let mut state = state(ImportContext::Session);
    pick(&mut state, "claude.ai");
    state.selected = 1;
    let view = view_of(&state);
    assert_eq!(view.picked_label, "0 of 1 picked");
    assert!(!view.cta_enabled);
    assert_eq!(state.picked_here(), BTreeSet::new());
}

#[test]
fn a_running_sandbox_browser_disables_import_with_the_reason() {
    let mut state = state(ImportContext::Session);
    pick(&mut state, "claude.ai");
    let reason = "Close Chromium in this session to import. Take control to close it.";
    state.blocked = Some(reason.into());
    let view = view_of(&state);
    assert!(!view.cta_enabled);
    assert_eq!(view.cta_reason.as_deref(), Some(reason));
}

#[test]
fn a_row_reads_its_cookie_count_and_last_use() {
    let view = view_of(&state(ImportContext::Session));
    let details: Vec<(&str, &str)> = view
        .rows
        .iter()
        .map(|row| (row.host.as_str(), row.detail.as_str()))
        .collect();
    assert_eq!(
        details,
        [
            ("anthropic.com", "6 cookies · used today"),
            ("claude.ai", "14 cookies · used today"),
            ("console.anthropic.com", "1 cookie · used 2 days ago"),
        ]
    );
}

#[test]
fn outside_a_session_the_description_names_the_next_session() {
    assert_eq!(
        view_of(&state(ImportContext::Cli)).description,
        "Copies cookies for the domains you pick into this Project's saved sign-ins. Its next session starts signed in."
    );
}

#[test]
fn a_finished_import_replaces_the_footnote_and_offers_close() {
    let mut state = state(ImportContext::Session);
    pick(&mut state, "claude.ai");
    state.outcome = Some(Ok(imported_words(&Imported {
        cookies: 14,
        domains: state.picked_here(),
    })));
    let view = view_of(&state);
    assert_eq!(view.footnote, "Imported 14 cookies for claude.ai.");
    assert_eq!(view.footnote_tone, FootnoteTone::Imported);
    assert_eq!(view.cta, "Close");
    assert!(view.cta_enabled);

    state.outcome = Some(Err("keek can't read Chromium Safe Storage.".into()));
    let view = view_of(&state);
    assert_eq!(view.footnote, "keek can't read Chromium Safe Storage.");
    assert_eq!(view.footnote_tone, FootnoteTone::Failed);
    assert_eq!(view.cta, "Import 1 domain");
}

#[test]
fn without_any_host_profile_the_list_says_where_cookies_come_from() {
    let state = PickerState::new("app".into(), ImportContext::Session, vec![]);
    let view = view_of(&state);
    assert!(view.browsers.is_empty());
    assert_eq!(view.picked_label, "0 of 0 picked");
    assert_eq!(
        view.list_note.as_deref(),
        Some(
            "keek found no browser profile with cookies on this computer. Sign in to a site in Chromium, Chrome, Brave, Edge, or Firefox, then open Import sign-in again."
        )
    );
}
