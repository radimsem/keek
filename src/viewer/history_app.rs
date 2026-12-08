//! `keek history`: one window on the History Workspace. GApplication uniqueness makes a
//! second `keek history` activate this process, which switches back to the open window.

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use chrono::NaiveDate;
use gtk4::{self as gtk, glib, prelude::*};

use super::history_detail::Detail;
use super::history_list::{self, ListPane};
use super::{history_style, theme};
use crate::history::list_state::ListState;
use crate::history::workspace::{self, ReturnTarget};
use crate::history::{ScanRange, scan, window_start};
use crate::process::ProcessRunner;

const APP_ID: &str = "io.github.radimsem.keek.History";

/// Runs the History window until it closes. `keek_root` is `<videos>/keek`, or the message to
/// show in place of the list when the videos folder is unknown.
pub fn run(
    keek_root: Result<PathBuf, String>,
    runner: Arc<dyn ProcessRunner>,
    runtime: tokio::runtime::Runtime,
) -> ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    let history = Rc::new(History {
        keek_root,
        runner,
        runtime,
        target: RefCell::default(),
        window: RefCell::default(),
        pane: RefCell::default(),
    });
    app.connect_activate(move |app| history.activate(app));
    // GTK would otherwise parse keek's own arguments.
    ExitCode::from(app.run_with_args::<&str>(&[]))
}

struct History {
    keek_root: Result<PathBuf, String>,
    runner: Arc<dyn ProcessRunner>,
    runtime: tokio::runtime::Runtime,
    /// Where Esc returns to. A later activation from the History Workspace keeps it.
    target: RefCell<Option<ReturnTarget>>,
    window: RefCell<Option<gtk::ApplicationWindow>>,
    /// Owns the list pane: its widgets' handlers hold only weak references to it.
    pane: RefCell<Option<Rc<ListPane>>>,
}

impl History {
    fn activate(self: &Rc<Self>, app: &gtk::Application) {
        match self
            .runtime
            .block_on(workspace::enter(self.runner.as_ref()))
        {
            Ok(Some(target)) => *self.target.borrow_mut() = Some(target),
            Ok(None) => {}
            Err(error) => eprintln!("{error}"),
        }
        if let Some(window) = self.window.borrow().as_ref() {
            window.present();
            return;
        }
        let window = self.build(app);
        window.present();
        *self.window.borrow_mut() = Some(window);
    }

    fn build(self: &Rc<Self>, app: &gtk::Application) -> gtk::ApplicationWindow {
        let theme = theme::load();
        history_style::install(&theme);
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("History")
            .default_width(1600)
            .default_height(1000)
            .decorated(false)
            .build();
        window.add_css_class("history");
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 24);
        root.add_css_class("history-root");

        let today = chrono::Local::now().date_naive();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let detail = Rc::new(Detail::new(theme.clone(), today, home));
        let (list, close, search) = match load(&self.keek_root, today) {
            Ok((keek_root, state)) => {
                let pane = ListPane::new(state, keek_root, today, theme, detail.clone());
                let parts = (
                    pane.root.clone(),
                    pane.close.clone(),
                    Some(pane.search.clone()),
                );
                *self.pane.borrow_mut() = Some(pane);
                parts
            }
            Err(message) => {
                let (pane, close) = history_list::failed(&message);
                (pane, close, None)
            }
        };
        root.append(&list);
        root.append(&detail.root);
        window.set_child(Some(&root));

        let weak = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
        });
        let keys = gtk::EventControllerKey::new();
        // Capture, so the search field never takes Esc first.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape
                && let Some(window) = weak.upgrade()
            {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        let history = Rc::downgrade(self);
        window.connect_close_request(move |_| {
            if let Some(history) = history.upgrade() {
                history.pane.take();
                history.leave();
            }
            glib::Propagation::Proceed
        });
        if let Some(search) = search {
            GtkWindowExt::set_focus(&window, Some(&search));
        }
        window
    }

    fn leave(&self) {
        let target = self.target.borrow_mut().take();
        if let Err(error) = self
            .runtime
            .block_on(workspace::leave(self.runner.as_ref(), target.as_ref()))
        {
            eprintln!("{error}");
        }
    }
}

fn load(
    keek_root: &Result<PathBuf, String>,
    today: NaiveDate,
) -> Result<(PathBuf, ListState), String> {
    let keek_root = keek_root.as_ref().map_err(String::clone)?;
    let scan = scan(keek_root, ScanRange::Since(window_start(today)))
        .map_err(|error| error.to_string())?;
    Ok((keek_root.to_owned(), ListState::new(scan, today)))
}
