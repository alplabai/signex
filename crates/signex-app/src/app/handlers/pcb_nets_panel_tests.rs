//! The PCB panel through `Signex::update` (mockup rows 7 and 106).

use std::path::Path;

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, OverlayMsg, Signex};
use crate::dock::DockMessage;
use crate::panels::{PanelKind, PanelMsg, PcbPanelMode, PcbPanelMsg};

fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "VCC"}],
    }))
    .expect("a board")
}

fn app_on_board(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.open_pcb_tab(dir.join("board.snxpcb"), "board".into(), board());
    app.refresh_panel_ctx();
    app
}

fn click(app: &mut Signex, net: &str) {
    let msg = PcbPanelMsg::NetClicked(net.to_owned());
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPanel(msg))));
}

fn bright(app: &Signex) -> Option<String> {
    let query = &app.interaction_state.pcb_query;
    query.net_highlight.as_ref().map(|h| h.name.clone())
}

#[test]
fn a_net_click_selects_and_highlights_and_a_second_click_clears_both() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_board(dir.path());
    click(&mut app, "GND");
    let selected = || Some("GND".to_owned());
    assert_eq!(app.document_view.panel_ctx.pcb_panel.selected, selected());
    assert_eq!(bright(&app), selected());
    click(&mut app, "VCC");
    assert_eq!(bright(&app).as_deref(), Some("VCC"), "the highlight moves");
    click(&mut app, "VCC");
    assert_eq!(app.document_view.panel_ctx.pcb_panel.selected, None);
    assert_eq!(bright(&app), None);
}

#[test]
fn the_mode_survives_a_context_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_board(dir.path());
    let msg = PcbPanelMsg::ModePicked(PcbPanelMode::NetClasses);
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPanel(msg))));
    app.refresh_panel_ctx();
    assert_eq!(
        app.document_view.panel_ctx.pcb_panel.mode,
        PcbPanelMode::NetClasses
    );
}

#[test]
fn net_classes_on_a_board_opens_the_pcb_panel_in_that_mode() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_board(dir.path());
    app.document_view.dock.close_panel(PanelKind::PcbNets);
    let _ = app.update(Message::Overlay(OverlayMsg::OpenPanel(
        PanelKind::NetClasses,
    )));
    assert!(app.document_view.dock.locate(PanelKind::PcbNets).is_some());
    assert!(
        app.document_view
            .dock
            .locate(PanelKind::NetClasses)
            .is_none()
    );
    assert_eq!(
        app.document_view.panel_ctx.pcb_panel.mode,
        PcbPanelMode::NetClasses
    );
}

/// Mockup row 8: a detached PCB panel window shows the mode the docked
/// panel is in, and follows a mode change.
#[test]
fn a_detached_pcb_panel_follows_the_docked_panels_mode() {
    use crate::app::state::WindowKind;
    const WINDOW: iced::Size = iced::Size::new(640.0, 800.0);
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on_board(dir.path());
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, WindowKind::DetachedPanel(PanelKind::PcbNets));
    let texts = |app: &Signex| -> Vec<String> {
        crate::layout_probe::lay_out_texts(app.view(id), WINDOW)
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    };
    let none_yet = "This board has no xSignals yet.";
    assert!(!texts(&app).iter().any(|t| t == none_yet), "Nets first");
    for mode in [PcbPanelMode::XSignals, PcbPanelMode::Polygons] {
        let msg = PcbPanelMsg::ModePicked(mode);
        let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPanel(msg))));
        let want = match mode {
            PcbPanelMode::XSignals => none_yet,
            _ => "This board has no polygon pours.",
        };
        let shown = texts(&app);
        assert!(shown.iter().any(|t| t == want), "{want}: {shown:?}");
    }
}

/// #3001, mockup row 106: a net clicked in the panel shows its pads with
/// their part's value as the descriptor, and a class clicked in Net
/// Classes mode is the one whose detail shows, across a context rebuild.
#[test]
fn the_clicked_net_lists_its_pads_with_descriptors_and_a_clicked_class_stays_picked() {
    use crate::app::state::WindowKind;
    const WINDOW: iced::Size = iced::Size::new(640.0, 800.0);
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}],
        "footprints": [{
            "uuid": Uuid::from_u128(2), "reference": "U1", "value": "7805",
            "position": {"x": 0.0, "y": 0.0}, "layer": "TopCopper",
            "pads": [{"uuid": Uuid::from_u128(3), "number": "2", "pad_type": "smd",
                      "shape": "rect", "position": {"x": 0.0, "y": 0.0},
                      "size": {"x": 1.0, "y": 1.0}, "layers": ["TopCopper"],
                      "net": {"number": 1, "name": "GND"}}]
        }],
    }))
    .expect("a board");
    app.open_pcb_tab(dir.path().join("board.snxpcb"), "board".into(), board);
    app.refresh_panel_ctx();
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, WindowKind::DetachedPanel(PanelKind::PcbNets));
    click(&mut app, "GND");
    let plain = |texts: Vec<crate::layout_probe::LaidOutText>| -> Vec<String> {
        texts
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    };
    // The docked panel lists the clicked net's pads with their descriptors.
    let shown = plain(crate::layout_probe::lay_out_texts(
        crate::panels::pcb_nets::view(&app.document_view.panel_ctx),
        WINDOW,
    ));
    for want in ["U1-2", "7805", "Tracks and vias"] {
        assert!(shown.iter().any(|t| t == want), "{want}: {shown:?}");
    }
    // Mockup row 8 (U6): a detached window lists the nets compactly (colour
    // dot, mono name, pad count) and carries no net detail.
    let detached = plain(crate::layout_probe::lay_out_texts(app.view(id), WINDOW));
    for want in ["GND", "1 pad"] {
        assert!(detached.iter().any(|t| t == want), "{want}: {detached:?}");
    }
    for absent in ["U1-2", "7805", "Tracks and vias"] {
        assert!(
            !detached.iter().any(|t| t == absent),
            "the compact list has no {absent}: {detached:?}"
        );
    }

    for msg in [
        PcbPanelMsg::ModePicked(PcbPanelMode::NetClasses),
        PcbPanelMsg::ClassClicked("Power".to_owned()),
    ] {
        let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPanel(msg))));
    }
    app.refresh_panel_ctx();
    let ui = &app.document_view.panel_ctx.pcb_panel;
    assert_eq!(
        (ui.mode, ui.class.as_deref()),
        (PcbPanelMode::NetClasses, Some("Power"))
    );
}
