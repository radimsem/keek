use super::*;
use crate::ipc::{ControlState, HostShortcuts, TakeoverPhase};
use crate::sign_ins::availability::{ImportBlock, ImportEntry, ImportTarget};
use crate::sign_ins::import::ImportContext;
use crate::sign_ins::{Browser, ProjectSignIns, Repository};
use crate::timeline::Millis;

fn open_entry() -> ImportEntry {
    let project = "app".parse().unwrap();
    ImportEntry::Open(ImportTarget {
        folder: ProjectSignIns::new(std::path::Path::new("/made-up/sign-ins"), &project),
        project,
        persist: vec![crate::project::PersistPath::parse(".config/chromium").unwrap()],
        browser: Browser::Chromium,
        repository: Repository::new("https://example.test/o/app.git".into()),
        context: ImportContext::Session,
    })
}

fn info(import: Option<ImportEntry>) -> super::super::SessionInfo {
    let placement = crate::slots::geometry(
        crate::slots::Slot {
            x: 0,
            y: 0,
            width: 1000,
            height: 800,
        },
        None,
    );
    super::super::SessionInfo {
        name: "app_12-00-00".parse().unwrap(),
        project: "app".into(),
        branch: None,
        goal: "verify login".into(),
        opened: chrono::DateTime::from_timestamp(0, 0).unwrap(),
        slot: super::super::SlotId(1),
        placement,
        spot: crate::viewer::CardSpot::Focus(placement),
        monitor: "DP-1".into(),
        import,
    }
}

fn snapshot(control: ControlState) -> SessionSnapshot {
    SessionSnapshot {
        control,
        state: SessionState::Open,
        checks: vec![],
        last_action: None,
        reminded: false,
    }
}

fn render(import: Option<ImportEntry>, snapshot: &SessionSnapshot) -> FooterView {
    for_session(
        &info(import),
        snapshot,
        chrono::DateTime::from_timestamp(30, 0).unwrap(),
        Hover::Away,
        None,
    )
}

fn help_request() -> SessionSnapshot {
    snapshot(ControlState::HelpRequest {
        reason: "Signed out of claude.ai".into(),
        start_ms: Millis(1000),
    })
}

#[test]
fn a_session_with_saved_sign_ins_shows_import_sign_in_before_take_control() {
    let view = render(Some(open_entry()), &snapshot(ControlState::Verifier));
    assert_eq!(
        view.buttons,
        [FooterButton::ImportSignIn, FooterButton::TakeControl]
    );
    assert_eq!(view.import_block, None);
    assert_eq!(FooterButton::ImportSignIn.text(), "Import sign-in");
}

#[test]
fn during_a_help_request_import_sign_in_stays_beside_take_control() {
    let view = render(Some(open_entry()), &help_request());
    assert_eq!(view.label, StateLabel::NeedsYou);
    assert_eq!(
        view.buttons,
        [FooterButton::ImportSignIn, FooterButton::TakeControl]
    );
}

#[test]
fn a_takeover_keeps_import_sign_in_beside_its_own_buttons() {
    let takeover = |phase| {
        snapshot(ControlState::Takeover {
            start_ms: Millis(1000),
            shortcuts: HostShortcuts::Captured,
            phase,
        })
    };
    assert_eq!(
        render(Some(open_entry()), &takeover(TakeoverPhase::Running)).buttons,
        [
            FooterButton::ImportSignIn,
            FooterButton::StepAway,
            FooterButton::Done
        ]
    );
    let paused = TakeoverPhase::Paused {
        since_ms: Millis(20_000),
    };
    assert_eq!(
        render(Some(open_entry()), &takeover(paused)).buttons,
        [
            FooterButton::ImportSignIn,
            FooterButton::Resume,
            FooterButton::Done
        ]
    );
}

#[test]
fn a_copy_session_shows_import_disabled_with_the_reason() {
    let blocked = ImportEntry::Blocked(ImportBlock::Copy {
        project: "app".into(),
    });
    let view = render(Some(blocked), &snapshot(ControlState::Verifier));
    assert_eq!(
        view.buttons,
        [FooterButton::ImportSignIn, FooterButton::TakeControl]
    );
    assert_eq!(
        view.import_block.as_deref(),
        Some("Another session of app holds its saved sign-ins. Import there, or after it ends.")
    );
}

#[test]
fn a_project_without_the_browser_profile_names_the_path_to_add() {
    let blocked = ImportEntry::Blocked(ImportBlock::NotKept {
        path: ".config/chromium".into(),
    });
    let view = render(Some(blocked), &snapshot(ControlState::Verifier));
    assert_eq!(
        view.import_block.as_deref(),
        Some("Add .config/chromium to persist in the Project Profile to import sign-ins.")
    );
}

#[test]
fn a_session_without_persist_or_one_that_is_not_open_has_no_import_button() {
    let view = render(None, &snapshot(ControlState::Verifier));
    assert_eq!(view.buttons, [FooterButton::TakeControl]);
    assert_eq!(view.import_block, None);
    let ended = crate::viewer::verdict_view::tests::ended(crate::checklist::SessionEnd::Verdict(
        crate::checklist::Verdict::Pass,
    ))
    .state;
    for state in [SessionState::Opening, SessionState::Closing, ended] {
        let mut not_open = snapshot(ControlState::Verifier);
        not_open.state = state;
        let blocked = ImportEntry::Blocked(ImportBlock::Copy {
            project: "app".into(),
        });
        let view = render(Some(blocked), &not_open);
        assert!(!view.buttons.contains(&FooterButton::ImportSignIn));
        assert_eq!(view.import_block, None);
    }
}
