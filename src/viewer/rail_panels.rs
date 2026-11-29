use super::{
    checklist_view::{ChecklistPanel, PANEL_WIDTH},
    rail_view::{HOVER_WIDTH, HoverCheck, HoverMark, HoverSpot, LOCKED_NOTE, NoteSpot, RailHover},
    ui::surface,
};
use crate::slots::Slot;
use gtk4::{self as gtk, prelude::*};
use gtk4_layer_shell::{Edge, Layer, LayerShell};

pub(super) fn hover_surface(
    monitor: &gtk::gdk::Monitor,
    spot: HoverSpot,
    view: &RailHover,
) -> gtk::Window {
    spot_surface(monitor, spot, HOVER_WIDTH, &hover_widget(view))
}

pub(super) fn checklist_surface(
    monitor: &gtk::gdk::Monitor,
    spot: HoverSpot,
    panel: &ChecklistPanel,
) -> gtk::Window {
    spot_surface(monitor, spot, PANEL_WIDTH, &checklist_widget(panel))
}

fn spot_surface(
    monitor: &gtk::gdk::Monitor,
    spot: HoverSpot,
    width: i32,
    child: &impl IsA<gtk::Widget>,
) -> gtk::Window {
    let (x, y) = match spot {
        HoverSpot::LeftOf { x, top } => (x, top),
        HoverSpot::Above { x, bottom: _ } => (x, 0),
    };
    // Both panels open over the focused Session Window, so they stay above windows.
    let window = panel_surface(monitor, Layer::Overlay, x, y, width, child);
    if let HoverSpot::Above { bottom, .. } = spot {
        window.set_anchor(Edge::Top, false);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, monitor.geometry().height() - bottom);
    }
    window
}

pub(super) fn locked_surface(monitor: &gtk::gdk::Monitor, spot: NoteSpot) -> gtk::Window {
    let text = wrapping_label(LOCKED_NOTE);
    text.add_css_class("rail-locked-note");
    panel_surface(monitor, Layer::Bottom, spot.x, spot.top, spot.width, &text)
}

fn panel_surface(
    monitor: &gtk::gdk::Monitor,
    layer: Layer,
    x: i32,
    y: i32,
    width: i32,
    child: &impl IsA<gtk::Widget>,
) -> gtk::Window {
    let window = surface(
        monitor,
        layer,
        "keek-rail",
        Slot {
            x,
            y,
            width,
            height: -1,
        },
    );
    window.add_css_class("rail-surface");
    child.set_can_target(false);
    window.set_child(Some(child));
    window.connect_realize(|window| {
        if let Some(surface) = window.surface() {
            surface.set_input_region(Some(&gtk::cairo::Region::create()));
        }
    });
    window
}

pub(super) fn hover_widget(hover: &RailHover) -> gtk::Widget {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    panel.set_width_request(HOVER_WIDTH);
    panel.add_css_class("rail-hover");
    panel.set_can_target(false);
    panel.append(&wrapping_label(&hover.goal));
    if !hover.checks.is_empty() {
        panel.append(&check_rows(&hover.checks));
    }
    let hint = wrapping_label(hover.hint);
    hint.add_css_class("dim");
    panel.append(&hint);
    panel.upcast()
}

pub(super) fn checklist_widget(checklist: &ChecklistPanel) -> gtk::Widget {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    panel.set_width_request(PANEL_WIDTH);
    panel.add_css_class("rail-hover");
    panel.add_css_class("running-checklist");
    panel.set_can_target(false);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let title = gtk::Label::new(Some("Verification Checklist"));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.add_css_class("checklist-title");
    let count = gtk::Label::new(Some(&checklist.count));
    count.add_css_class("dim");
    heading.append(&title);
    heading.append(&count);
    panel.append(&heading);
    let goal = wrapping_label(&checklist.goal);
    goal.add_css_class("dim");
    panel.append(&goal);
    panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    panel.append(&check_rows(&checklist.checks));
    let note = wrapping_label(checklist.note);
    note.add_css_class("dim");
    note.add_css_class("checklist-note");
    panel.append(&note);
    panel.upcast()
}

fn check_rows(checks: &[HoverCheck]) -> gtk::Box {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 9);
    for check in checks {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let text = wrapping_label(&check.text);
        text.set_hexpand(true);
        let class = match check.mark {
            HoverMark::Passed => "passed",
            HoverMark::Failed => "failed",
            HoverMark::Skipped => "skipped",
            HoverMark::Unmarked => "unmarked",
            HoverMark::Checking => "checking",
        };
        let mark = gtk::Label::new(Some(if check.mark == HoverMark::Passed {
            "✓"
        } else {
            ""
        }));
        mark.add_css_class("rail-check-mark");
        mark.add_css_class(class);
        mark.set_valign(gtk::Align::Start);
        row.append(&mark);
        row.append(&text);
        if check.mark == HoverMark::Unmarked {
            text.add_css_class("dim");
        }
        if check.mark == HoverMark::Checking {
            row.add_css_class("checking-row");
            text.add_css_class("value");
            let pill = gtk::Label::new(Some("checking"));
            pill.add_css_class("rail-checking-pill");
            pill.set_valign(gtk::Align::Start);
            row.append(&pill);
        }
        rows.append(&row);
    }
    rows
}

fn wrapping_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}
