use std::cell::Cell;
use std::rc::Rc;

use gtk4::{self as gtk, prelude::*};

use super::evidence_open::OpenError;

/// Counts the sessions shown in the detail pane. An open finishes after the developer may
/// have picked another session, so its result carries a ticket from when it started.
#[derive(Clone, Default)]
pub(super) struct Selection(Rc<Cell<u64>>);

impl Selection {
    pub(super) fn advance(&self) {
        self.0.set(self.0.get().wrapping_add(1));
    }

    pub(super) fn ticket(&self) -> Ticket {
        Ticket {
            selection: self.clone(),
            at: self.0.get(),
        }
    }
}

pub(super) struct Ticket {
    selection: Selection,
    at: u64,
}

impl Ticket {
    pub(super) fn is_current(&self) -> bool {
        self.selection.0.get() == self.at
    }
}

/// The line under the Evidence list that says why an open failed or what Copy paths copied.
#[derive(Clone)]
pub(super) struct Note {
    pub label: gtk::Label,
    selection: Selection,
}

impl Note {
    pub(super) fn new(label: gtk::Label) -> Self {
        label.set_visible(false);
        Self {
            label,
            selection: Selection::default(),
        }
    }

    /// Empties the note for a newly shown session and drops results still on their way.
    pub(super) fn reset(&self) {
        self.selection.advance();
        self.hide();
    }

    pub(super) fn say(&self, text: &str) {
        self.label.set_text(text);
        self.label.set_visible(true);
    }

    fn hide(&self) {
        self.label.set_text("");
        self.label.set_visible(false);
    }

    /// Shows a failed open and clears the note after a success, unless another session was
    /// selected while the open ran.
    pub(super) fn outcome(&self) -> impl FnOnce(Result<(), OpenError>) + 'static {
        let (note, ticket) = (self.clone(), self.selection.ticket());
        move |result| {
            if !ticket.is_current() {
                return;
            }
            match result {
                Ok(()) => note.hide(),
                Err(error) => note.say(&error.to_string()),
            }
        }
    }
}

#[cfg(test)]
#[path = "history_note_tests.rs"]
mod tests;
