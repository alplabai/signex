//! The built-in default dock layout (#3479 D6, built in #3515): a fresh
//! profile boots into the mockup's panels, docks and order; a saved layout
//! boots exactly as it was stored and no editor tab reseeds it; Window ▸
//! Layouts ▸ Reset touches only a built-in layout, never the default.

use std::path::PathBuf;

use signex_i18n::t;
use signex_types::pcb::PcbBoard;
use signex_types::theme::ThemeId;
use uuid::Uuid;

use crate::app::Signex;
use crate::dock::{DockLayoutSnapshot, PanelPosition};
use crate::panels::PanelKind;
use crate::workspace_layouts::{
    BuiltinLayout, Captured, LayoutId, WorkspaceLayoutMsg, WorkspaceLayoutsStore,
};

/// The window size a fresh boot starts at.
const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);

fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({ "uuid": Uuid::from_u128(1) })).expect("a board")
}

/// Open a board in front and refresh the panels, as opening it does.
fn open_board(app: &mut Signex) {
    app.open_pcb_tab(
        PathBuf::from("d6_default.snxpcb"),
        "d6_default".into(),
        board(),
    );
    app.refresh_panel_ctx();
}

fn panels(app: &Signex, position: PanelPosition) -> Vec<PanelKind> {
    app.document_view.dock.panel_kinds(position).to_vec()
}

/// A fresh profile (no `prefs.json`): the schematic default is left
/// Projects / Components / Navigator, right Properties, bottom Messages /
/// ERC in the short Graphite bottom dock. The first board tab completes the
/// mockup's board layout: right Properties / Layers / PCB (mockup row 93,
/// group-pcb:1048), bottom Messages / ERC / DRC (mockup row 86,
/// group-annot-valid:1465), with Properties and Messages in front.
#[test]
fn a_fresh_profile_opens_the_mockups_default_dock_layout() {
    let (mut app, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    let left = [
        PanelKind::Projects,
        PanelKind::Components,
        PanelKind::Navigator,
    ];
    assert_eq!(panels(&app, PanelPosition::Left), left);
    assert_eq!(panels(&app, PanelPosition::Right), [PanelKind::Properties]);
    assert_eq!(
        panels(&app, PanelPosition::Bottom),
        [PanelKind::Messages, PanelKind::Erc]
    );
    assert_eq!(
        app.ui_state.bottom_height,
        crate::dock::GRAPHITE_BOTTOM_HEIGHT
    );
    assert_eq!(
        app.ui_state.left_width,
        crate::dock::DEFAULT_LEFT_DOCK_WIDTH
    );
    assert_eq!(
        app.ui_state.right_width,
        crate::dock::DEFAULT_RIGHT_DOCK_WIDTH
    );

    open_board(&mut app);
    assert_eq!(panels(&app, PanelPosition::Left), left);
    assert_eq!(
        panels(&app, PanelPosition::Right),
        [PanelKind::Properties, PanelKind::Layers, PanelKind::PcbNets]
    );
    assert_eq!(
        panels(&app, PanelPosition::Bottom),
        [PanelKind::Messages, PanelKind::Erc, PanelKind::Drc]
    );
    let dock = &app.document_view.dock;
    assert!(dock.is_frontmost(PanelKind::Projects));
    assert!(dock.is_frontmost(PanelKind::Properties));
    assert!(dock.is_frontmost(PanelKind::Messages));
}

/// The x of each of `labels` on one row of texts inside the x range `xs`
/// and above `floor` (the status bar's top): a dock's tab strip, where the
/// labels sit side by side. `None` when no row holds them all.
fn tab_row(
    texts: &[crate::layout_probe::LaidOutText],
    labels: &[String],
    xs: &std::ops::Range<f32>,
    floor: f32,
) -> Option<Vec<f32>> {
    let in_dock = |t: &&crate::layout_probe::LaidOutText, label: &str| {
        t.text.replace(['\u{2068}', '\u{2069}'], "") == label
            && xs.contains(&t.bounds.x)
            && t.bounds.y + t.bounds.height <= floor
    };
    let first = labels.first()?;
    texts
        .iter()
        .filter(|t| in_dock(t, first.as_str()))
        .find_map(|row| {
            labels
                .iter()
                .map(|label| {
                    texts
                        .iter()
                        .find(|t| {
                            in_dock(t, label.as_str()) && (t.bounds.y - row.bounds.y).abs() < 1.0
                        })
                        .map(|t| t.bounds.x)
                })
                .collect()
        })
}

/// Layout probe, Graphite Light and Dark: with a board open in a fresh
/// profile, the right dock draws Properties, Layers, PCB and the bottom dock
/// Messages, ERC, DRC as tabs, left to right.
#[test]
fn the_default_dock_tabs_are_drawn_in_the_mockups_order() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (mut app, _boot) =
            Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
        app.ui_state.first_run_tour_open = false;
        app.ui_state.theme_id = theme;
        app.sync_panel_theme();
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        open_board(&mut app);

        let label = |kind: PanelKind| t!(app.ui_state.i18n, kind.message()).to_string();
        let texts = crate::layout_probe::lay_out_texts(app.view(main), WINDOW);
        let floor = WINDOW.height
            - crate::status_bar::status_bar_height(&app.document_view.panel_ctx.tokens);
        let right = (WINDOW.width - app.ui_state.right_width)..WINDOW.width;
        let middle = app.ui_state.left_width..(WINDOW.width - app.ui_state.right_width);
        for (tabs, region) in [
            (
                [PanelKind::Properties, PanelKind::Layers, PanelKind::PcbNets],
                right,
            ),
            (
                [PanelKind::Messages, PanelKind::Erc, PanelKind::Drc],
                middle,
            ),
        ] {
            let labels: Vec<String> = tabs.iter().map(|kind| label(*kind)).collect();
            let xs = tab_row(&texts, &labels, &region, floor)
                .unwrap_or_else(|| panic!("{theme:?}: no tab row {labels:?} in {region:?}"));
            assert!(
                xs.windows(2).all(|pair| pair[0] < pair[1]),
                "{theme:?}: {tabs:?} at {xs:?}"
            );
        }
    }
}

/// What a user may have saved before #3515: the old default after a board
/// tab (PCB in front on the left, DRC beside Properties, History at the
/// bottom), with widths of their own.
fn saved_before_d6() -> serde_json::Value {
    serde_json::json!({
        "dock": {
            "left": {
                "panels": ["projects", "components", "navigator", "pcb_nets"],
                "collapsed": false,
                "width": 260
            },
            "right": { "panels": ["properties", "drc"], "collapsed": false, "width": 340 },
            "bottom": { "panels": ["messages", "erc", "history"], "collapsed": false },
        }
    })
}

/// A saved layout boots exactly as stored: same panels, order, widths and
/// bottom height as before #3515. Opening a board (and a footprint) does not
/// seed the new default into it, and writing it back gives the same `dock`
/// entry: the stored format has no "default" marker for #3515 to act on.
#[test]
fn a_saved_layout_loads_unchanged() {
    let prefs = saved_before_d6();
    let stored = crate::fonts::read_dock_layout_from(Some(&prefs)).expect("the layout loads");
    let want = DockLayoutSnapshot::capture(&stored);

    let (mut app, _boot) = Signex::new_boxed_from(
        Some(&prefs),
        signex_commands::admission::ConfineRule::desktop(),
    );
    assert_eq!(DockLayoutSnapshot::capture(&app.document_view.dock), want);
    assert_eq!(
        panels(&app, PanelPosition::Bottom),
        [PanelKind::Messages, PanelKind::Erc, PanelKind::History]
    );
    assert_eq!(
        app.ui_state.bottom_height,
        crate::app::state::DEFAULT_BOTTOM_PANEL_HEIGHT
    );
    assert_eq!(app.ui_state.left_width, 260.0);
    assert_eq!(app.ui_state.right_width, 340.0);

    open_board(&mut app);
    assert_eq!(DockLayoutSnapshot::capture(&app.document_view.dock), want);

    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("prefs.json");
    crate::dock::DockLayoutStore::write(
        &crate::fonts::PrefsDockLayoutStore::at(path.clone()),
        &DockLayoutSnapshot::capture(&app.document_view.dock),
    )
    .expect("save the dock layout");
    let text = std::fs::read_to_string(path).expect("read prefs.json");
    let saved: serde_json::Value = serde_json::from_str(&text).expect("prefs.json parses");
    assert_eq!(saved["dock"], prefs["dock"]);
}

/// A workspace-layouts store that writes nowhere.
struct NoWrites;

impl WorkspaceLayoutsStore for NoWrites {
    fn write(&self, _value: &serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}

/// Window ▸ Layouts ▸ Reset acts on the active built-in only. With none
/// active, the fresh default and a saved layout both stay as they are; on
/// an edited Layout built-in it restores that built-in as shipped (mockup
/// row 166), which #3515 does not change. The built-in default dock layout
/// is the first-run one, which no saved arrangement is ever reset to.
#[test]
fn reset_layout_restores_the_built_in_and_leaves_the_default_alone() {
    let reset = || -> crate::app::Message { WorkspaceLayoutMsg::ResetActiveRequested.into() };

    let (mut fresh, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    // No `prefs.json` is touched: the list's writes go to a double.
    let store: std::sync::Arc<dyn WorkspaceLayoutsStore> = std::sync::Arc::new(NoWrites);
    fresh.ui_state.workspace_layouts.store = store;
    let default = DockLayoutSnapshot::capture(&fresh.document_view.dock);
    let _ = fresh.update(reset());
    assert_eq!(
        DockLayoutSnapshot::capture(&fresh.document_view.dock),
        default
    );

    let prefs = saved_before_d6();
    let (mut saved, _boot) = Signex::new_boxed_from(
        Some(&prefs),
        signex_commands::admission::ConfineRule::desktop(),
    );
    let mine = DockLayoutSnapshot::capture(&saved.document_view.dock);
    let _ = saved.update(reset());
    assert_eq!(DockLayoutSnapshot::capture(&saved.document_view.dock), mine);

    let layout = LayoutId::Builtin(BuiltinLayout::Layout);
    let _ = fresh.update(WorkspaceLayoutMsg::ApplyRequested(layout.clone()).into());
    assert!(
        fresh
            .ui_state
            .workspace_layouts
            .layouts
            .update_from_current(
                &layout,
                Captured {
                    dock: Some(default.clone()),
                    split: None,
                    saved_at: "2026-12-03 10:00".into(),
                },
            )
    );
    let _ = fresh.update(reset());
    let shipped = crate::workspace_layouts::builtins::shipped_dock(BuiltinLayout::Layout);
    for position in [
        PanelPosition::Left,
        PanelPosition::Right,
        PanelPosition::Bottom,
    ] {
        let region = match position {
            PanelPosition::Left => &shipped.left,
            PanelPosition::Right => &shipped.right,
            PanelPosition::Bottom => &shipped.bottom,
        };
        assert_eq!(panels(&fresh, position), region.panels, "{position:?}");
    }
}
