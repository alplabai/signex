//! A full-window surface hides the editor canvas, so the canvas's bars,
//! pills and in-place editors are neither drawn nor pressed over it, and
//! they come back as they were when the surface is left (#4039).

use std::path::PathBuf;

use super::tests::{FOCUS, app_with_focus, surface};
use crate::app::view::overlay_id::OverlayId;
use crate::app::{Signex, TabInfo, TabKind};
use crate::extension::points::FullWindowSurfaceKind;

/// The app with `FOCUS` installed and a sheet open in the main window.
fn app_on_a_sheet() -> (Signex, iced::window::Id) {
    let (mut app, _) = app_with_focus();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let sheet = PathBuf::from("main.snxsch");
    app.document_state.tabs.push(TabInfo {
        title: "main".to_string(),
        path: sheet.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    let engine =
        signex_engine::Engine::new(signex_types::schematic::SchematicSheet::default()).unwrap();
    app.document_state.engines.insert(sheet.clone(), engine);
    app.document_state.active_path = Some(sheet);
    (app, main)
}

const ON_A_SHEET: [OverlayId; 2] = [OverlayId::SchematicActiveBar, OverlayId::CanvasZoomPill];

#[test]
fn the_canvas_bars_are_not_built_over_a_surface_and_return_when_it_is_left() {
    let (mut app, main) = app_on_a_sheet();
    for id in ON_A_SHEET {
        assert_eq!(app.overlay_layer_count(id, main), 1, "{id:?} on the sheet");
    }
    let _ = app.update(surface(&app, FOCUS).enter_message());
    assert!(app.surface_covers_canvas(main));
    for id in ON_A_SHEET {
        assert_eq!(
            app.overlay_layer_count(id, main),
            0,
            "{id:?} over the surface"
        );
    }
    let _ = app.update(FullWindowSurfaceKind::leave_message());
    assert!(!app.surface_covers_canvas(main));
    for id in ON_A_SHEET {
        assert_eq!(
            app.overlay_layer_count(id, main),
            1,
            "{id:?} back on the sheet"
        );
    }
}

/// Another window keeps its documents and so its canvas bars.
#[test]
fn a_surface_covers_the_main_window_only() {
    let (mut app, _) = app_on_a_sheet();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    assert!(!app.surface_covers_canvas(iced::window::Id::unique()));
}

/// The schematic's, the board's and the footprint and symbol editors'
/// canvas overlays all count as canvas overlays; a dialog does not.
#[test]
fn every_editor_canvas_overlay_is_gated() {
    for id in [
        OverlayId::SchematicActiveBar,
        OverlayId::CanvasZoomPill,
        OverlayId::CanvasOrientation,
        OverlayId::PcbActiveBar,
        OverlayId::FootprintActiveBar,
        OverlayId::FootprintContextMenu,
        OverlayId::FootprintMoveBy,
        OverlayId::FootprintAlign,
        OverlayId::SymbolEditorActiveBar,
        OverlayId::SymbolMoveBy,
        OverlayId::SymbolContextMenu,
        OverlayId::TextEdit,
        OverlayId::PlacementPaused,
        OverlayId::ActiveBarMenu,
        OverlayId::GridPicker,
        OverlayId::ZoomPresets,
    ] {
        assert!(id.is_canvas_overlay(), "{id:?}");
    }
    for id in [
        OverlayId::ErrorNotice,
        OverlayId::AgentApproval,
        OverlayId::PanelList,
    ] {
        assert!(!id.is_canvas_overlay(), "{id:?}");
    }
}
