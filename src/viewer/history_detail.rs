use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use gtk4::{self as gtk, prelude::*};

use super::evidence_open::{DefaultApp, Evidence, open_path};
use super::history_list::{label, tone_class, verdict_glyph, wrapping};
use super::history_note::Note;
use super::history_style::paint;
use super::theme::Theme;
use super::verdict_view::all_added_note;
use crate::history::play::{self, HostLauncher};
use crate::history::present::{evidence_heading, play_at, size_text, subtitle, tally};
use crate::history::{EvidenceFile, EvidenceKind, HistoryEntry, Record};
use crate::timeline::CheckOutcome;
use crate::timeline_close::{CloseRecord, ClosedCheck};

/// The right pane. `actions` and `note` sit under the Evidence list for the session's buttons
/// and the line that says why an open failed; `show` empties both.
pub(super) struct Detail {
    pub root: gtk::Box,
    pub actions: gtk::Box,
    note: Note,
    content: gtk::Box,
    theme: Theme,
    today: NaiveDate,
    home: Option<PathBuf>,
}

impl Detail {
    pub(super) fn new(theme: Theme, today: NaiveDate, home: Option<PathBuf>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 20);
        root.add_css_class("history-pane");
        root.add_css_class("history-detail");
        root.set_hexpand(true);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 20);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&content)
            .build();
        root.append(&scroller);
        let note = wrapping("", &["history-note"]);
        note.set_selectable(true);
        root.append(&note);
        let note = Note::new(note);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        actions.set_halign(gtk::Align::End);
        root.append(&actions);
        Self {
            root,
            actions,
            note,
            content,
            theme,
            today,
            home,
        }
    }

    pub(super) fn show(&self, entry: Option<&HistoryEntry>) {
        for parent in [&self.content, &self.actions] {
            while let Some(child) = parent.first_child() {
                parent.remove(&child);
            }
        }
        self.note.reset();
        let Some(entry) = entry else { return };
        self.fill_actions(entry);
        self.content.append(&self.header(entry));
        self.content
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        match &entry.record {
            Record::Full { close, .. } => {
                let goal = format!("Goal: {}", close.goal);
                self.content.append(&wrapping(&goal, &["history-meta"]));
                self.content.append(&self.checklist(entry, close));
                self.content
                    .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                self.content.append(&self.evidence(entry));
            }
            Record::NamesOnly { .. } => {
                self.content.append(&self.evidence(entry));
                self.content
                    .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                self.content.append(&report(entry));
            }
            Record::Unreadable { reason } => {
                let text = format!(
                    "keek couldn't read this session's Session Timeline: {}. Open the folder to look at its files.",
                    reason.trim_end_matches('.')
                );
                let words = gtk::Box::new(gtk::Orientation::Vertical, 8);
                words.append(&wrapping(&text, &["history-message"]));
                let folder = wrapping(&self.folder_heading(entry), &["history-meta"]);
                folder.set_selectable(true);
                words.append(&folder);
                self.content.append(&words);
            }
        }
    }

    fn header(&self, entry: &HistoryEntry) -> gtk::Grid {
        // A grid keeps the glyph and tally level with the meta line when the added note adds a row.
        let header = gtk::Grid::new();
        header.set_column_spacing(14);
        header.set_row_spacing(6);
        let glyph = verdict_glyph(entry.verdict, 32, &self.theme);
        glyph.set_valign(gtk::Align::End);
        header.attach(&glyph, 0, 0, 1, 1);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 6);
        words.set_hexpand(true);
        words.append(&label(
            entry.verdict.label(),
            &["verdict-word", tone_class(entry.verdict)],
        ));
        let line = label(&subtitle(entry, self.today), &["history-meta"]);
        line.set_ellipsize(gtk::pango::EllipsizeMode::End);
        line.set_max_width_chars(1);
        words.append(&line);
        header.attach(&words, 1, 0, 1, 1);
        let tally = label(&tally(entry), &["history-meta"]);
        tally.set_valign(gtk::Align::End);
        header.attach(&tally, 2, 0, 1, 1);
        if let Record::Full { close, .. } = &entry.record
            && let Some(note) = all_added_note(&added(close))
        {
            header.attach(&label(&note, &["history-meta"]), 1, 1, 2, 1);
        }
        header
    }

    fn checklist(&self, entry: &HistoryEntry, close: &CloseRecord) -> gtk::Box {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let tag_added = all_added_note(&added(close)).is_none();
        for check in &close.checks {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            line.append(&tick(check.outcome, &self.theme));
            let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
            body.set_hexpand(true);
            let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            heading.append(&wrapping(&check.text, &["history-check"]));
            if check.added && tag_added {
                let added = label("added", &["added-tag"]);
                added.set_valign(gtk::Align::Start);
                heading.append(&added);
            }
            body.append(&heading);
            if let Some(comment) = shown_comment(check) {
                body.append(&wrapping(comment, &["history-comment"]));
            }
            line.append(&body);
            if let Some(text) = play_at(entry, check)
                && let Some(video) = entry.file(EvidenceKind::VerificationVideo)
                && let Some(at) = check.video_ms
            {
                let button = gtk::Button::with_label(&text);
                button.add_css_class("play-at");
                button.set_valign(gtk::Align::Start);
                let (video, note) = (video.path.clone(), self.note.clone());
                button.connect_clicked(move |_| {
                    play::play_at(
                        &video,
                        at,
                        Path::exists,
                        &HostLauncher,
                        &DefaultApp,
                        note.outcome(),
                    );
                });
                line.append(&button);
            }
            list.append(&line);
        }
        list
    }

    fn evidence(&self, entry: &HistoryEntry) -> gtk::Box {
        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("history-evidence");
        let heading = label(&self.folder_heading(entry), &["dim"]);
        heading.set_selectable(true);
        section.append(&heading);
        for file in &entry.evidence {
            section.append(&evidence_row(file, &self.note));
        }
        section
    }

    fn fill_actions(&self, entry: &HistoryEntry) {
        let readable = !matches!(entry.record, Record::Unreadable { .. });
        if readable {
            let paths: Vec<_> = entry
                .evidence
                .iter()
                .map(|file| file.path.to_string_lossy().into_owned())
                .collect();
            let copy = gtk::Button::with_label("Copy paths");
            copy.add_css_class("secondary");
            let note = self.note.clone();
            copy.connect_clicked(move |button| {
                button.display().clipboard().set_text(&paths.join("\n"));
                let count = paths.len();
                let noun = if count == 1 { "path" } else { "paths" };
                note.say(&format!("Copied {count} {noun}."));
            });
            self.actions.append(&copy);
        }
        let folder = gtk::Button::with_label("Open folder");
        folder.add_css_class("secondary");
        let (path, note) = (entry.folder.clone(), self.note.clone());
        folder.connect_clicked(move |_| {
            open_path(
                Evidence::Folder,
                &path,
                Path::exists,
                &DefaultApp,
                note.outcome(),
            );
        });
        self.actions.append(&folder);
        if readable && let Some(video) = entry.video() {
            let play = gtk::Button::with_label("Play video");
            play.add_css_class("primary");
            let (video, note) = (video.to_owned(), self.note.clone());
            play.connect_clicked(move |_| {
                open_path(
                    Evidence::Video,
                    &video,
                    Path::exists,
                    &DefaultApp,
                    note.outcome(),
                );
            });
            self.actions.append(&play);
        }
    }

    fn folder_heading(&self, entry: &HistoryEntry) -> String {
        evidence_heading(&entry.folder, self.home.as_deref())
    }
}

fn shown_comment(check: &ClosedCheck) -> Option<&str> {
    match check.outcome? {
        CheckOutcome::Passed => None,
        CheckOutcome::Failed | CheckOutcome::Skipped => check
            .comment
            .as_deref()
            .filter(|comment| !comment.is_empty()),
    }
}

fn kind_label(kind: EvidenceKind) -> &'static str {
    match kind {
        EvidenceKind::VerificationVideo => "Verification Video",
        EvidenceKind::RawRecording => "Raw Recording",
        EvidenceKind::VerdictReport => "Verdict Report",
        EvidenceKind::SessionTimeline => "Session Timeline",
        EvidenceKind::ActionLog => "Action Log",
    }
}

fn evidence_for(kind: EvidenceKind) -> Evidence {
    match kind {
        EvidenceKind::VerificationVideo | EvidenceKind::RawRecording => Evidence::Video,
        EvidenceKind::VerdictReport | EvidenceKind::SessionTimeline => Evidence::File,
        EvidenceKind::ActionLog => Evidence::Folder,
    }
}

fn evidence_row(file: &EvidenceFile, note: &Note) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("history-evidence-row");
    let kind = label(kind_label(file.kind), &["bold"]);
    kind.set_size_request(170, -1);
    row.append(&kind);
    let mut name = file
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if file.kind == EvidenceKind::ActionLog {
        name.push('/');
    }
    let name = label(&name, &["dim"]);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.set_hexpand(true);
    name.set_max_width_chars(1);
    row.append(&name);
    let size = label(&size_text(file.size), &["dim", "tnum"]);
    size.set_xalign(1.0);
    size.set_size_request(72, -1);
    row.append(&size);
    let open = gtk::Button::with_label("Open");
    open.add_css_class("open");
    open.set_valign(gtk::Align::Center);
    let (evidence, path, note) = (evidence_for(file.kind), file.path.clone(), note.clone());
    open.connect_clicked(move |_| {
        open_path(evidence, &path, Path::exists, &DefaultApp, note.outcome());
    });
    row.append(&open);
    row
}

fn report(entry: &HistoryEntry) -> gtk::Label {
    let text = match entry.file(EvidenceKind::VerdictReport) {
        Some(file) => std::fs::read_to_string(&file.path).map_err(|error| error.to_string()),
        None => Err("it isn't in this session's Evidence".into()),
    };
    match text {
        Ok(text) => {
            let report = wrapping(text.trim_end(), &["history-report"]);
            report.set_selectable(true);
            report
        }
        Err(error) => wrapping(
            &format!(
                "Couldn't read the Verdict Report: {error}. Open the folder to look at its files."
            ),
            &["history-message"],
        ),
    }
}

fn added(close: &CloseRecord) -> Vec<bool> {
    close.checks.iter().map(|check| check.added).collect()
}

fn tick(outcome: Option<CheckOutcome>, theme: &Theme) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(16);
    area.set_content_height(16);
    area.set_margin_top(2);
    area.set_valign(gtk::Align::Start);
    let colour = match outcome {
        Some(CheckOutcome::Passed) => theme.green.clone(),
        Some(CheckOutcome::Failed) => theme.red.clone(),
        Some(CheckOutcome::Skipped) => theme.yellow.clone(),
        None => theme.dim.clone(),
    };
    area.set_draw_func(move |_, c, _, _| {
        paint(&colour, c);
        c.set_line_width(2.0);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        match outcome {
            Some(CheckOutcome::Passed) => {
                c.move_to(3.0, 8.5);
                c.line_to(6.5, 12.0);
                c.line_to(13.0, 4.5);
            }
            Some(CheckOutcome::Failed) => {
                c.move_to(4.0, 4.0);
                c.line_to(12.0, 12.0);
                c.move_to(12.0, 4.0);
                c.line_to(4.0, 12.0);
            }
            Some(CheckOutcome::Skipped) => {
                c.move_to(4.0, 8.0);
                c.line_to(12.0, 8.0);
            }
            None => {
                c.set_line_width(1.5);
                c.arc(8.0, 8.0, 5.0, 0.0, std::f64::consts::TAU);
            }
        }
        let _ = c.stroke();
    });
    area
}
