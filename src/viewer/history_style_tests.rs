use super::style;
use crate::viewer::theme::parse;

fn sample_theme() -> crate::viewer::theme::Theme {
    parse(
        "background = '#193e58'\n\
         foreground = '#eee2cc'\n\
         darker_background = '#12334b'\n\
         dark_foreground = '#c9c2b6'\n\
         accent = '#77baf3'\n\
         hyprland_inactive_border = '#316184'\n\
         green = '#a9c972'\n\
         red = '#ff8e7c'\n\
         yellow = '#ebcf70'",
    )
}

fn rules<'a>(css: &'a str, selector: &str) -> Vec<&'a str> {
    css.split('}')
        .filter_map(|block| {
            let (head, body) = block.split_once('{')?;
            let matched = head.split(',').any(|part| part.trim() == selector);
            matched.then_some(body.trim())
        })
        .collect()
}

fn declarations(css: &str, selector: &str) -> String {
    rules(css, selector).join(" ")
}

#[test]
fn history_window_uses_translucent_background_without_dark_backdrop() {
    let css = style(&sample_theme());
    let window = declarations(&css, "window.history");
    assert!(
        window.contains("background:alpha(#193e58,0.88);"),
        "expected translucent background in: {window}"
    );
    assert!(
        !css.contains("shade("),
        "did not expect opaque shade backdrop in CSS"
    );
}

#[test]
fn root_and_panes_have_no_outer_margin_card_background_border_or_radius() {
    let css = style(&sample_theme());
    assert!(
        rules(&css, ".history-root").is_empty(),
        "expected no .history-root margin rule"
    );
    assert!(
        rules(&css, ".history-pane").is_empty(),
        "expected no .history-pane card rule"
    );
}

#[test]
fn list_pane_has_translucent_tint_and_vertical_hairline_divider() {
    let css = style(&sample_theme());
    let list = declarations(&css, ".history-list");
    assert!(
        list.contains("background:alpha(#12334b,0.25);"),
        "expected darker translucent tint on list pane: {list}"
    );
    assert!(
        list.contains("border-right:1px solid alpha(#eee2cc,0.16);"),
        "expected 1px vertical hairline divider on list pane: {list}"
    );
    assert!(
        !list.contains("border-width:"),
        "did not expect outer border-width on list pane: {list}"
    );
}

#[test]
fn detail_pane_is_transparent_and_clears_the_close_button() {
    let css = style(&sample_theme());
    let detail = declarations(&css, ".history-detail");
    assert!(
        detail.contains("background:transparent;"),
        "expected transparent detail pane: {detail}"
    );
    assert!(
        detail.contains("padding:44px 28px 24px;"),
        "expected top clearance for the 12px-inset 32px close button: {detail}"
    );
}

#[test]
fn scrollable_areas_inside_history_stay_transparent() {
    let css = style(&sample_theme());
    for selector in [".history scrolledwindow", ".history viewport"] {
        let decls = declarations(&css, selector);
        assert!(
            decls.contains("background:transparent;"),
            "expected transparent background for {selector}: {decls}"
        );
    }
}

#[test]
fn selected_rows_hover_and_active_chips_use_translucent_accent() {
    let css = style(&sample_theme());
    for selector in [
        "button.history-row.selected",
        "button.history-chip.on",
        "button.history-row:hover",
    ] {
        let decls = declarations(&css, selector);
        assert!(
            decls.contains("background:alpha(#77baf3,0.12);"),
            "expected translucent accent fill for {selector}: {decls}"
        );
        assert!(
            !decls.contains("mix("),
            "did not expect opaque mix() for {selector}: {decls}"
        );
    }
    for selector in ["button.history-row.selected", "button.history-chip.on"] {
        let decls = declarations(&css, selector);
        assert!(
            decls.contains("border-color:alpha(#77baf3,0.65);"),
            "expected translucent accent border for {selector}: {decls}"
        );
    }
}

#[test]
fn close_button_uses_dismiss_cross_style() {
    let css = style(&sample_theme());
    assert!(
        rules(&css, "button.history-close").is_empty(),
        "expected old button.history-close rule to be removed"
    );
    let dismiss = declarations(&css, "button.dismiss");
    assert!(
        dismiss.contains("background:transparent;"),
        "expected transparent dismiss button: {dismiss}"
    );
    assert!(
        dismiss.contains("min-width:32px;") && dismiss.contains("min-height:32px;"),
        "expected 32px square dismiss button: {dismiss}"
    );
    assert!(
        dismiss.contains("border-radius:6px;"),
        "expected 6px radius dismiss button: {dismiss}"
    );
    let hover = declarations(&css, "button.dismiss:hover");
    assert!(
        hover.contains("background:alpha(#eee2cc,0.10);"),
        "expected dismiss hover tint: {hover}"
    );
}
