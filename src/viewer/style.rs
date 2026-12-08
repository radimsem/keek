use super::theme::Theme;
use gtk4 as gtk;

pub fn style(theme: &Theme) -> String {
    format!(
        ".end-scrim {{background:alpha({ink},0.86);}} .verdict-panel {{background:{background};color:{foreground};font-family:'JetBrains Mono';border:1px solid {border};border-radius:8px;padding:28px 32px;}} .verdict-title {{font-size:22px;font-weight:700;}} .panel-title {{font-size:18px;font-weight:700;font-feature-settings:'tnum';}} .panel-meta {{font-size:13px;color:{dim};}} .check-text {{font-size:14px;}} .check-comment {{font-size:13px;color:mix({foreground},{dim},0.5);}} .open-note {{font-size:13px;color:{foreground};}} .sign-in-note {{font-size:13px;color:{foreground};}} .added-tag {{color:{dim};font-size:11px;border:1px solid {border};border-radius:4px;padding:1px 6px;}} .verdict-panel separator {{background:{border};min-height:1px;}} .verdict-panel progressbar trough {{min-height:6px;background:alpha({foreground},0.2);}} .verdict-panel progressbar progress {{min-height:6px;background:{accent};}} label.passed {{color:{green};background:transparent;}} label.failed {{color:{red};background:transparent;}} label.skipped {{color:{yellow};border:0;}} .tick.passed {{background:{green};}} .tick.failed {{background:{red};}} button.secondary {{background:alpha({foreground},0.04);color:{foreground};border:1px solid alpha({foreground},0.4);padding:0 16px;}} button.dismiss {{background:transparent;color:{foreground};border:0;border-radius:6px;padding:0;min-width:32px;min-height:32px;}} button.dismiss:hover {{background:alpha({foreground},0.10);}}",
        ink = theme.ink,
        background = theme.background,
        foreground = theme.foreground,
        border = theme.border,
        dim = theme.dim,
        accent = theme.accent,
        green = theme.green,
        red = theme.red,
        yellow = theme.yellow
    )
}

pub fn picker_style(theme: &Theme) -> String {
    format!(
        "window.sign-in-picker {{background:{background};color:{foreground};font-family:'JetBrains Mono';font-size:12px;}}
         .picker-panel {{margin:20px 24px;}}
         .picker-title {{font-size:15px;font-weight:700;}}
         .sign-in-picker .cursor {{font-size:14px;}}
         .picker-description {{font-size:13px;line-height:18px;color:{dim};}}
         button.picker-browser {{min-height:42px;padding:0 14px;border-radius:6px;font-weight:400;color:{foreground};background:mix({background},{control},0.35);border:1px solid alpha({active},0.35);}}
         button.picker-browser:hover {{border-color:alpha({active},0.7);}}
         button.picker-browser.selected {{background:mix({background},{control},0.8);border-color:{active};}}
         .picker-radio {{min-width:6px;min-height:6px;padding:2px;border:2px solid {dim};border-radius:999px;}}
         .picker-radio-dot {{min-width:6px;min-height:6px;border-radius:999px;}}
         .selected .picker-radio {{border-color:{accent};}}
         .selected .picker-radio-dot {{background:{accent};}}
         .picker-tag {{padding:1px 7px;border:1px solid alpha({accent},0.65);border-radius:999px;color:{blue_text};font-size:11px;}}
         entry.picker-filter {{min-height:34px;padding:0 12px;border:1px solid alpha({foreground},0.4);border-radius:6px;background:alpha({foreground},0.04);color:{foreground};box-shadow:none;outline:none;}}
         entry.picker-filter:focus-within {{border-color:{accent};}}
         entry.picker-filter image {{-gtk-icon-size:13px;color:{dim};margin-right:10px;}}
         entry.picker-filter placeholder {{color:{dim};}}
         .picker-list {{border:1px solid {border};border-radius:6px;}}
         button.picker-domain {{min-height:39px;padding:0 14px;border:0;border-bottom:1px solid alpha({border},0.6);border-radius:0;font-weight:400;color:{foreground};background:transparent;}}
         button.picker-domain:last-child {{border-bottom:0;}}
         button.picker-domain:hover {{background:alpha({foreground},0.04);}}
         button.picker-domain.picked {{background:alpha({accent},0.10);}}
         .picker-check {{min-width:10px;min-height:10px;border:1.5px solid {dim};border-radius:3px;}}
         .picker-tick {{color:transparent;}}
         .picked .picker-check {{background:{accent};border-color:{accent};}}
         .picked .picker-tick {{color:{ink};}}
         .picked .picker-host {{font-weight:700;}}
         .picker-tnum {{font-feature-settings:'tnum';}}
         .picker-list-note {{margin:12px 14px;}}
         .picker-footnote {{line-height:18px;color:{dim};}}
         .picker-footnote.imported, .picker-footnote.failed, .picker-reason {{color:{foreground};}}
         button.picker-cta {{padding:0 22px;border:0;background:{accent};color:{ink};}}
         button.picker-cta:hover {{background:mix({accent},{foreground},0.15);}}
         button.picker-cta:disabled {{background:alpha({accent},0.35);color:{ink};}}
         window.footer button.secondary:disabled {{color:alpha({foreground},0.45);border-color:alpha({foreground},0.2);}}",
        background = theme.background,
        foreground = theme.foreground,
        dim = theme.dim,
        accent = theme.accent,
        border = theme.border,
        control = theme.control,
        active = theme.active_border,
        blue_text = theme.blue_text,
        ink = theme.ink,
    )
}

pub fn install_style() {
    let t = super::theme::load();
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&format!("window.footer {{ background: {}; color: {}; font-family: 'JetBrains Mono'; font-size: 12px; border: 2px solid {}; border-radius: 0 0 8px 8px; }} .dim {{color:{};}} .hint {{color:{};}} .value {{font-weight:700; font-feature-settings: 'tnum';}} button {{background:alpha({},0.10);color:{};border:1px solid {};border-radius:8px;font-weight:700;padding:0 18px;}} button:hover,.footer-actions.hinted button.take-control {{background:alpha({},0.22);}} window.hover-surface {{background:black;}} .card-edge {{border:2px solid {border};border-bottom:0;border-radius:8px 8px 0 0;}} .tick {{min-width:10px;min-height:10px;border-radius:2px;}} .tick.passed {{background:{};}} .tick.failed {{background:{};}} .tick.skipped {{border:1px solid {};color:{};}} .tick.unmarked {{border:1px solid {};}} .tick.in-progress {{border:1px solid {dim};outline:1px solid {accent};outline-offset:2px;background-image:radial-gradient(circle closest-side, {accent} 2px, transparent 2px);}}",t.background,t.foreground,t.border,t.dim,t.accent,t.accent,t.accent,t.accent,t.accent,t.green,t.red,t.yellow,t.yellow,t.dim, border=t.border, accent=t.accent, dim=t.dim));
    let controls = gtk::CssProvider::new();
    controls.load_from_data(&format!(
        "window.needs-you {{border-left-color:{orange};border-right-color:{orange};border-bottom-color:{orange};}}
         .needs-you .card-edge {{border-color:{orange};}}
         .needs-you .state {{color:{orange};}}
         .needs-you button {{background:{orange};color:{ink};}}
         .needs-you button.secondary {{background:alpha({foreground},0.04);color:{foreground};border:1px solid alpha({foreground},0.4);}}
         window.footer.takeover {{background:{control};border-left-color:{active};border-right-color:{active};border-bottom-color:{active};}}
         .takeover .card-edge {{border-color:{active};}}
         .takeover .state, .hand-back .state {{color:{blue_text};}}
         window.footer.paused {{background:{background};border-left-color:{yellow};border-right-color:{yellow};border-bottom-color:{yellow};}}
         .paused .card-edge {{border-color:{yellow};}}
         .paused .state {{color:{yellow};}}
         button.done {{background:{accent};color:{ink};}}
         .keycap {{border:1px solid {border};border-radius:4px;padding:4px;}}
         window.paused-surface {{background:alpha({ink},0.55);}}
         .paused-panel {{background:{background};color:{foreground};font-family:'JetBrains Mono';font-size:13px;border:2px solid {yellow};border-radius:8px;padding:20px 28px;}}
         .paused-title {{color:{yellow};font-size:15px;font-weight:700;}}
         window.footer button.checked-toggle {{
             background:transparent;color:{foreground};border:1px solid transparent;border-radius:6px;
             font-weight:400;padding:8px 10px;margin:-9px -10px;
         }}
         window.footer button.checked-toggle:hover, window.footer button.checked-toggle.open {{
             background:mix({background},{accent},0.08);border-color:mix({accent},{background},0.14);
         }}",
        orange = t.orange,
        ink = t.ink,
        control = t.control,
        active = t.active_border,
        blue_text = t.blue_text,
        background = t.background,
        yellow = t.yellow,
        accent = t.accent,
        border = t.border,
        foreground = t.foreground,
    ));
    let rail_style = gtk::CssProvider::new();
    rail_style.load_from_data(&super::rail_style::style(&t));
    let end_style = gtk::CssProvider::new();
    end_style.load_from_data(&style(&t));
    let picker_style = gtk::CssProvider::new();
    picker_style.load_from_data(&self::picker_style(&t));
    // GTK breaks ties between equal-priority providers by the order they were added, so `controls` goes last.
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &end_style,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &rail_style,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &picker_style,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &controls,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
