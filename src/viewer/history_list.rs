use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chrono::NaiveDate;
use gtk4::{self as gtk, gio, glib, prelude::*};

use super::history_detail::Detail;
use super::history_style::paint;
use super::theme::Theme;
use crate::history::list_state::{ListState, VerdictFilter};
use crate::history::present::{header_count, ran_text, row_detail};
use crate::history::{HistoryEntry, HistoryVerdict, Record, ScanRange, older_start, scan};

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
    // A wrapping label otherwise asks for its whole text on one line and widens the pane.
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label
}

pub(super) fn tone_class(verdict: HistoryVerdict) -> &'static str {
    match verdict {
        HistoryVerdict::Pass => "tone-pass",
        HistoryVerdict::NeedsFixes => "tone-needs-fixes",
        HistoryVerdict::PartlyVerified => "tone-partly-verified",
        HistoryVerdict::Incomplete => "tone-incomplete",
    }
}

/// Draws board 4a's Verdict glyph at 16px, or scaled up for the detail header.
pub(super) fn verdict_glyph(verdict: HistoryVerdict, size: i32, theme: &Theme) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_valign(gtk::Align::Center);
    let colour = match verdict {
        HistoryVerdict::Pass => theme.green.clone(),
        HistoryVerdict::NeedsFixes => theme.red.clone(),
        HistoryVerdict::PartlyVerified => theme.yellow.clone(),
        HistoryVerdict::Incomplete => theme.dim.clone(),
    };
    let large = size > 16;
    area.set_draw_func(move |_, c, _, _| {
        let scale = f64::from(size) / 16.0;
        paint(&colour, c);
        let (radius, ring, stroke) = if large {
            (14.0, 2.0, 2.4)
        } else {
            (6.5, 1.5, 1.6)
        };
        c.set_line_width(ring);
        if verdict == HistoryVerdict::Incomplete {
            c.set_dash(&[2.0 * scale, 2.0 * scale], 0.0);
        }
        c.arc(8.0 * scale, 8.0 * scale, radius, 0.0, std::f64::consts::TAU);
        let _ = c.stroke();
        c.set_dash(&[], 0.0);
        c.set_line_width(stroke);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        let strokes: &[&[(f64, f64)]] = match verdict {
            HistoryVerdict::Pass => &[&[(5.0, 8.3), (7.2, 10.4), (11.0, 6.0)]],
            HistoryVerdict::NeedsFixes => &[&[(8.0, 4.8), (8.0, 8.6)], &[(8.0, 11.0), (8.0, 11.1)]],
            HistoryVerdict::PartlyVerified => &[&[(5.0, 8.0), (11.0, 8.0)]],
            HistoryVerdict::Incomplete => &[&[(6.8, 6.0), (6.8, 10.0)], &[(9.2, 6.0), (9.2, 10.0)]],
        };
        for points in strokes {
            let mut points = points.iter();
            if let Some((x, y)) = points.next() {
                c.move_to(x * scale, y * scale);
            }
            for (x, y) in points {
                c.line_to(x * scale, y * scale);
            }
        }
        let _ = c.stroke();
    });
    area
}

/// The list header: the title, the session count and the Close button.
pub(super) fn header() -> (gtk::Box, gtk::Label, gtk::Button) {
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("history-header");
    let title = label("History", &["history-title"]);
    title.set_valign(gtk::Align::Baseline);
    let count = label("", &["dim"]);
    count.set_valign(gtk::Align::Baseline);
    count.set_hexpand(true);
    let close = gtk::Button::with_label("Close");
    close.add_css_class("history-close");
    close.set_valign(gtk::Align::Center);
    close.set_tooltip_text(Some("Close History and go back (Esc)"));
    header.append(&title);
    header.append(&count);
    header.append(&close);
    (header, count, close)
}

/// The list pane while the first scan runs: the header and Close, nothing to list yet.
pub(super) fn loading() -> (gtk::Box, gtk::Button) {
    let root = pane_box();
    let (header, _, close) = header();
    root.append(&header);
    (root, close)
}

/// The list pane when there is nothing to list: the videos folder is unknown or unreadable.
pub(super) fn failed(message: &str) -> (gtk::Box, gtk::Button) {
    let root = pane_box();
    let (header, _, close) = header();
    root.append(&header);
    let text = wrapping(message, &["history-list-note"]);
    text.set_selectable(true);
    root.append(&text);
    (root, close)
}

fn pane_box() -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.add_css_class("history-pane");
    root.add_css_class("history-list");
    root.set_size_request(560, -1);
    root.set_hexpand(false);
    root
}

pub(super) struct ListPane {
    pub root: gtk::Box,
    pub search: gtk::Entry,
    pub close: gtk::Button,
    state: RefCell<ListState>,
    keek_root: PathBuf,
    today: NaiveDate,
    theme: Theme,
    detail: Rc<Detail>,
    count: gtk::Label,
    chips: Vec<(VerdictFilter, gtk::Button)>,
    rows: gtk::Box,
    shown_rows: RefCell<Vec<(usize, gtk::Button)>>,
    older: gtk::Button,
    older_note: gtk::Label,
    older_task: RefCell<Option<glib::JoinHandle<()>>>,
    /// The folder and stem of the session the detail pane shows.
    shown: RefCell<Option<(PathBuf, String)>>,
}

impl ListPane {
    pub(super) fn new(
        state: ListState,
        keek_root: PathBuf,
        today: NaiveDate,
        theme: Theme,
        detail: Rc<Detail>,
    ) -> Rc<Self> {
        let root = pane_box();
        let (header, count, close) = header();
        root.append(&header);

        let search = gtk::Entry::new();
        search.add_css_class("history-search");
        search.set_placeholder_text(Some("Project, branch or Check"));
        search.set_primary_icon_name(Some("system-search-symbolic"));
        search.update_property(&[gtk::accessible::Property::Label("Search sessions")]);
        root.append(&search);

        let chip_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let chips: Vec<_> = VerdictFilter::CHIPS
            .into_iter()
            .map(|filter| {
                let chip = gtk::Button::with_label(filter.label());
                chip.add_css_class("history-chip");
                if filter == VerdictFilter::All {
                    chip.add_css_class("on");
                }
                chip_row.append(&chip);
                (filter, chip)
            })
            .collect();
        root.append(&chip_row);

        let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let older = gtk::Button::with_label("Show older");
        older.add_css_class("history-older");
        older.set_halign(gtk::Align::Start);
        let older_note = wrapping("", &["history-list-note"]);
        older_note.set_visible(false);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
        column.append(&rows);
        column.append(&older);
        column.append(&older_note);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&column)
            .build();
        root.append(&scroller);

        let pane = Rc::new(Self {
            root,
            search,
            close,
            state: RefCell::new(state),
            keek_root,
            today,
            theme,
            detail,
            count,
            chips,
            rows,
            shown_rows: RefCell::default(),
            older,
            older_note,
            older_task: RefCell::default(),
            shown: RefCell::default(),
        });
        for (filter, chip) in &pane.chips {
            let weak = Rc::downgrade(&pane);
            let filter = *filter;
            chip.connect_clicked(move |_| {
                if let Some(pane) = weak.upgrade() {
                    pane.set_filter(filter);
                }
            });
        }
        let weak = Rc::downgrade(&pane);
        pane.search.connect_changed(move |entry| {
            if let Some(pane) = weak.upgrade() {
                pane.state.borrow_mut().set_query(&entry.text());
                pane.render();
            }
        });
        let weak = Rc::downgrade(&pane);
        pane.older.connect_clicked(move |_| {
            if let Some(pane) = weak.upgrade() {
                pane.load_older();
            }
        });
        pane.render();
        pane
    }

    pub(super) fn set_filter(self: &Rc<Self>, filter: VerdictFilter) {
        self.state.borrow_mut().set_filter(filter);
        for (chip_filter, chip) in &self.chips {
            if *chip_filter == filter {
                chip.add_css_class("on");
            } else {
                chip.remove_css_class("on");
            }
        }
        self.render();
    }

    fn render(self: &Rc<Self>) {
        while let Some(child) = self.rows.first_child() {
            self.rows.remove(&child);
        }
        let state = self.state.borrow();
        let days = (self.today - state.since()).num_days() + 1;
        self.count
            .set_text(&header_count(state.entries().len(), days));
        let groups = state.groups();
        if state.entries().is_empty() {
            let text = format!("No sessions in the last {days} days.");
            self.rows.append(&wrapping(&text, &["history-list-note"]));
        } else if groups.is_empty() {
            self.rows.append(&wrapping(
                "No sessions match the search and Verdict filter.",
                &["history-list-note"],
            ));
        }
        let mut shown = Vec::new();
        for group in groups {
            self.rows.append(&label(&group.heading, &["history-day"]));
            for index in group.rows {
                let Some(entry) = state.entries().get(index) else {
                    continue;
                };
                let button = row(entry, &self.theme);
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    if let Some(pane) = weak.upgrade() {
                        pane.state.borrow_mut().select(index);
                        pane.sync_selection();
                    }
                });
                self.rows.append(&button);
                shown.push((index, button));
            }
        }
        self.older.set_visible(state.has_older());
        drop(state);
        *self.shown_rows.borrow_mut() = shown;
        self.sync_selection();
    }

    fn sync_selection(&self) {
        let state = self.state.borrow();
        let selected = state.selected();
        for (index, button) in self.shown_rows.borrow().iter() {
            let on = selected.is_some_and(|selected| {
                state
                    .entries()
                    .get(*index)
                    .is_some_and(|entry| std::ptr::eq(entry, selected))
            });
            if on {
                button.add_css_class("selected");
            } else {
                button.remove_css_class("selected");
            }
        }
        let key = selected.map(|entry| (entry.folder.clone(), entry.stem.clone()));
        if *self.shown.borrow() != key {
            self.detail.show(selected);
            *self.shown.borrow_mut() = key;
        }
    }

    fn load_older(self: &Rc<Self>) {
        self.older.set_sensitive(false);
        self.older_note.set_visible(false);
        let root = self.keek_root.clone();
        let since = older_start(self.state.borrow().since());
        let weak = Rc::downgrade(self);
        let task = glib::spawn_future_local(async move {
            let scanned = gio::spawn_blocking(move || scan(&root, ScanRange::Since(since))).await;
            let Some(pane) = weak.upgrade() else { return };
            pane.older.set_sensitive(true);
            match scanned {
                Ok(Ok(older)) => {
                    pane.state.borrow_mut().add_older(older);
                    pane.render();
                }
                Ok(Err(error)) => pane.show_older_note(&error.to_string()),
                Err(_) => pane.show_older_note(
                    "Couldn't load older sessions: the scan stopped before it finished. Try Show older again.",
                ),
            }
        });
        if let Some(previous) = self.older_task.replace(Some(task)) {
            previous.abort();
        }
    }

    fn show_older_note(&self, text: &str) {
        self.older_note.set_text(text);
        self.older_note.set_visible(true);
    }
}

fn row(entry: &HistoryEntry, theme: &Theme) -> gtk::Button {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&verdict_glyph(entry.verdict, 16, theme));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 3);
    words.set_hexpand(true);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top.append(&label(&entry.project, &["history-project"]));
    let branch = match &entry.record {
        Record::Full { close, .. } => close.revision.branch.as_deref(),
        Record::NamesOnly | Record::Unreadable { .. } => None,
    };
    if let Some(branch) = branch {
        let branch = label(branch, &["dim"]);
        branch.set_ellipsize(gtk::pango::EllipsizeMode::End);
        branch.set_hexpand(true);
        top.append(&branch);
    }
    words.append(&top);
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bottom.append(&label(entry.verdict.label(), &[tone_class(entry.verdict)]));
    let detail = row_detail(entry);
    if !detail.is_empty() {
        let detail = label(&format!(" · {detail}"), &["dim"]);
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        bottom.append(&detail);
    }
    words.append(&bottom);
    line.append(&words);
    if let Record::Full { ran_ms, .. } = &entry.record {
        line.append(&label(&ran_text(*ran_ms), &["dim", "tnum"]));
    }
    let button = gtk::Button::new();
    button.add_css_class("history-row");
    button.set_child(Some(&line));
    let name = format!("{}, {}", entry.project, entry.verdict.label());
    button.update_property(&[gtk::accessible::Property::Label(&name)]);
    button
}
