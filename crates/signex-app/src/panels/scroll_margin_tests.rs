//! A dock panel body ends, at the right, one side inset plus the scrollbar's
//! room in from the panel edge, whether or not the bar shows (Caner,
//! 2026-12-03, #3473, #3480): nothing runs under the bar and nothing moves
//! when it appears. Every dock panel, at the default and the narrowest dock
//! width, in Graphite Light and Dark, in a window short enough that the body
//! scrolls and in one tall enough that it does not.

use std::path::PathBuf;

use iced::Size;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::components_panel::details::symbol_canvas::SheetGrid;
use super::components_panel::details::{ComponentDetails, view as details_view};
use super::{ALL_PANELS, PanelKind, view_panel};
use crate::dock::{DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH};
use crate::kit::metrics::{PANE_SCROLL_ROOM, PANEL_SIDE_INSET};
use crate::layout_probe::{lay_out_scrollables, lay_out_texts};
use crate::library::state::{ComponentsPanelRowKey, ComponentsPanelState};
use crate::render_config::GridStyle;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WIDTHS: [f32; 2] = [DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH];
/// Short enough that every body scrolls, and tall enough that none does.
const HEIGHTS: [f32; 2] = [120.0, 1600.0];

/// Slack for the rounding of the fractional insets.
const EPSILON: f32 = 0.5;

/// Panels the dock draws elsewhere: the Components and Library panels have
/// their own views, the Output Jobs panel opens as a tab.
fn is_drawn_here(kind: PanelKind) -> bool {
    !matches!(
        kind,
        PanelKind::Components
            | PanelKind::Library
            | PanelKind::SchLibrary
            | PanelKind::FootprintLibrary
            | PanelKind::OutputJobs
            | PanelKind::Extension(_)
    )
}

/// How many text boxes of `laid` that sit in a vertical scroller of the
/// view cross the content edge, and how many were checked.
fn crossings(
    scrolls: &[crate::layout_probe::LaidOutScroll],
    texts: &[crate::layout_probe::LaidOutText],
) -> (Vec<String>, usize) {
    let mut crossed = Vec::new();
    let mut checked = 0;
    for scroll in scrolls {
        // A sideways scroller holds content wider than its viewport.
        if scroll.max_x() > EPSILON {
            continue;
        }
        let edge = scroll.bounds.x + scroll.bounds.width - PANEL_SIDE_INSET - PANE_SCROLL_ROOM;
        for text in texts {
            if !scroll.bounds.contains(text.bounds.center()) {
                continue;
            }
            checked += 1;
            if text.bounds.x + text.bounds.width > edge + EPSILON {
                crossed.push(format!("{:?} ends at {}", text.text, text.bounds.x + text.bounds.width));
            }
        }
    }
    (crossed, checked)
}

#[test]
fn no_dock_panel_body_runs_into_the_scrollbar_room() {
    let (app, _boot) = crate::app::Signex::new();
    let mut checked = 0;
    for id in THEMES {
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.tokens = theme_tokens(id);
        for &kind in ALL_PANELS.iter().filter(|k| is_drawn_here(**k)) {
            for width in WIDTHS {
                for height in HEIGHTS {
                    let window = Size::new(width, height);
                    let scrolls = lay_out_scrollables(view_panel(kind, &ctx), window);
                    let texts = lay_out_texts(view_panel(kind, &ctx), window);
                    let (crossed, seen) = crossings(&scrolls, &texts);
                    assert!(
                        crossed.is_empty(),
                        "{kind:?} {id:?} {width}x{height}: {crossed:?}"
                    );
                    checked += seen;
                }
            }
        }
    }
    assert!(checked > 0, "no text was laid out in a panel scroller");
}

/// The Components details pane with a part selected: the card, the notes and
/// the parameter table all end at the same place, scrolling or not.
#[test]
fn the_components_details_keep_clear_of_the_scrollbar_room() {
    let mut panel = ComponentsPanelState::default();
    panel.selected = Some(ComponentsPanelRowKey {
        library_path: PathBuf::from("Lib.snxlib"),
        table: "parts".into(),
        row_id: signex_library::RowId(uuid::Uuid::from_u128(1)),
    });
    panel.details.loaded = Some(Box::new(ComponentDetails {
        internal_pn: "IC-1".into(),
        class: "IC".into(),
        lifecycle: "Released".into(),
        state: signex_library::LifecycleState::Released,
        manufacturer: "Maker".into(),
        mpn: "MPN-1".into(),
        description: "A part with a description long enough to wrap in a narrow dock".into(),
        has_footprint_ref: false,
        symbol_unbound: true,
        footprint_unbound: true,
        symbol: None,
        footprint: None,
        default_footprint: None,
        alternate_footprints: Vec::new(),
        parameters: (0..12)
            .map(|n| (format!("Param {n}"), format!("Value {n}")))
            .collect(),
        notes: (0..6).map(|n| format!("Note number {n}")).collect(),
    }));
    let i18n = I18n::en_us();
    let grid = SheetGrid {
        visible: true,
        pitch_mm: 2.54,
        style: GridStyle::Dots,
    };
    let mut checked = 0;
    for id in THEMES {
        let tokens = theme_tokens(id);
        let colors = canvas_colors(id);
        for width in WIDTHS {
            for height in HEIGHTS {
                let window = Size::new(width, height);
                let build = || details_view(&panel, None, &tokens, &colors, grid, 1.0, &i18n);
                let scrolls = lay_out_scrollables(build(), window);
                let texts = lay_out_texts(build(), window);
                let (crossed, seen) = crossings(&scrolls, &texts);
                assert!(
                    crossed.is_empty(),
                    "{id:?} {width}x{height}: {crossed:?}"
                );
                checked += seen;
            }
        }
    }
    assert!(checked > 0, "no text was laid out in the details scroller");
}
