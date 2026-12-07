use super::SessionInfo;
use super::footer_view::SessionColour;
use super::sign_in_picker_view::{self, BrowserRow, PickerState, ProfileList, imported_words};
use crate::sign_ins::availability::{ImportEntry, ImportTarget};
use crate::sign_ins::host::{HostProfile, host_profiles};
use crate::sign_ins::import::ImportContext;
use crate::sign_ins::import::{ImportError, ImportRequest, import, list_domains};
use crate::sign_ins::in_use::browser_running;
use crate::sign_ins::{Browser, Domain};
use gtk4::{self as gtk, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use tokio::runtime::Handle;

mod draw;
use draw::{label, spacer, wrapping};

const POLL: Duration = Duration::from_secs(1);

thread_local! {
    /// One picker per Project; a second Import sign-in raises the open one.
    static OPEN: RefCell<HashMap<String, glib::WeakRef<gtk::Window>>> = RefCell::default();
}

pub(super) fn open_for(info: &SessionInfo, handle: &Handle) {
    match &info.import {
        Some(ImportEntry::Open(target)) => open(
            target.clone(),
            Some(SessionColour::for_slot(info.slot)),
            handle.clone(),
        ),
        Some(ImportEntry::Blocked(_)) | None => {}
    }
}

/// Runs the picker outside the daemon, for `keek sign-ins import`, until its window closes.
pub fn run_standalone(target: ImportTarget) -> Result<(), glib::BoolError> {
    gtk::init()?;
    super::style::install_style();
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|error| glib::bool_error!("keek could not start its task runtime: {error}"))?;
    let project = target.project.to_string();
    open(target, None, runtime.handle().clone());
    let Some(window) = OPEN.with_borrow(|open| open.get(&project).and_then(glib::WeakRef::upgrade))
    else {
        return Err(glib::bool_error!(
            "keek could not find its runtime folder, so it opened no picker. Set XDG_RUNTIME_DIR, normally /run/user/<uid>, and try again."
        ));
    };
    let main_loop = glib::MainLoop::new(None, false);
    let quit = main_loop.clone();
    window.connect_close_request(move |_| {
        quit.quit();
        glib::Propagation::Proceed
    });
    drop(window);
    main_loop.run();
    Ok(())
}

/// Opens the picker for `target`. Call on the GTK main thread.
pub fn open(target: ImportTarget, colour: Option<SessionColour>, handle: Handle) {
    let project = target.project.to_string();
    let raised = OPEN.with_borrow(|open| {
        open.get(&project)
            .and_then(glib::WeakRef::upgrade)
            .map(|window| window.present())
            .is_some()
    });
    if raised {
        return;
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let runtime_dir = match crate::paths::Paths::from_env() {
        Ok(paths) => paths.runtime_dir().to_owned(),
        Err(error) => {
            tracing::warn!(%error, "Import sign-in can't find keek's runtime folder");
            return;
        }
    };
    let state = PickerState::new(project.clone(), target.context, Vec::new());
    let picker = Picker::new(target, colour, state, handle, home, runtime_dir);
    OPEN.with_borrow_mut(|open| open.insert(project, picker.window.downgrade()));
    picker.start();
    picker.watch_browser();
}

struct Picker {
    window: gtk::Window,
    state: RefCell<PickerState>,
    target: ImportTarget,
    handle: Handle,
    home: PathBuf,
    runtime_dir: PathBuf,
    busy: Cell<bool>,
    tasks: RefCell<Vec<glib::JoinHandle<()>>>,
    browsers: gtk::Box,
    shown_browsers: RefCell<Vec<BrowserRow>>,
    picked_label: gtk::Label,
    domains: gtk::Box,
    shown_domains: RefCell<Vec<(Domain, gtk::Button)>>,
    list_note: gtk::Label,
    footnote: gtk::Label,
    reason: gtk::Label,
    cancel: gtk::Button,
    cta: gtk::Button,
}

impl Picker {
    fn new(
        target: ImportTarget,
        colour: Option<SessionColour>,
        state: PickerState,
        handle: Handle,
        home: PathBuf,
        runtime_dir: PathBuf,
    ) -> Rc<Self> {
        let window = gtk::Window::builder()
            .title("Import sign-in")
            .default_width(640)
            .default_height(800)
            .resizable(false)
            .decorated(false)
            .build();
        window.add_css_class("sign-in-picker");
        if let Some(colour) = colour {
            window.add_css_class(colour.css_class());
        }
        let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
        root.add_css_class("picker-panel");
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        if colour.is_some() {
            heading.append(&label("➤", &["cursor"]));
        }
        heading.append(&label("Import sign-in", &["picker-title"]));
        heading.append(&label(&state.project, &["dim"]));
        let header = gtk::Box::new(gtk::Orientation::Vertical, 6);
        header.append(&heading);
        let description = sign_in_picker_view::view(&state, chrono::Utc::now()).description;
        header.append(&wrapping(&description, &["picker-description"]));
        root.append(&header);

        let browser_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browser_section.append(&label("Browser", &["dim"]));
        let browsers = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browser_section.append(&browsers);
        root.append(&browser_section);

        let domain_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        domain_section.set_vexpand(true);
        let domain_heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        domain_heading.append(&label("Domains", &["dim"]));
        domain_heading.append(&spacer());
        let picked_label = label("", &["dim"]);
        domain_heading.append(&picked_label);
        domain_section.append(&domain_heading);
        let filter = gtk::Entry::new();
        filter.add_css_class("picker-filter");
        filter.set_placeholder_text(Some("Filter domains"));
        filter.set_primary_icon_name(Some("system-search-symbolic"));
        filter.update_property(&[gtk::accessible::Property::Label("Filter domains")]);
        domain_section.append(&filter);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let domains = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.append(&domains);
        let list_note = wrapping("", &["dim", "picker-list-note"]);
        list.append(&list_note);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .vexpand(true)
            .valign(gtk::Align::Start)
            .child(&list)
            .build();
        scroller.add_css_class("picker-list");
        scroller.set_overflow(gtk::Overflow::Hidden);
        domain_section.append(&scroller);
        root.append(&domain_section);

        let footnote = wrapping("", &["picker-footnote"]);
        root.append(&footnote);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let reason = wrapping("", &["picker-reason"]);
        actions.append(&reason);
        let cancel = gtk::Button::with_label("Cancel");
        cancel.add_css_class("secondary");
        let cta = gtk::Button::with_label("");
        cta.add_css_class("picker-cta");
        // The reason sits on a box because an insensitive button shows no tooltip.
        let cta_holder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        cta_holder.append(&cta);
        for button in [&cancel, &cta] {
            button.set_size_request(-1, 40);
            button.set_valign(gtk::Align::End);
        }
        actions.append(&cancel);
        actions.append(&cta_holder);
        root.append(&actions);
        window.set_child(Some(&root));

        let picker = Rc::new(Self {
            window,
            state: RefCell::new(state),
            target,
            handle,
            home,
            runtime_dir,
            busy: Cell::new(false),
            tasks: RefCell::default(),
            browsers,
            shown_browsers: RefCell::default(),
            picked_label,
            domains,
            shown_domains: RefCell::default(),
            list_note,
            footnote,
            reason,
            cancel,
            cta,
        });
        let weak = Rc::downgrade(&picker);
        filter.connect_changed(move |entry| {
            if let Some(picker) = weak.upgrade() {
                picker.state.borrow_mut().filter = entry.text().to_string();
                picker.render();
            }
        });
        let window = picker.window.downgrade();
        picker.cancel.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        });
        let weak = Rc::downgrade(&picker);
        picker.cta.connect_clicked(move |_| {
            if let Some(picker) = weak.upgrade() {
                picker.start_import();
            }
        });
        let keys = gtk::EventControllerKey::new();
        let window = picker.window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape
                && let Some(window) = window.upgrade()
            {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        picker.window.add_controller(keys);
        // The window keeps the picker alive until it closes.
        let owner = picker.clone();
        picker.window.connect_close_request(move |_| {
            for task in owner.tasks.borrow_mut().drain(..) {
                task.abort();
            }
            OPEN.with_borrow_mut(|open| open.remove(&owner.target.project.to_string()));
            glib::Propagation::Proceed
        });
        picker
    }

    fn keep(&self, task: glib::JoinHandle<()>) {
        self.tasks.borrow_mut().push(task);
    }

    /// Lists the host profiles, then shows the window and reads each profile's domains.
    fn start(self: &Rc<Self>) {
        let home = self.home.clone();
        let listing = self.handle.spawn_blocking(move || host_profiles(&home));
        let weak = Rc::downgrade(self);
        self.keep(glib::spawn_future_local(async move {
            let profiles = listing.await.unwrap_or_else(|error| {
                tracing::warn!(%error, "Import sign-in could not list host browser profiles");
                Vec::new()
            });
            let Some(picker) = weak.upgrade() else {
                return;
            };
            {
                let mut state = picker.state.borrow_mut();
                state.lists = profiles.iter().map(|_| ProfileList::Loading).collect();
                state.profiles = profiles;
            }
            picker.load();
            picker.render();
            picker.window.present();
        }));
    }

    fn load(self: &Rc<Self>) {
        let profiles: Vec<HostProfile> = self.state.borrow().profiles.clone();
        let loads: Vec<_> = profiles
            .into_iter()
            .map(|profile| {
                let runtime_dir = self.runtime_dir.clone();
                self.handle
                    .spawn(async move { list_domains(&profile, &runtime_dir).await })
            })
            .collect();
        let weak = Rc::downgrade(self);
        self.keep(glib::spawn_future_local(async move {
            for (index, load) in loads.into_iter().enumerate() {
                let list = match load.await {
                    Ok(Ok(domains)) => ProfileList::Loaded(domains),
                    Ok(Err(error)) => ProfileList::Failed(error.to_string()),
                    Err(error) => ProfileList::Failed(ImportError::Interrupted(error).to_string()),
                };
                let Some(picker) = weak.upgrade() else {
                    return;
                };
                if let Some(slot) = picker.state.borrow_mut().lists.get_mut(index) {
                    *slot = list;
                }
                picker.render();
            }
        }));
    }

    /// Keeps Import disabled while the sandbox browser runs on the kept profile.
    fn watch_browser(self: &Rc<Self>) {
        let target = &self.target;
        let Some(root) = target.browser.kept_root(&target.persist) else {
            return;
        };
        let kept = target.folder.kept(&root);
        let (browser, context, project) =
            (target.browser, target.context, target.project.to_string());
        let weak = Rc::downgrade(self);
        let handle = self.handle.clone();
        self.keep(glib::spawn_future_local(async move {
            loop {
                let checked = kept.clone();
                let running = handle
                    .spawn_blocking(move || browser_running(&checked, browser))
                    .await;
                let blocked = match running {
                    Ok(Ok(false)) | Err(_) => None,
                    Ok(Ok(true)) => Some(running_words(browser, context, &project)),
                    Ok(Err(source)) => {
                        Some(ImportError::RunningCheck { browser, source }.to_string())
                    }
                };
                let Some(picker) = weak.upgrade() else {
                    return;
                };
                if picker.state.borrow().blocked != blocked {
                    picker.state.borrow_mut().blocked = blocked;
                    picker.render();
                }
                drop(picker);
                glib::timeout_future(POLL).await;
            }
        }));
    }

    fn start_import(self: &Rc<Self>) {
        if self.state.borrow().imported() {
            self.window.close();
            return;
        }
        if self.busy.get() {
            return;
        }
        let request = {
            let state = self.state.borrow();
            let Some(source) = state.profiles.get(state.selected).cloned() else {
                return;
            };
            let target = &self.target;
            ImportRequest {
                project: target.project.clone(),
                folder: target.folder.clone(),
                persist: target.persist.clone(),
                target: target.browser,
                source,
                domains: state.picked_here(),
                repository: target.repository.clone(),
                context: target.context,
                home: self.home.clone(),
            }
        };
        self.busy.set(true);
        self.render();
        let runtime_dir = self.runtime_dir.clone();
        let running = self.handle.spawn(async move {
            import(
                &request,
                &crate::process::HostRunner,
                &runtime_dir,
                chrono::Utc::now(),
            )
            .await
        });
        let weak = Rc::downgrade(self);
        self.keep(glib::spawn_future_local(async move {
            let outcome = match running.await {
                Ok(Ok(imported)) => Ok(imported_words(&imported)),
                Ok(Err(error)) => Err(error),
                Err(error) => Err(ImportError::Interrupted(error)),
            }
            .map_err(|error| {
                tracing::warn!(%error, "Import sign-in failed");
                error.to_string()
            });
            if let Some(picker) = weak.upgrade() {
                picker.busy.set(false);
                picker.state.borrow_mut().outcome = Some(outcome);
                picker.render();
            }
        }));
    }
}

fn running_words(browser: Browser, context: ImportContext, project: &str) -> String {
    ImportError::BrowserRunning {
        browser,
        context,
        project: project.to_owned(),
    }
    .to_string()
}
