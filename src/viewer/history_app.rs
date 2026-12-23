//! `keek history`: one window on the History Workspace. GApplication uniqueness makes a
//! second `keek history` activate this process, which switches back to the open window.

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use chrono::NaiveDate;
use gtk4::{self as gtk, gio, glib, prelude::*};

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
        load: RefCell::default(),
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
    load: RefCell<Option<glib::JoinHandle<()>>>,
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
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("history-root");

        let today = chrono::Local::now().date_naive();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let detail = Rc::new(Detail::new(theme.clone(), today, home));
        // The scan reads every timeline in the window, so it runs off the main thread and
        // the window shows, and takes Esc, while it reads.
        let loading = history_list::loading();
        root.append(&loading);
        root.append(&detail.root);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&root));
        let close = close_button();
        close_on_click(&close, &window);
        overlay.add_overlay(&close);
        window.set_child(Some(&overlay));
        self.load_list(&window, &loading, today, theme, detail);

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
        window
    }

    fn load_list(
        self: &Rc<Self>,
        window: &gtk::ApplicationWindow,
        loading: &gtk::Box,
        today: NaiveDate,
        theme: theme::Theme,
        detail: Rc<Detail>,
    ) {
        let keek_root = self.keek_root.clone();
        let (history, window, loading) =
            (Rc::downgrade(self), window.downgrade(), loading.downgrade());
        let task = glib::spawn_future_local(async move {
            let loaded = gio::spawn_blocking(move || load(&keek_root, today))
                .await
                .unwrap_or_else(|_| {
                    Err("Couldn't list sessions: the scan stopped before it finished. Run keek history again.".into())
                });
            let (Some(history), Some(window), Some(loading)) =
                (history.upgrade(), window.upgrade(), loading.upgrade())
            else {
                return;
            };
            let Some(root) = loading.parent().and_downcast::<gtk::Box>() else {
                return;
            };
            let (list, search) = match loaded {
                Ok((keek_root, state)) => {
                    let pane = ListPane::new(state, keek_root, today, theme, detail);
                    let parts = (pane.root.clone(), Some(pane.search.clone()));
                    *history.pane.borrow_mut() = Some(pane);
                    parts
                }
                Err(message) => (history_list::failed(&message), None),
            };
            root.insert_child_after(&list, Some(&loading));
            root.remove(&loading);
            if let Some(search) = search {
                GtkWindowExt::set_focus(&window, Some(&search));
            }
        });
        if let Some(previous) = self.load.replace(Some(task)) {
            previous.abort();
        }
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

fn close_button() -> gtk::Button {
    let close = gtk::Button::new();
    close.set_child(Some(&super::footer_actions::close_cross()));
    close.add_css_class("dismiss");
    close.set_size_request(32, 32);
    close.set_halign(gtk::Align::End);
    close.set_valign(gtk::Align::Start);
    close.set_margin_top(12);
    close.set_margin_end(12);
    close.set_tooltip_text(Some("Close History and go back (Esc)"));
    close.update_property(&[gtk::accessible::Property::Label("Close")]);
    close
}

fn close_on_click(close: &gtk::Button, window: &gtk::ApplicationWindow) {
    let weak = window.downgrade();
    close.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            window.close();
        }
    });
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
