use super::{
    footer_view::Tick,
    theme::Theme,
    verdict_view::{self, Icon},
};
use crate::ipc::{SessionSnapshot, SessionState};
use gtk4::{self as gtk, prelude::*};
use std::path::PathBuf;

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class(class);
    label
}

// A wrapping or ellipsizing label asks for its whole text on one line, which would stretch
// the panel past its size request; one char leaves the width to the panel.
fn fit_to_panel(label: &gtk::Label) {
    label.set_max_width_chars(1);
}

fn wrapping(text: &str, class: &str) -> gtk::Label {
    let label = label(text, class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    fit_to_panel(&label);
    label
}

pub struct EndCard {
    pub overlay: gtk::Overlay,
    panel: gtk::Box,
    progress: Option<gtk::ProgressBar>,
    tally: gtk::Label,
    note: Option<EndNote>,
    geometry: crate::slots::CardGeometry,
    frame_loader: Option<gtk::glib::JoinHandle<()>>,
}
impl EndCard {
    pub fn new(snapshot: &SessionSnapshot, geometry: crate::slots::CardGeometry) -> Option<Self> {
        let frame = match &snapshot.state {
            SessionState::Rendering { frame, .. } => frame,
            SessionState::Ended(end) => &end.frame,
            SessionState::Opening | SessionState::Open | SessionState::Closing => return None,
        };
        let overlay = gtk::Overlay::new();
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_can_shrink(true);
        picture.set_size_request(geometry.window.width, geometry.window.height);
        let frame_loader = frame.clone().map(|path| load_frame(&picture, path));
        let frame = gtk::Fixed::new();
        frame.put(
            &picture,
            f64::from(geometry.window.x - geometry.body.x),
            f64::from(geometry.window.y - geometry.body.y),
        );
        overlay.set_child(Some(&frame));
        let scrim = gtk::Box::new(gtk::Orientation::Vertical, 0);
        scrim.add_css_class("end-scrim");
        scrim.set_margin_start(geometry.window.x - geometry.body.x);
        scrim.set_margin_top(geometry.window.y - geometry.body.y);
        scrim.set_margin_end(
            geometry.body.x + geometry.body.width - geometry.window.x - geometry.window.width,
        );
        scrim.set_margin_bottom(
            geometry.body.y + geometry.body.height - geometry.window.y - geometry.window.height,
        );
        overlay.add_overlay(&scrim);
        let view = verdict_view::for_snapshot(snapshot)?;
        let (panel, progress, tally, note) = panel(view, geometry);
        overlay.add_overlay(&panel);
        Some(Self {
            overlay,
            panel,
            progress,
            tally,
            note,
            geometry,
            frame_loader,
        })
    }
    pub fn update(&mut self, snapshot: &SessionSnapshot) {
        let Some(view) = verdict_view::for_snapshot(snapshot) else {
            return;
        };
        match view.mode {
            verdict_view::PanelMode::Rendering(percent) => {
                if let Some(progress) = &self.progress {
                    progress.set_fraction(f64::from(percent.0) / 100.0);
                    self.tally.set_text(&view.tally);
                }
            }
            verdict_view::PanelMode::Ended => {
                if self.progress.is_some() {
                    self.overlay.remove_overlay(&self.panel);
                    let (panel, progress, tally, note) = panel(view, self.geometry);
                    self.overlay.add_overlay(&panel);
                    self.panel = panel;
                    self.progress = progress;
                    self.tally = tally;
                    self.note = note;
                }
            }
        }
    }
    pub fn note(&self) -> Option<EndNote> {
        self.note.clone()
    }
}

/// The line at the foot of the Verdict panel that says why Open video or Open folder
/// did nothing. It holds weak references, so a result that arrives after Dismiss does nothing.
#[derive(Clone)]
pub struct EndNote {
    row: gtk::glib::WeakRef<gtk::Box>,
    text: gtk::glib::WeakRef<gtk::Label>,
}
impl EndNote {
    pub fn show(&self, text: Option<&str>) {
        if let (Some(row), Some(label)) = (self.row.upgrade(), self.text.upgrade()) {
            let shown = text.unwrap_or_default();
            label.set_text(shown);
            label.set_attributes(Some(&unbroken_path_heads(shown)));
            row.set_visible(text.is_some());
        }
    }
}
/// Byte ranges holding each absolute path's leading "/" and the character after it.
/// Pango may break a line after any "/", which would leave that slash alone at a line end.
fn path_heads(text: &str) -> Vec<std::ops::Range<usize>> {
    text.match_indices('/')
        .filter(|&(at, _)| {
            text[..at]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace)
        })
        .filter_map(|(at, _)| {
            let next = text[at + 1..]
                .chars()
                .next()
                .filter(|c| !c.is_whitespace())?;
            Some(at..at + 1 + next.len_utf8())
        })
        .collect()
}
fn unbroken_path_heads(text: &str) -> gtk::pango::AttrList {
    let attrs = gtk::pango::AttrList::new();
    for head in path_heads(text) {
        let mut keep = gtk::pango::AttrInt::new_allow_breaks(false);
        keep.set_start_index(u32::try_from(head.start).unwrap_or(u32::MAX));
        keep.set_end_index(u32::try_from(head.end).unwrap_or(u32::MAX));
        attrs.insert(keep);
    }
    attrs
}
impl Drop for EndCard {
    fn drop(&mut self) {
        if let Some(loader) = self.frame_loader.take() {
            loader.abort();
        }
    }
}

pub(super) fn load_frame(picture: &gtk::Picture, path: PathBuf) -> gtk::glib::JoinHandle<()> {
    let weak = picture.downgrade();
    gtk::glib::spawn_future_local(async move {
        let decoded = gtk::gio::spawn_blocking(move || {
            let image = gtk::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
            Some((
                image.width(),
                image.height(),
                image.has_alpha(),
                image.rowstride() as usize,
                image.read_pixel_bytes().as_ref().to_vec(),
            ))
        })
        .await;
        if let (Ok(Some((width, height, alpha, stride, pixels))), Some(picture)) =
            (decoded, weak.upgrade())
            && picture.paintable().is_none()
        {
            let format = if alpha {
                gtk::gdk::MemoryFormat::R8g8b8a8
            } else {
                gtk::gdk::MemoryFormat::R8g8b8
            };
            let texture = gtk::gdk::MemoryTexture::new(
                width,
                height,
                format,
                &gtk::glib::Bytes::from_owned(pixels),
                stride,
            );
            picture.set_paintable(Some(&texture));
        }
    })
}

pub fn update_slot(
    card: &mut Option<Box<EndCard>>,
    body: &gtk::Overlay,
    snapshot: &SessionSnapshot,
    geometry: crate::slots::CardGeometry,
) {
    match card {
        Some(end) => end.update(snapshot),
        None => {
            *card = EndCard::new(snapshot, geometry).map(Box::new);
            body.set_child(card.as_ref().map(|end| &end.overlay));
        }
    }
}
fn panel_width(mode: verdict_view::PanelMode, geometry: crate::slots::CardGeometry) -> i32 {
    match mode {
        verdict_view::PanelMode::Rendering(_) => 560,
        verdict_view::PanelMode::Ended => 720,
    }
    .min((geometry.window.width - 32).max(1))
}
fn panel(
    view: verdict_view::PanelView,
    geometry: crate::slots::CardGeometry,
) -> (
    gtk::Box,
    Option<gtk::ProgressBar>,
    gtk::Label,
    Option<EndNote>,
) {
    let theme = super::theme::load();
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 20);
    panel.add_css_class("verdict-panel");
    panel.set_halign(gtk::Align::Center);
    panel.set_margin_start(16);
    panel.set_margin_end(16);
    panel.set_valign(gtk::Align::Center);
    panel.set_size_request(panel_width(view.mode, geometry), -1);
    // A grid keeps the tally level with the revision line when the added note adds a row.
    let header = gtk::Grid::new();
    header.set_column_spacing(14);
    header.set_row_spacing(6);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let title = label(
        &view.title,
        if matches!(view.mode, verdict_view::PanelMode::Rendering(_)) {
            "panel-title"
        } else {
            "verdict-title"
        },
    );
    if matches!(view.mode, verdict_view::PanelMode::Ended) {
        title.add_css_class(view.tone.css_class());
    }
    words.append(&title);
    if !view.subtitle.is_empty() {
        let subtitle = label(&view.subtitle, "panel-meta");
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        fit_to_panel(&subtitle);
        words.append(&subtitle);
    }
    words.set_hexpand(true);
    let column = if matches!(view.mode, verdict_view::PanelMode::Ended) {
        header.attach(&icon(view.icon, &theme), 0, 0, 1, 1);
        1
    } else {
        0
    };
    header.attach(&words, column, 0, 1, 1);
    if let Some(added_note) = &view.added_note {
        header.attach(&label(added_note, "panel-meta"), column, 1, 2, 1);
    }
    let tally = label(
        &view.tally,
        if matches!(view.mode, verdict_view::PanelMode::Rendering(_)) {
            "panel-title"
        } else {
            "panel-meta"
        },
    );
    tally.set_valign(gtk::Align::End);
    header.attach(&tally, column + 1, 0, 1, 1);
    panel.append(&header);
    let (progress, note) = if let verdict_view::PanelMode::Rendering(percent) = view.mode {
        let progress = gtk::ProgressBar::new();
        progress.set_fraction(f64::from(percent.0) / 100.0);
        panel.append(&progress);
        (Some(progress), None)
    } else {
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let checks = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for row in view.rows {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            line.append(&check_icon(row.tick, &theme));
            let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let text = wrapping(&row.text, "check-text");
            text.set_hexpand(true);
            heading.append(&text);
            if row.added {
                let added = label("added", "added-tag");
                added.set_valign(gtk::Align::Start);
                heading.append(&added);
            }
            body.append(&heading);
            if let Some(comment) = row.comment {
                body.append(&wrapping(&comment, "check-comment"));
            }
            line.append(&body);
            checks.append(&line);
        }
        panel.append(&checks);
        if let Some(sign_ins) = &view.note {
            panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let lock = lock_icon(&theme);
            lock.set_margin_top(1);
            line.append(&lock);
            let text = wrapping(sign_ins, "sign-in-note");
            text.set_hexpand(true);
            text.set_valign(gtk::Align::Start);
            line.append(&text);
            panel.append(&line);
        }
        let row = gtk::Box::new(gtk::Orientation::Vertical, 20);
        row.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let text = wrapping("", "open-note");
        text.set_selectable(true);
        row.append(&text);
        row.set_visible(false);
        panel.append(&row);
        let note = EndNote {
            row: row.downgrade(),
            text: text.downgrade(),
        };
        (None, Some(note))
    };
    (panel, progress, tally, note)
}

fn paint(color: &str, context: &gtk::cairo::Context) {
    if let Ok(color) = gtk::gdk::RGBA::parse(color) {
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            1.0,
        );
    }
}
fn lock_icon(theme: &Theme) -> gtk::DrawingArea {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let area = gtk::DrawingArea::new();
    area.set_content_width(16);
    area.set_content_height(16);
    area.set_valign(gtk::Align::Start);
    let dim = theme.dim.clone();
    area.set_draw_func(move |_, c, _, _| {
        paint(&dim, c);
        c.set_line_width(1.5);
        let (x, y, right, bottom, r) = (2.5, 7.0, 13.5, 14.0, 1.5);
        c.new_sub_path();
        c.arc(right - r, y + r, r, -FRAC_PI_2, 0.0);
        c.arc(right - r, bottom - r, r, 0.0, FRAC_PI_2);
        c.arc(x + r, bottom - r, r, FRAC_PI_2, PI);
        c.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
        c.close_path();
        let _ = c.stroke();
        c.move_to(5.0, 7.0);
        c.line_to(5.0, 5.0);
        c.arc(8.0, 5.0, 3.0, PI, TAU);
        c.line_to(11.0, 7.0);
        let _ = c.stroke();
    });
    area
}
fn icon(kind: Icon, theme: &Theme) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(32);
    area.set_content_height(32);
    area.set_valign(gtk::Align::Start);
    let theme = theme.clone();
    area.set_draw_func(move |_, c, _, _| {
        paint(
            match kind {
                Icon::Pass => &theme.green,
                Icon::NeedsFixes => &theme.red,
                Icon::PartlyVerified => &theme.yellow,
                Icon::Dim => &theme.dim,
            },
            c,
        );
        c.set_line_width(2.0);
        if kind == Icon::Dim {
            c.set_dash(&[3.0, 3.0], 0.0);
        }
        c.arc(16.0, 16.0, 13.0, 0.0, std::f64::consts::TAU);
        let _ = c.stroke();
        c.set_dash(&[], 0.0);
        match kind {
            Icon::Pass => {
                c.move_to(8.0, 16.0);
                c.line_to(14.0, 22.0);
                c.line_to(24.0, 10.0);
                let _ = c.stroke();
            }
            Icon::NeedsFixes => {
                c.move_to(16.0, 8.0);
                c.line_to(16.0, 19.0);
                let _ = c.stroke();
                c.arc(16.0, 24.0, 1.0, 0.0, std::f64::consts::TAU);
                let _ = c.fill();
            }
            Icon::PartlyVerified => {
                c.arc(
                    16.0,
                    16.0,
                    13.0,
                    -std::f64::consts::FRAC_PI_2,
                    std::f64::consts::FRAC_PI_2,
                );
                c.close_path();
                let _ = c.fill();
            }
            Icon::Dim => {
                for x in [12.0, 20.0] {
                    c.move_to(x, 10.0);
                    c.line_to(x, 22.0);
                }
                let _ = c.stroke();
            }
        }
    });
    area
}
fn check_icon(tick: Tick, theme: &Theme) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(16);
    area.set_content_height(20);
    area.set_valign(gtk::Align::Start);
    let theme = theme.clone();
    area.set_draw_func(move |_, c, _, _| {
        paint(
            match tick {
                Tick::Passed => &theme.green,
                Tick::Failed => &theme.red,
                Tick::Skipped => &theme.yellow,
                Tick::Unmarked | Tick::InProgress => &theme.dim,
            },
            c,
        );
        c.set_line_width(2.0);
        match tick {
            Tick::Passed => {
                c.move_to(2.0, 10.0);
                c.line_to(6.0, 14.0);
                c.line_to(14.0, 6.0);
            }
            Tick::Failed => {
                c.move_to(4.0, 6.0);
                c.line_to(12.0, 14.0);
                c.move_to(12.0, 6.0);
                c.line_to(4.0, 14.0);
            }
            Tick::Skipped => {
                c.move_to(3.0, 10.0);
                c.line_to(13.0, 10.0);
            }
            Tick::Unmarked | Tick::InProgress => c.arc(8.0, 10.0, 5.0, 0.0, std::f64::consts::TAU),
        }
        let _ = c.stroke();
    });
    area
}

#[cfg(test)]
#[path = "end_card_tests.rs"]
mod tests;
