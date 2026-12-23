use super::theme::Theme;
use gtk4 as gtk;

pub(super) fn style(theme: &Theme) -> String {
    format!(
        "window.history {{background:alpha({background},0.88);color:{foreground};font-family:'JetBrains Mono';font-size:12px;}}
         .history label {{font-family:'JetBrains Mono';}}
         .history scrolledwindow, .history viewport {{background:transparent;}}
         .history-list {{background:alpha({ink},0.25);border-right:1px solid alpha({foreground},0.16);padding:16px;}}
         .history-detail {{background:transparent;padding:44px 28px 24px;font-size:13px;}}
         .history-header {{margin:0 4px;}}
         .history-title {{font-size:15px;font-weight:700;}}
         .dim {{color:{dim};}}
         .tnum {{font-feature-settings:'tnum';}}
         .bold {{font-weight:700;}}
         .tone-pass {{color:{green};}}
         .tone-needs-fixes {{color:{red};}}
         .tone-partly-verified {{color:{yellow};}}
         .tone-incomplete {{color:{dim};}}
         .history button {{background-image:none;box-shadow:none;text-shadow:none;outline:none;font-family:'JetBrains Mono';}}
         button.dismiss {{background:transparent;color:{foreground};border:0;border-radius:6px;padding:0;min-width:32px;min-height:32px;}}
         button.dismiss:hover {{background:alpha({foreground},0.10);}}
         entry.history-search {{min-height:34px;padding:0 12px;border:1px solid alpha({foreground},0.4);border-radius:6px;background:alpha({foreground},0.04);color:{foreground};box-shadow:none;outline:none;font-family:'JetBrains Mono';font-size:12px;}}
         entry.history-search:focus-within {{border-color:{accent};}}
         entry.history-search image {{-gtk-icon-size:13px;color:{dim};margin-right:10px;}}
         entry.history-search placeholder {{color:{dim};}}
         button.history-chip {{min-height:26px;padding:0 10px;border:1px solid alpha({foreground},0.4);border-radius:999px;background:transparent;color:{dim};font-size:11px;font-weight:400;}}
         button.history-chip:hover {{background:alpha({foreground},0.06);}}
         button.history-chip.on {{border-color:{selected_edge};background:{selected};color:{foreground};}}
         .history-day {{padding:10px 4px 4px;color:{dim};}}
         button.history-row {{min-height:34px;padding:8px 12px;border:1px solid transparent;border-radius:6px;background:transparent;color:{foreground};font-size:12px;font-weight:400;}}
         button.history-row:hover {{background:{selected};}}
         button.history-row.selected {{border-color:{selected_edge};background:{selected};}}
         .history-project {{font-weight:700;}}
         .history-list-note {{margin:10px 4px;color:{dim};}}
         button.history-older {{min-height:32px;margin-top:8px;padding:0 14px;border:1px solid alpha({foreground},0.4);border-radius:6px;background:alpha({foreground},0.04);color:{foreground};font-size:12px;font-weight:700;}}
         .verdict-word {{font-size:22px;font-weight:700;}}
         .history-meta {{font-size:12px;color:{dim};}}
         .history-detail separator {{min-height:1px;background:alpha({foreground},0.16);}}
         .history-check {{font-size:14px;}}
         .history-comment {{font-size:13px;color:mix({foreground},{dim},0.5);}}
         .added-tag {{color:{dim};font-size:11px;border:1px solid {border};border-radius:4px;padding:1px 6px;}}
         .play-at {{min-height:24px;padding:0 8px;border:1px solid alpha({foreground},0.4);border-radius:6px;background:transparent;color:{dim};font-size:11px;font-weight:400;font-feature-settings:'tnum';}}
         .history-evidence {{font-size:12px;}}
         .history-evidence-row {{min-height:36px;}}
         .history-message {{font-size:13px;color:{foreground};}}
         .history-report {{font-size:12px;color:{foreground};padding:14px 16px;border:1px solid alpha({foreground},0.16);border-radius:6px;background:alpha({ink},0.35);}}
         .history-note {{font-size:13px;color:{foreground};}}
         button.open {{min-height:28px;min-width:64px;padding:0;border:1px solid alpha({foreground},0.4);border-radius:6px;background:alpha({foreground},0.04);color:{foreground};font-size:12px;font-weight:700;}}
         button.secondary {{min-height:38px;padding:0 16px;border:1px solid alpha({foreground},0.4);border-radius:8px;background:alpha({foreground},0.04);color:{foreground};font-size:12px;font-weight:700;}}
         button.primary {{min-height:40px;padding:0 22px;border:0;border-radius:8px;background:{accent};color:{ink};font-size:12px;font-weight:700;}}
         button.open:hover, button.secondary:hover, button.history-older:hover, button.play-at:hover {{background:alpha({foreground},0.10);}}
         button.primary:hover {{background:mix({accent},{foreground},0.15);}}
         button:focus-visible {{outline:2px solid {accent};outline-offset:2px;}}",
        ink = theme.ink,
        background = theme.background,
        foreground = theme.foreground,
        dim = theme.dim,
        border = theme.border,
        accent = theme.accent,
        green = theme.green,
        red = theme.red,
        yellow = theme.yellow,
        selected = format!("alpha({},0.12)", theme.accent),
        selected_edge = format!("alpha({},0.65)", theme.accent),
    )
}

pub(super) fn install(theme: &Theme) {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&style(theme));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub(super) fn paint(colour: &str, context: &gtk::cairo::Context) {
    if let Ok(colour) = gtk::gdk::RGBA::parse(colour) {
        context.set_source_rgba(
            colour.red().into(),
            colour.green().into(),
            colour.blue().into(),
            colour.alpha().into(),
        );
    }
}

#[cfg(test)]
#[path = "history_style_tests.rs"]
mod tests;
