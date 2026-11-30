//! #2223 review: the board view follows the window it is used in, and the
//! status pill never names a hidden layer.

use std::path::PathBuf;

use signex_types::pcb::{LayerDef, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use crate::app::state::WindowKind;
use crate::app::{FileMsg, Message, PcbMsg, PcbViewMsg, Signex, UiMsg};
use crate::keymap::ShortcutTrigger;

fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| LayerDef {
        id,
        name: name.to_owned(),
        layer_type: "signal".to_owned(),
        display_name: String::new(),
    };
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![layer(0, "TopCopper"), layer(31, "BottomCopper")],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

fn open(app: &mut Signex, path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "board".to_string(),
        result: Ok(Box::new(board())),
    }));
    path
}

/// The main window shows board A; an undocked window shows board B.
fn two_windows() -> (Signex, PathBuf, PathBuf, iced::window::Id, iced::window::Id) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let a = open(&mut app, "/w/a.snxpcb");
    let b = open(&mut app, "/w/b.snxpcb");
    let index_a = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == a)
        .expect("tab a");
    app.document_state.active_tab = index_a;
    let main = iced::window::Id::unique();
    let undocked = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.windows.insert(
        undocked,
        WindowKind::UndockedTab {
            path: b.clone(),
            title: "b".to_string(),
        },
    );
    assert!(app.has_active_pcb());
    (app, a, b, main, undocked)
}

fn press(app: &mut Signex, window: iced::window::Id, keys: &str) {
    let ShortcutTrigger::KeySequence(mut strokes) = ShortcutTrigger::parse(keys).unwrap() else {
        panic!("{keys} is a key");
    };
    let _ = app.update(Message::Ui(UiMsg::KeymapStroke {
        window: Some(window),
        stroke: strokes.remove(0),
    }));
}

/// #2821: Show only unrouted acts on the board of the window it came from.
#[test]
fn show_only_unrouted_in_an_undocked_window_is_that_windows_board() {
    let (mut app, a, b, _main, undocked) = two_windows();
    let _ = app.update(Message::Pcb(PcbMsg::ViewInWindow {
        window: undocked,
        event: PcbViewMsg::OnlyUnroutedToggled,
    }));
    assert!(app.pcb_layer_view(&b).only_unrouted());
    assert!(!app.pcb_layer_view(&a).only_unrouted(), "A untouched");
}

#[test]
fn a_layer_key_in_an_undocked_window_steps_that_windows_board() {
    let (mut app, a, b, main, undocked) = two_windows();
    press(&mut app, undocked, "-");
    assert_eq!(
        app.pcb_layer_view(&b).active(),
        PcbLayer::Copper(CopperLayer::Bottom)
    );
    assert_eq!(
        app.pcb_layer_view(&a).active(),
        PcbLayer::Copper(CopperLayer::Top),
        "A untouched"
    );
    press(&mut app, main, "-");
    assert_eq!(
        app.pcb_layer_view(&a).active(),
        PcbLayer::Copper(CopperLayer::Bottom)
    );
}

#[test]
fn each_window_pill_names_its_own_boards_layer() {
    let (mut app, _a, _b, main, undocked) = two_windows();
    let _ = app.update(Message::Pcb(PcbMsg::ViewInWindow {
        window: undocked,
        event: PcbViewMsg::ActiveLayerStepped { forward: true },
    }));
    let name = |app: &Signex, window| {
        app.status_active_layer(window)
            .map(|(_, name)| name.into_string())
    };
    assert_eq!(name(&app, main).as_deref(), Some("L1 (Top)"));
    assert_eq!(name(&app, undocked).as_deref(), Some("L2 (Bottom)"));
}

#[test]
fn hiding_the_active_layer_moves_the_pill_and_hiding_all_copper_removes_it() {
    let (mut app, a, _b, main, _undocked) = two_windows();
    let hide = |app: &mut Signex, layer| {
        let _ = app.update(Message::Pcb(PcbMsg::View(
            PcbViewMsg::LayerVisibilityToggled(PcbLayer::Copper(layer)),
        )));
    };
    hide(&mut app, CopperLayer::Top);
    assert_eq!(
        app.pcb_layer_view(&a).active(),
        PcbLayer::Copper(CopperLayer::Bottom)
    );
    let pill = app.status_active_layer(main).map(|(_, n)| n.into_string());
    assert_eq!(pill.as_deref(), Some("L2 (Bottom)"));
    hide(&mut app, CopperLayer::Bottom);
    assert!(
        app.status_active_layer(main).is_none(),
        "no copper is shown"
    );
    // `+` with every copper layer hidden leaves the active layer alone.
    press(&mut app, main, "+");
    assert_eq!(
        app.pcb_layer_view(&a).active(),
        PcbLayer::Copper(CopperLayer::Bottom)
    );
}

/// #2569: the status pill names copper by stack place: the bottom of a
/// 4-layer board is L4, its second inner layer L3.
#[test]
fn the_pill_names_copper_by_stack_place() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let mut four = board();
    let inner = |id: u8, name: &str| LayerDef {
        id,
        name: name.to_owned(),
        layer_type: "signal".to_owned(),
        display_name: String::new(),
    };
    four.layers.insert(1, inner(2, "Inner2Copper"));
    four.layers.insert(1, inner(1, "Inner1Copper"));
    let path = PathBuf::from("/w/four.snxpcb");
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path,
        title: "four".to_string(),
        result: Ok(Box::new(four)),
    }));
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let pick = |app: &mut Signex, layer| {
        let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::ActiveLayerPicked(
            PcbLayer::Copper(layer),
        ))));
        app.status_active_layer(main).map(|(_, n)| n.into_string())
    };
    assert_eq!(
        pick(&mut app, CopperLayer::Bottom).as_deref(),
        Some("L4 (Bottom)")
    );
    let inner2 = CopperLayer::Inner(signex_types::pcb_layer::InnerCopper::new(2).expect("2"));
    assert_eq!(pick(&mut app, inner2).as_deref(), Some("L3"));
    assert_eq!(
        pick(&mut app, CopperLayer::Top).as_deref(),
        Some("L1 (Top)")
    );
}

/// Round 9 of #2262: the status chip and the layer strip under the canvas
/// name the active layer with one catalog message, so they always agree.
#[test]
fn the_status_chip_and_the_layer_strip_use_one_layer_name() {
    let (app, _a, _b, main, _undocked) = two_windows();
    let (_, chip) = app.status_active_layer(main).expect("pill");
    let chip = chip.into_string();
    let order = signex_types::pcb_copper_order::CopperOrder::default();
    let expected =
        crate::pcb_canvas::layer_style::copper_name(&app.ui_state.i18n, &order, CopperLayer::Top)
            .into_string();
    assert_eq!(chip, expected);
    let texts = crate::layout_probe::lay_out_texts(app.view(main), iced::Size::new(1440.0, 900.0));
    let strip_names = texts.iter().filter(|t| t.text == chip).count();
    // One in the strip, one in the status chip.
    assert!(strip_names >= 2, "{chip} drawn {strip_names} times");
}
