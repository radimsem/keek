use super::*;
use crate::{ipc::Percent, slots::Slot};
fn card(window: (i32, i32)) -> crate::slots::CardGeometry {
    crate::slots::geometry(
        Slot {
            x: 24,
            y: 50,
            width: 1712,
            height: 1300,
        },
        Some(window),
    )
}
#[test]
fn panels_are_never_wider_than_a_window_smaller_than_the_slot() {
    let geometry = card((390, 844));
    for mode in [
        verdict_view::PanelMode::Rendering(Percent(40)),
        verdict_view::PanelMode::Ended,
    ] {
        assert!(panel_width(mode, geometry) <= geometry.window.width);
    }
}
#[test]
fn panels_keep_their_own_width_in_a_window_that_fills_the_slot() {
    let geometry = card((1712, 1300));
    assert_eq!(
        panel_width(verdict_view::PanelMode::Rendering(Percent(40)), geometry),
        560
    );
    assert_eq!(panel_width(verdict_view::PanelMode::Ended, geometry), 720);
}
fn long_view() -> verdict_view::PanelView {
    let long = "The invoice total updates after a discount code is applied ".repeat(7);
    verdict_view::PanelView {
        title: "Needs fixes".into(),
        subtitle: format!("Checked {} at 1a2b3c4", "feat/".repeat(80)),
        tally: "1 failed".into(),
        tone: verdict_view::Tone::NeedsFixes,
        icon: Icon::NeedsFixes,
        mode: verdict_view::PanelMode::Ended,
        rows: vec![verdict_view::CheckRow {
            text: long,
            added: true,
            comment: Some("x".repeat(400)),
            tick: Tick::Failed,
        }],
    }
}
fn assert_fits(panel: &gtk::Box, geometry: crate::slots::CardGeometry, tallest: i32) {
    let (_, natural, _, _) = panel.measure(gtk::Orientation::Horizontal, -1);
    let natural = natural - panel.margin_start() - panel.margin_end();
    let width = panel_width(verdict_view::PanelMode::Ended, geometry);
    assert!(natural <= width, "panel is {natural}px wide");
    // A label squeezed to one char per line would make the panel thousands of px tall.
    let (_, height, _, _) = panel.measure(gtk::Orientation::Vertical, width);
    assert!(height < tallest, "panel is {height}px tall at {width}px");
}
#[test]
#[ignore = "needs a Wayland display for GTK"]
fn live_long_check_text_wraps_inside_the_panel_width() {
    gtk::init().expect("GTK starts on the developer's display");
    let geometry = card((1712, 1300));
    let (panel, _, _, _) = panel(long_view(), geometry);
    assert_fits(&panel, geometry, 600);
}
#[test]
#[ignore = "needs a Wayland display for GTK"]
fn live_an_open_failure_note_shows_at_the_foot_of_the_panel_and_wraps() {
    gtk::init().expect("GTK starts on the developer's display");
    let geometry = card((1712, 1300));
    let (panel, _, _, note) = panel(long_view(), geometry);
    let note = note.expect("an ended panel has a note row");
    let row = panel.last_child().expect("the note row ends the panel");
    assert!(!row.is_visible());
    let moved = crate::viewer::evidence_open::OpenError::VideoMoved {
        file: "invoices_12-28-05_pass_verification.mp4".into(),
        dir: "/home/dev/Videos/keek/invoices/2026-11-29".repeat(4),
    };
    note.show(Some(&moved.to_string()));
    assert!(row.is_visible());
    assert_fits(&panel, geometry, 700);
    note.show(None);
    assert!(!row.is_visible());
}
