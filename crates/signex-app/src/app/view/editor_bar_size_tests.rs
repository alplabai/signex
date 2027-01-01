//! #2710: the footprint and symbol editors' Active Bars and their dropdowns
//! draw at the Active bar size the preferences hold, through the overlays
//! `view` mounts. A wheel probe under the bar (standing for the canvas)
//! finds the drawn bar's edge, as in `editor_bar_wheel_tests`.

use std::path::PathBuf;

use iced::mouse::ScrollDelta;
use iced::{Element, Point, Size};
use signex_types::theme::ThemeId;

use super::*;
use crate::active_bar::{ActiveBarSize, bar_top_margin, symbol_editor_bar_drop};
use crate::app::{FootprintDocument, SymbolDocument, TabInfo, TabKind};
use crate::canvas::CanvasEvent;
use crate::layout_probe::{lay_out_texts, messages_on_scroll_at};
use crate::library::editor::footprint::FpActiveBarMenu;
use crate::library::editor::symbol::SymActiveBarMenu;

const WINDOW: Size = Size::new(1400.0, 900.0);

/// An app showing an empty footprint or symbol editor, with its bar at
/// `size`.
fn app_showing(kind: fn(PathBuf) -> TabKind, size: ActiveBarSize) -> (Signex, iced::window::Id) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.theme_id = ThemeId::GraphiteLight;
    app.ui_state.preferences_draft_theme = ThemeId::GraphiteLight;
    app.sync_panel_theme();
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.active_bar_size = size;
    let path = PathBuf::from("bar-size.snxlib-file");
    app.document_state.tabs.push(TabInfo {
        title: "e".into(),
        path: path.clone(),
        project_id: None,
        kind: kind(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    match kind(path.clone()) {
        TabKind::FootprintEditor(_) => {
            let file = signex_library::FootprintFile::from_footprint(
                signex_library::Footprint::empty("f"),
            );
            app.document_state
                .footprint_editors
                .insert(path.clone(), FootprintDocument::new(path, file));
        }
        _ => {
            let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
            app.document_state
                .symbol_editors
                .insert(path.clone(), SymbolDocument::new(path, file));
        }
    }
    (app, main)
}

/// The probe under the overlays: it publishes `ViewMoved` for a wheel that
/// reaches it.
fn canvas_probe<'a>() -> Element<'a, Message> {
    iced::widget::mouse_area(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_scroll(|_| Message::CanvasEvent(CanvasEvent::ViewMoved))
    .boxed()
}

fn wheel_reaches_probe(overlays: Vec<Element<'_, Message>>, at: Point) -> bool {
    let mut layers = vec![canvas_probe()];
    layers.extend(overlays);
    let stack = iced::widget::Stack::with_children(layers).boxed();
    messages_on_scroll_at(stack, WINDOW, at, ScrollDelta::Lines { x: 0.0, y: 1.0 })
        .iter()
        .any(|m| matches!(m, Message::CanvasEvent(CanvasEvent::ViewMoved)))
}

/// Window y of the bar's top edge, `drop` px below the bar margin.
fn bar_top(app: &Signex, drop: f32) -> f32 {
    app.canvas_bounds().y + bar_top_margin() + drop
}

/// Window y just above the bottom edge of a bar drawn at `size`, below the
/// bottom edge of every smaller bar.
fn just_inside_bottom(top: f32, size: ActiveBarSize) -> f32 {
    top + size.metrics().bar_height() - 2.0
}

/// The topmost text of the dropdown overlay (the second layer the editor's
/// bar overlay pushes).
fn dropdown_top_text(mut overlays: Vec<Element<'_, Message>>) -> f32 {
    assert_eq!(overlays.len(), 2, "the bar and its open dropdown");
    let dropdown = overlays.remove(1);
    lay_out_texts(dropdown, WINDOW)
        .iter()
        .map(|text| text.bounds.y)
        .fold(f32::INFINITY, f32::min)
}

/// The bar of `kind` at each size stops the wheel down to its own bottom
/// edge and no further: the drawn bar has the height of its size.
fn assert_the_drawn_bar_grows(kind: fn(PathBuf) -> TabKind, overlays: OverlaysOf) {
    for size in ActiveBarSize::ALL {
        let (app, main) = app_showing(kind, size);
        let top = bar_top(&app, drop_of(&app, kind));
        let x = WINDOW.width / 2.0;
        for probe in ActiveBarSize::ALL {
            let at = Point::new(x, just_inside_bottom(top, probe));
            let on_bar = probe.metrics().bar_height() <= size.metrics().bar_height();
            assert_eq!(
                !wheel_reaches_probe(overlays(&app, main), at),
                on_bar,
                "{size:?} bar, probed at the {probe:?} bar's bottom edge"
            );
        }
    }
}

type OverlaysOf = for<'a> fn(&'a Signex, iced::window::Id) -> Vec<Element<'a, Message>>;

fn footprint_overlays(app: &Signex, window: iced::window::Id) -> Vec<Element<'_, Message>> {
    app.footprint_active_bar_overlay(window)
}

fn symbol_overlays(app: &Signex, window: iced::window::Id) -> Vec<Element<'_, Message>> {
    app.symbol_editor_active_bar_overlay(window)
}

/// The symbol editor's bar sits below its own toolbar strip.
fn drop_of(app: &Signex, kind: fn(PathBuf) -> TabKind) -> f32 {
    match kind(PathBuf::new()) {
        TabKind::SymbolEditor(_) => symbol_editor_bar_drop(&app.document_view.panel_ctx.tokens),
        _ => 0.0,
    }
}

/// Each size's dropdown opens below its own bar, and lower by at least as
/// much as the bar grew.
fn assert_the_dropdown_opens_below_its_bar(
    kind: fn(PathBuf) -> TabKind,
    open: fn(&mut Signex),
    overlays: OverlaysOf,
) {
    let tops: Vec<(ActiveBarSize, f32)> = ActiveBarSize::ALL
        .into_iter()
        .map(|size| {
            let (mut app, main) = app_showing(kind, size);
            open(&mut app);
            let bar_bottom = bar_top(&app, drop_of(&app, kind)) + size.metrics().bar_height();
            let text = dropdown_top_text(overlays(&app, main));
            assert!(
                text >= bar_bottom,
                "{size:?}: a row at {text} under the bar ending at {bar_bottom}"
            );
            (size, text)
        })
        .collect();
    for pair in tops.windows(2) {
        let [(smaller, low), (larger, high)] = pair else {
            unreachable!("windows of two");
        };
        let grown = larger.metrics().bar_height() - smaller.metrics().bar_height();
        assert!(
            high - low >= grown,
            "{larger:?} rows at {high}, {smaller:?} at {low}: the bar grew {grown}"
        );
    }
}

fn open_footprint_shapes(app: &mut Signex) {
    let path = PathBuf::from("bar-size.snxlib-file");
    app.document_state
        .footprint_editors
        .get_mut(&path)
        .expect("the editor")
        .gui
        .state
        .active_bar_menu = Some(FpActiveBarMenu::Shapes);
}

fn open_symbol_shapes(app: &mut Signex) {
    let path = PathBuf::from("bar-size.snxlib-file");
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .expect("the editor")
        .gui
        .active_bar_menu = Some(SymActiveBarMenu::Shapes);
}

#[test]
fn the_footprint_bar_draws_at_every_active_bar_size() {
    assert_the_drawn_bar_grows(TabKind::FootprintEditor, footprint_overlays);
}

#[test]
fn the_footprint_dropdown_opens_below_the_bar_of_every_size() {
    assert_the_dropdown_opens_below_its_bar(
        TabKind::FootprintEditor,
        open_footprint_shapes,
        footprint_overlays,
    );
}

#[test]
fn the_symbol_bar_draws_at_every_active_bar_size() {
    // #4135: boots with no other test's saved dock or bar size.
    let _scope = crate::test_scope::TestScope::begin();
    assert_the_drawn_bar_grows(TabKind::SymbolEditor, symbol_overlays);
}

#[test]
fn the_symbol_dropdown_opens_below_the_bar_of_every_size() {
    assert_the_dropdown_opens_below_its_bar(
        TabKind::SymbolEditor,
        open_symbol_shapes,
        symbol_overlays,
    );
}
