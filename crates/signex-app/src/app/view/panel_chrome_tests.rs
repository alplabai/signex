//! #3480: a panel is drawn by `kit::panel` wherever it sits, so the same
//! panel docked and in its own window has the same title, body and tab
//! insets, in Graphite Light and Dark.

use crate::app::Signex;
use crate::app::state::WindowKind;
use crate::diagnostics::{DiagnosticEntry, DiagnosticLevel};
use crate::dock::PanelPosition;
use crate::kit::metrics::{PANEL_TABS_HEIGHT, PANEL_TITLE_HEIGHT, PANEL_TITLE_PAD_LEFT};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::panels::PanelKind;
use signex_types::theme::{ThemeId, theme_tokens};

const WINDOW: iced::Size = iced::Size::new(320.0, 600.0);

fn diagnostic(id: u64) -> DiagnosticEntry {
    DiagnosticEntry {
        id,
        level: DiagnosticLevel::Info,
        code: "SIGNEX-LIBRARY".into(),
        message: format!("Library table {id} loaded"),
        at: chrono::Utc::now(),
        link: None,
        document: None,
        object: None,
    }
}

/// The Messages panel docked in the right region, and the same panel in a
/// borderless detached window, both laid out in `WINDOW`; the panel's name.
fn docked_and_detached(id: ThemeId) -> (Vec<LaidOutText>, Vec<LaidOutText>, String) {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _boot) = Signex::new();
    let kind = PanelKind::Messages;
    app.document_view.panel_ctx.tokens = theme_tokens(id);
    app.document_view.panel_ctx.diagnostics_level = "info".into();
    app.document_view.panel_ctx.diagnostics = (1..=4).map(diagnostic).collect();
    app.document_view.dock.close_panel(kind);
    app.document_view
        .dock
        .show_panel_at(PanelPosition::Right, kind);
    let name = signex_i18n::t!(app.ui_state.i18n, kind.message()).to_string();
    let docked = lay_out_texts(
        app.document_view.dock.view_region(
            PanelPosition::Right,
            &app.document_view.panel_ctx,
            &app.library,
            &app.extensions,
            app.sheet_grid(),
        ),
        WINDOW,
    );
    let window = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(window, WindowKind::DetachedPanel(kind));
    app.ui_state.borderless_dialog_windows.insert(window);
    let detached = lay_out_texts(app.view(window), WINDOW);
    (docked, detached, name)
}

/// The texts between the title bar and the tab strip: the panel's body.
fn body(texts: &[LaidOutText]) -> Vec<&LaidOutText> {
    texts
        .iter()
        .filter(|t| {
            t.bounds.y >= PANEL_TITLE_HEIGHT
                && t.bounds.y + t.bounds.height <= WINDOW.height - PANEL_TABS_HEIGHT
        })
        .collect()
}

/// The title starts at the kit's title inset, and every body line sits where
/// it does in the other window.
#[test]
fn a_docked_panel_and_the_same_panel_detached_share_their_insets() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (docked, detached, name) = docked_and_detached(id);
        let title = |texts: &[LaidOutText]| {
            texts
                .iter()
                .find(|t| t.text == name && t.bounds.y < PANEL_TITLE_HEIGHT)
                .map(|t| t.bounds)
                .unwrap_or_else(|| panic!("{id:?}: no title {name:?} in {texts:#?}"))
        };
        let (a, b) = (title(&docked), title(&detached));
        assert!(
            (a.x - PANEL_TITLE_PAD_LEFT).abs() < 0.5,
            "{id:?}: docked {a:?}"
        );
        assert!(
            (b.x - PANEL_TITLE_PAD_LEFT).abs() < 0.5,
            "{id:?}: detached {b:?}"
        );
        assert!((a.y - b.y).abs() < 0.5, "{id:?}: {a:?} vs {b:?}");

        let docked_body = body(&docked);
        assert!(!docked_body.is_empty(), "{id:?}: the docked body has text");
        // Twins are matched in order: the same text can appear twice (the
        // level chips' zero counts), and the first match would pair the
        // second one with the wrong chip.
        let detached_body = body(&detached);
        assert_eq!(detached_body.len(), docked_body.len(), "{id:?}");
        for (line, twin) in docked_body.into_iter().zip(detached_body) {
            assert_eq!(twin.text, line.text, "{id:?}: the same line in both");
            assert!(
                (twin.bounds.x - line.bounds.x).abs() < 0.5
                    && (twin.bounds.y - line.bounds.y).abs() < 0.5
                    && (twin.bounds.width - line.bounds.width).abs() < 0.5,
                "{id:?}: {:?} docked {:?} detached {:?}",
                line.text,
                line.bounds,
                twin.bounds
            );
        }
    }
}

/// The docked panel's tab strip is the kit's: the last strip-height band of
/// the region, under the body.
#[test]
fn the_docked_tab_strip_is_the_kit_strip_under_the_body() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (docked, _detached, name) = docked_and_detached(id);
        let tab = docked
            .iter()
            .find(|t| t.text == name && t.bounds.y >= PANEL_TITLE_HEIGHT)
            .unwrap_or_else(|| panic!("{id:?}: no tab {name:?} in {docked:#?}"));
        assert!(
            tab.bounds.y >= WINDOW.height - PANEL_TABS_HEIGHT - 0.5
                && tab.bounds.y + tab.bounds.height <= WINDOW.height + 0.5,
            "{id:?}: the tab is at {:?}",
            tab.bounds
        );
    }
}
