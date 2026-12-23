use super::footer_view::{FooterButton, FooterView, Shortcut, StateLabel};
use gtk4::{self as gtk, prelude::*};
use std::{cell::RefCell, rc::Rc};

/// A shown button, its shortcut, and why it is disabled.
type Shown = (FooterButton, Option<Shortcut>, Option<String>);

pub(super) struct FooterActions {
    pub container: gtk::CenterBox,
    row: gtk::Box,
    shown: RefCell<Vec<Shown>>,
    activate: Rc<dyn Fn(FooterButton)>,
}

impl FooterActions {
    pub fn new(activate: impl Fn(FooterButton) + 'static) -> Self {
        let container = gtk::CenterBox::new();
        container.set_size_request(400, -1);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.add_css_class("footer-actions");
        container.set_end_widget(Some(&row));
        Self {
            container,
            row,
            shown: RefCell::new(Vec::new()),
            activate: Rc::new(activate),
        }
    }

    pub fn draw(&self, view: &FooterView) {
        if view.label == StateLabel::ViewOnly {
            self.row.add_css_class("hinted");
        } else {
            self.row.remove_css_class("hinted");
        }
        let actions = view.buttons.iter().map(|&kind| {
            let shortcut = view
                .shortcuts
                .iter()
                .find_map(|&(button, shortcut)| (button == kind).then_some(shortcut));
            let block = match kind {
                FooterButton::ImportSignIn => view.import_block.clone(),
                FooterButton::TakeControl
                | FooterButton::StepAway
                | FooterButton::Resume
                | FooterButton::Done
                | FooterButton::OpenVideo
                | FooterButton::OpenFolder
                | FooterButton::Dismiss => None,
            };
            (kind, shortcut, block)
        });
        let mut shown = self.shown.borrow_mut();
        if shown.iter().cloned().eq(actions.clone()) {
            return;
        }
        while let Some(child) = self.row.first_child() {
            self.row.remove(&child);
        }
        shown.clear();
        for (kind, shortcut, block) in actions {
            if let Some(shortcut) = shortcut {
                self.row.append(&keycaps(shortcut.keys()));
            }
            let button = if kind == FooterButton::Dismiss {
                let button = gtk::Button::new();
                button.set_child(Some(&close_cross()));
                button.set_size_request(32, 32);
                button.set_valign(gtk::Align::Center);
                button
            } else {
                let button = gtk::Button::with_label(kind.text());
                button.set_size_request(-1, 40);
                button
            };
            match kind {
                FooterButton::TakeControl => button.add_css_class("take-control"),
                FooterButton::Done => button.add_css_class("done"),
                FooterButton::ImportSignIn
                | FooterButton::StepAway
                | FooterButton::OpenVideo
                | FooterButton::OpenFolder => {
                    button.add_css_class("secondary");
                }
                FooterButton::Dismiss => button.add_css_class("dismiss"),
                FooterButton::Resume => {}
            }
            button.update_property(&[gtk::accessible::Property::Label(kind.text())]);
            let activate = self.activate.clone();
            button.connect_clicked(move |_| activate(kind));
            match &block {
                // An insensitive button shows no tooltip, so a box around it carries the reason.
                Some(reason) => {
                    button.set_sensitive(false);
                    let holder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    holder.set_tooltip_text(Some(reason));
                    button.update_property(&[gtk::accessible::Property::Description(reason)]);
                    holder.append(&button);
                    self.row.append(&holder);
                }
                None => self.row.append(&button),
            }
            shown.push((kind, shortcut, block));
        }
    }
}

/// The bar widget's close cross: a 12px box, a 1.6px round stroke, in the button's CSS colour.
pub(super) fn close_cross() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(12);
    area.set_content_height(12);
    area.set_halign(gtk::Align::Center);
    area.set_valign(gtk::Align::Center);
    area.set_draw_func(|area, context, _, _| {
        let color = area.color();
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            color.alpha().into(),
        );
        context.set_line_width(1.6);
        context.set_line_cap(gtk::cairo::LineCap::Round);
        context.move_to(2.0, 2.0);
        context.line_to(10.0, 10.0);
        context.move_to(10.0, 2.0);
        context.line_to(2.0, 10.0);
        let _ = context.stroke();
    });
    area
}

pub(super) fn keycaps<'a>(keys: impl IntoIterator<Item = &'a str>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for key in keys {
        let keycap = gtk::Label::new(Some(key));
        keycap.add_css_class("keycap");
        row.append(&keycap);
    }
    row
}
