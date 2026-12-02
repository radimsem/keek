use super::{
    checklist_view::{ChecklistOpen, Pointer, Position},
    footer_actions::FooterActions,
    footer_view::{CheckedView, FooterButton, FooterView, StateLabel, Tick},
};
use gtk4::{self as gtk, prelude::*};
use std::cell::RefCell;

pub(super) struct FooterContent {
    pub row: gtk::Box,
    state_label: gtk::Label,
    detail: gtk::Label,
    checked: gtk::Button,
    checked_column: gtk::Box,
    chevron: gtk::Image,
    checked_row: RefCell<Option<(CheckedView, gtk::Box)>>,
    elapsed_label: gtk::Label,
    elapsed: gtk::Label,
    actions: FooterActions,
}

impl FooterContent {
    pub fn new(
        view: &FooterView,
        activate: impl Fn(FooterButton) + 'static,
        pointer: impl Fn(Pointer) + 'static,
    ) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 24);
        row.set_margin_start(16);
        row.set_margin_end(16);
        row.set_valign(gtk::Align::Center);
        let identity = gtk::Box::new(gtk::Orientation::Vertical, 4);
        identity.set_size_request(100, -1);
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        heading.append(&label("➤", "cursor"));
        heading.append(&label(&view.project, "value"));
        heading.append(&label(&view.branch, "dim"));
        identity.append(&heading);
        identity.append(&label(&view.goal, "dim"));
        let (status, state_label, detail) = column("", "", 100);
        // Equal halves keep the state column's left edge still while its text changes length.
        let flexible = gtk::Box::new(gtk::Orientation::Horizontal, 24);
        flexible.set_homogeneous(true);
        flexible.set_hexpand(true);
        flexible.set_valign(gtk::Align::Center);
        flexible.append(&identity);
        flexible.append(&status);
        row.append(&flexible);
        let checked_column = gtk::Box::new(gtk::Orientation::Vertical, 4);
        checked_column.set_size_request(190, -1);
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        heading.append(&label("Checked", "dim"));
        let chevron = gtk::Image::new();
        chevron.set_pixel_size(10);
        chevron.add_css_class("dim");
        heading.append(&chevron);
        checked_column.append(&heading);
        let checked = gtk::Button::new();
        checked.add_css_class("checked-toggle");
        checked.set_focus_on_click(false);
        checked.set_valign(gtk::Align::Center);
        checked.set_child(Some(&checked_column));
        let pointer = std::rc::Rc::new(pointer);
        let click = pointer.clone();
        checked.connect_clicked(move |_| click(Pointer::Click));
        let motion = gtk::EventControllerMotion::new();
        let enter = pointer.clone();
        motion.connect_enter(move |_, x, y| enter(Pointer::Enter(Position::at(x, y))));
        let moved = pointer.clone();
        motion.connect_motion(move |_, x, y| moved(Pointer::Motion(Position::at(x, y))));
        motion.connect_leave(move |_| pointer(Pointer::Leave));
        checked.add_controller(motion);
        row.append(&checked);
        let (clock, elapsed_label, elapsed) = column("Elapsed", "0:00", 96);
        row.append(&clock);
        let actions = FooterActions::new(activate);
        row.append(&actions.container);
        Self {
            row,
            state_label,
            detail,
            checked,
            checked_column,
            chevron,
            checked_row: RefCell::new(None),
            elapsed_label,
            elapsed,
            actions,
        }
    }

    /// The Checked column's right edge, measured from the footer's left edge, once it is laid out.
    pub fn checked_right(&self, footer: &gtk::Window) -> Option<i32> {
        let bounds = self.checked.compute_bounds(footer)?;
        Some((bounds.x() + bounds.width()).round() as i32)
    }

    pub fn draw(&self, view: &FooterView, checklist: Option<ChecklistOpen>) {
        self.actions.draw(view);
        self.state_label.set_text(view.label.text());

        self.detail.set_text(&view.detail);
        self.elapsed_label.set_text(view.elapsed_label);
        self.elapsed.set_text(&view.elapsed);
        self.state_label
            .set_css_classes(&[if view.label == StateLabel::ViewOnly {
                "hint"
            } else {
                view.label.css_class().unwrap_or("dim")
            }]);
        self.state_label.add_css_class("state");
        let Some(checked) = &view.checked else {
            self.checked.set_visible(false);
            return;
        };
        self.checked.set_visible(true);
        self.checked.set_can_target(checklist.is_some());
        let open = checklist.is_some_and(ChecklistOpen::is_open);
        if open {
            self.checked.add_css_class("open");
        } else {
            self.checked.remove_css_class("open");
        }
        self.checked
            .update_property(&[gtk::accessible::Property::Label(&checked.accessible)]);
        self.checked
            .update_state(&[gtk::accessible::State::Expanded(
                checklist.is_some().then_some(open),
            )]);
        self.chevron.set_visible(checklist.is_some());
        self.chevron.set_icon_name(Some(if open {
            "pan-up-symbolic"
        } else {
            "pan-down-symbolic"
        }));
        // A rebuild destroys the widgets under the pointer, so the row waits for a change.
        let mut row = self.checked_row.borrow_mut();
        if row.as_ref().is_some_and(|(drawn, _)| drawn == checked) {
            return;
        }
        if let Some((_, old)) = row.take() {
            self.checked_column.remove(&old);
        }
        let new = checked_row(checked);
        self.checked_column.append(&new);
        *row = Some((checked.clone(), new));
    }
}

pub(super) fn checked_row(checked: &CheckedView) -> gtk::Box {
    let value = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    value.append(&label(&checked.count, "value"));
    for &kind in &checked.ticks {
        // An empty Box is exactly the CSS 10px square; a Label would be as tall as its line.
        let tick = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tick.add_css_class("tick");
        tick.add_css_class(kind.css_class());
        tick.set_valign(gtk::Align::Center);
        let mark = match kind {
            Tick::Skipped => Some(label("−", "skipped")),
            Tick::Passed | Tick::Failed | Tick::Unmarked | Tick::InProgress => None,
        };
        let Some(mark) = mark else {
            value.append(&tick);
            continue;
        };
        // The mark is drawn over the square without changing its size.
        let cell = gtk::Overlay::new();
        cell.set_child(Some(&tick));
        cell.set_valign(gtk::Align::Center);
        mark.set_halign(gtk::Align::Center);
        mark.set_valign(gtk::Align::Center);
        mark.set_can_target(false);
        cell.add_overlay(&mark);
        cell.set_measure_overlay(&mark, false);
        value.append(&cell);
    }
    if checked.overflow > 0 {
        value.append(&label(&format!("+{}", checked.overflow), "dim"));
    }
    value
}

pub(super) fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class(class);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}
fn column(title: &str, value: &str, width: i32) -> (gtk::Box, gtk::Label, gtk::Label) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.set_size_request(width, -1);
    column.set_valign(gtk::Align::Center);
    let title = label(title, "dim");
    let value = label(value, "value");
    column.append(&title);
    column.append(&value);
    (column, title, value)
}
