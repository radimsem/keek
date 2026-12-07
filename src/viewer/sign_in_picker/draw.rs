use super::Picker;
use crate::viewer::sign_in_picker_view::{self, FootnoteTone, PickerState, PickerView};
use gtk4::{self as gtk, glib, prelude::*};
use std::rc::Rc;

pub(super) fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    for class in classes {
        label.add_css_class(class);
    }
    label
}

pub(super) fn wrapping(text: &str, classes: &[&str]) -> gtk::Label {
    let label = label(text, classes);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    // A wrapping label otherwise asks for its whole text on one line.
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label
}

pub(super) fn spacer() -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    spacer
}

pub(super) fn row_button(role: gtk::AccessibleRole, class: &str, child: &gtk::Box) -> gtk::Button {
    let button: gtk::Button = glib::Object::builder()
        .property("accessible-role", role)
        .build();
    button.add_css_class(class);
    button.set_child(Some(child));
    button
}

impl Picker {
    pub(super) fn change(self: &Rc<Self>, change: impl FnOnce(&mut PickerState)) {
        {
            let mut state = self.state.borrow_mut();
            change(&mut state);
            state.outcome = None;
        }
        self.render();
    }

    pub(super) fn render(self: &Rc<Self>) {
        let view = sign_in_picker_view::view(&self.state.borrow(), chrono::Utc::now());
        self.draw_browsers(&view);
        self.draw_domains(&view);
        self.picked_label.set_text(&view.picked_label);
        self.list_note
            .set_text(view.list_note.as_deref().unwrap_or(""));
        self.list_note.set_visible(view.list_note.is_some());
        self.footnote.set_text(&view.footnote);
        for (tone, class) in [
            (FootnoteTone::Imported, "imported"),
            (FootnoteTone::Failed, "failed"),
        ] {
            if view.footnote_tone == tone {
                self.footnote.add_css_class(class);
            } else {
                self.footnote.remove_css_class(class);
            }
        }
        self.cancel.set_visible(!self.state.borrow().imported());
        self.cta.set_label(&view.cta);
        self.cta.set_sensitive(view.cta_enabled && !self.busy.get());
        let reason = view.cta_reason.as_deref();
        self.reason.set_text(reason.unwrap_or(""));
        if let Some(holder) = self.cta.parent() {
            holder.set_tooltip_text(reason);
        }
        match reason {
            Some(reason) => self
                .cta
                .update_property(&[gtk::accessible::Property::Description(reason)]),
            None => self
                .cta
                .reset_property(gtk::AccessibleProperty::Description),
        }
    }

    pub(super) fn draw_browsers(self: &Rc<Self>, view: &PickerView) {
        let mut shown = self.shown_browsers.borrow_mut();
        let unchanged = shown.len() == view.browsers.len()
            && shown.iter().zip(&view.browsers).all(|(old, new)| {
                (old.name, &old.profile, old.tag, &old.count)
                    == (new.name, &new.profile, new.tag, &new.count)
            });
        if !unchanged {
            while let Some(child) = self.browsers.first_child() {
                self.browsers.remove(&child);
            }
            for (index, row) in view.browsers.iter().enumerate() {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let radio = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                radio.add_css_class("picker-radio");
                radio.set_valign(gtk::Align::Center);
                let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                dot.add_css_class("picker-radio-dot");
                radio.append(&dot);
                line.append(&radio);
                line.append(&label(row.name, &["value"]));
                line.append(&label(&row.profile, &["dim"]));
                line.append(&spacer());
                if let Some(tag) = row.tag {
                    let tag = label(tag, &["picker-tag"]);
                    tag.set_valign(gtk::Align::Center);
                    line.append(&tag);
                }
                line.append(&label(&row.count, &["dim"]));
                let button = row_button(gtk::AccessibleRole::Radio, "picker-browser", &line);
                button.update_property(&[gtk::accessible::Property::Label(&format!(
                    "{} {}",
                    row.name, row.profile
                ))]);
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    if let Some(picker) = weak.upgrade() {
                        picker.change(|state| state.selected = index);
                    }
                });
                self.browsers.append(&button);
            }
        }
        let mut child = self.browsers.first_child();
        for row in &view.browsers {
            let Some(button) = child else { break };
            mark(&button, "selected", row.selected);
            checked(&button, row.selected);
            child = button.next_sibling();
        }
        shown.clone_from(&view.browsers);
    }

    pub(super) fn draw_domains(self: &Rc<Self>, view: &PickerView) {
        let mut shown = self.shown_domains.borrow_mut();
        let unchanged = shown.len() == view.rows.len()
            && shown
                .iter()
                .zip(&view.rows)
                .all(|((domain, _), row)| *domain == row.domain);
        if !unchanged {
            while let Some(child) = self.domains.first_child() {
                self.domains.remove(&child);
            }
            shown.clear();
            for row in &view.rows {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let check = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                check.add_css_class("picker-check");
                check.set_valign(gtk::Align::Center);
                check.set_halign(gtk::Align::Start);
                check.append(&tick());
                line.append(&check);
                line.append(&label(&row.host, &["picker-host"]));
                line.append(&spacer());
                line.append(&label(&row.detail, &["dim", "picker-tnum"]));
                let button = row_button(gtk::AccessibleRole::Checkbox, "picker-domain", &line);
                button.update_property(&[gtk::accessible::Property::Label(&row.host)]);
                let weak = Rc::downgrade(self);
                let domain = row.domain.clone();
                button.connect_clicked(move |_| {
                    if let Some(picker) = weak.upgrade() {
                        picker.change(|state| state.toggle(&domain));
                    }
                });
                self.domains.append(&button);
                shown.push((row.domain.clone(), button));
            }
        }
        for ((_, button), row) in shown.iter().zip(&view.rows) {
            mark(button, "picked", row.picked);
            checked(button, row.picked);
        }
    }
}
fn mark(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

fn checked(widget: &impl IsA<gtk::Accessible>, on: bool) {
    widget.update_state(&[gtk::accessible::State::Checked(if on {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
}

/// The check mark, drawn in the CSS colour so `.picked` can show it.
fn tick() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(10);
    area.set_content_height(10);
    area.add_css_class("picker-tick");
    area.set_draw_func(|area, context, _, _| {
        let color = area.color();
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            color.alpha().into(),
        );
        context.set_line_width(1.8);
        context.set_line_cap(gtk::cairo::LineCap::Round);
        context.set_line_join(gtk::cairo::LineJoin::Round);
        context.move_to(2.0, 5.2);
        context.line_to(4.2, 7.4);
        context.line_to(8.0, 3.0);
        let _ = context.stroke();
    });
    area
}
