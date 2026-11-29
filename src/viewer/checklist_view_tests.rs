use super::*;
use crate::{
    checklist::Mark,
    ipc::{CheckStatus, ControlState, SessionSnapshot, SessionState},
    timeline::{CheckId, CheckOutcome, Millis},
    viewer::rail_view::{HoverCheck, HoverMark, HoverSpot},
};

const GOAL: &str = "Mark as paid asks for the code and a wrong one changes nothing";

fn check(id: u32, text: &str, outcome: Option<CheckOutcome>) -> CheckStatus {
    CheckStatus {
        id: CheckId(id),
        text: text.into(),
        added: false,
        mark: match outcome {
            Some(outcome) => Mark::Outcome {
                outcome,
                comment: String::new(),
                at: Millis(0),
            },
            None => Mark::Unmarked,
        },
    }
}

fn running() -> SessionSnapshot {
    SessionSnapshot {
        control: ControlState::Verifier,
        state: SessionState::Open,
        checks: vec![
            check(
                1,
                "Signing in lands on the invoice list",
                Some(CheckOutcome::Passed),
            ),
            check(
                2,
                "The total equals the unpaid invoices",
                Some(CheckOutcome::Passed),
            ),
            check(3, "Mark as paid asks for the code first", None),
            check(4, "A wrong code leaves the invoice unpaid", None),
        ],
        reminded: false,
        last_action: None,
    }
}

fn hover_check(text: &str, mark: HoverMark) -> HoverCheck {
    HoverCheck {
        text: text.into(),
        mark,
    }
}

#[test]
fn a_previewed_checklist_lists_every_check_with_the_one_being_checked_marked_checking() {
    let panel = for_focus(&running(), GOAL, ChecklistOpen::Previewing).unwrap();
    assert_eq!(panel.count, "2 of 4");
    assert_eq!(panel.goal, GOAL);
    assert_eq!(
        panel.checks,
        vec![
            hover_check("Signing in lands on the invoice list", HoverMark::Passed),
            hover_check("The total equals the unpaid invoices", HoverMark::Passed),
            hover_check("Mark as paid asks for the code first", HoverMark::Checking),
            hover_check(
                "A wrong code leaves the invoice unpaid",
                HoverMark::Unmarked
            ),
        ]
    );
    assert_eq!(panel.note, "Click Checked to keep it open.");
}

#[test]
fn a_pinned_checklist_says_how_to_close_it() {
    let panel = for_focus(&running(), GOAL, ChecklistOpen::Pinned).unwrap();
    assert_eq!(panel.note, "Click Checked again to close.");
}

#[test]
fn a_closed_checklist_shows_no_panel() {
    assert_eq!(for_focus(&running(), GOAL, ChecklistOpen::Closed), None);
}

#[test]
fn only_a_running_session_with_checks_shows_the_panel() {
    for state in [SessionState::Opening, SessionState::Closing] {
        let snapshot = SessionSnapshot { state, ..running() };
        assert_eq!(for_focus(&snapshot, GOAL, ChecklistOpen::Pinned), None);
    }
    let empty = SessionSnapshot {
        checks: Vec::new(),
        ..running()
    };
    assert_eq!(for_focus(&empty, GOAL, ChecklistOpen::Pinned), None);
}

#[test]
fn hovering_previews_clicking_pins_and_clicking_again_closes() {
    let mut open = ChecklistOpen::default();
    let mut seen = Vec::new();
    for pointer in [
        Pointer::Enter,
        Pointer::Click,
        Pointer::Leave,
        Pointer::Enter,
        Pointer::Click,
        Pointer::Leave,
    ] {
        open = open.after(pointer);
        seen.push(open);
    }
    assert_eq!(
        seen,
        vec![
            ChecklistOpen::Previewing,
            ChecklistOpen::Pinned,
            ChecklistOpen::Pinned,
            ChecklistOpen::Pinned,
            ChecklistOpen::Closed,
            ChecklistOpen::Closed,
        ]
    );
}

#[test]
fn leaving_a_preview_closes_it() {
    assert_eq!(
        ChecklistOpen::Previewing.after(Pointer::Leave),
        ChecklistOpen::Closed
    );
}

#[test]
fn the_panel_opens_above_the_footer_right_aligned_to_the_checked_column() {
    let footer = Slot {
        x: 24,
        y: 1340,
        width: 2822,
        height: 76,
    };
    assert_eq!(
        panel_spot(footer, 1960),
        HoverSpot::Above {
            x: 24 + 1960 - PANEL_WIDTH,
            bottom: 1330,
        }
    );
}

#[test]
fn a_checked_column_near_the_left_edge_keeps_the_panel_inside_the_footer() {
    let footer = Slot {
        x: 24,
        y: 600,
        width: 900,
        height: 76,
    };
    assert_eq!(
        panel_spot(footer, 300),
        HoverSpot::Above { x: 24, bottom: 590 }
    );
}

#[test]
fn the_checked_column_toggles_only_while_the_session_runs() {
    assert_eq!(
        toggle(&running(), ChecklistOpen::Pinned),
        Some(ChecklistOpen::Pinned)
    );
    let closing = SessionSnapshot {
        state: SessionState::Closing,
        ..running()
    };
    assert_eq!(toggle(&closing, ChecklistOpen::Pinned), None);
}
