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
        added_note: None,
        note: None,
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
#[test]
fn a_path_keeps_its_leading_slash_with_its_first_segment() {
    let text =
        "Couldn't open the folder: /home/dev/x no longer exists. Look for it under /home/dev.";
    let heads: Vec<&str> = path_heads(text)
        .into_iter()
        .map(|head| &text[head])
        .collect();
    assert_eq!(heads, ["/h", "/h"]);
    assert!(
        path_heads("Couldn't open the video: Operation not supported. Try Open folder.").is_empty()
    );
}
#[test]
#[ignore = "needs a Wayland display for GTK"]
fn live_a_note_never_strands_a_paths_leading_slash_at_a_line_end() {
    use crate::viewer::evidence_open::OpenError;
    gtk::init().expect("GTK starts on the developer's display");
    crate::viewer::style::install_style();
    let (panel, _, _, note) = panel(long_view(), card((1712, 1300)));
    let note = note.expect("an ended panel has a note row");
    let label = panel
        .last_child()
        .and_then(|row| row.last_child())
        .and_downcast::<gtk::Label>()
        .expect("the note row ends in its label");
    let dir = "/home/dev/Videos/keek/invoices/2026-11-29";
    let notes = [
        OpenError::VideoMoved {
            file: "invoices_12-57-17_pass_verification.mp4".into(),
            dir: dir.into(),
        },
        OpenError::FolderMoved {
            path: dir.into(),
            parent: "/home/dev/Videos/keek/invoices".into(),
        },
        OpenError::NoFileManager { path: dir.into() },
        OpenError::FolderLaunch {
            reason: "Operation not supported".into(),
            path: dir.into(),
        },
    ];
    let mut stranded = Vec::new();
    for error in notes {
        note.show(Some(&error.to_string()));
        // The panel is 720px at most; every narrower width moves the breaks.
        for width in (240..=720).step_by(2) {
            let (_, height, _, _) = label.measure(gtk::Orientation::Vertical, width);
            label.allocate(width, height, -1, None);
            let layout = label.layout();
            let text = layout.text();
            for line in layout.lines_readonly() {
                let start = line.start_index() as usize;
                let shown = text[start..start + line.length() as usize].trim_end();
                if shown.ends_with(" /") || shown == "/" {
                    stranded.push(format!("{width}px: {shown}"));
                }
            }
        }
    }
    assert!(
        stranded.is_empty(),
        "a line ends in a path's leading slash: {stranded:#?}"
    );
}
