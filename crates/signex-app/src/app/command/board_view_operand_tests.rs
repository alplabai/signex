//! #2363: the Layers panel's board view configuration through
//! `Signex::update` and through its commands. A panel control and its
//! command change the named board's view the same way, and the canvas draws
//! what the view says.

use std::path::PathBuf;

use pcb_geom::ItemRef;
use signex_gfx::scene::{DirtyFlags, Scene};
use signex_renderer::pcb::{BoardObject, PcbRenderer, PcbSnapshot};
use signex_renderer::schematic::ViewRenderer;
use signex_renderer::theme::ResolvedTheme;
use signex_types::pcb::{LayerDef, PcbBoard, Point, Segment};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{FileMsg, Message, PcbViewMsg, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::PanelMsg;

const TOP: PcbLayer = PcbLayer::Copper(CopperLayer::Top);
const BOTTOM: PcbLayer = PcbLayer::Copper(CopperLayer::Bottom);

fn segment(n: u128, y: f64, layer: &str) -> Segment {
    Segment {
        uuid: Uuid::from_u128(n),
        start: Point::new(0.0, y),
        end: Point::new(10.0, y),
        width: 0.5,
        layer: layer.to_owned(),
        net: 1,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    }
}

/// Top and Bottom copper, a track on each.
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
        uuid: Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![layer(0, "TopCopper"), layer(31, "BottomCopper")],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![
            segment(1, 0.0, "TopCopper"),
            segment(2, 5.0, "BottomCopper"),
        ],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

fn open() -> (Signex, PathBuf) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = std::env::temp_dir().join("board-view-config.snxpcb");
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "board-view-config".to_string(),
        result: Ok(Box::new(board())),
    }));
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    assert!(app.has_active_pcb());
    (app, path)
}

fn panel(app: &mut Signex, event: PcbViewMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbLayers(
        event,
    ))));
}

fn snapshot(app: &Signex) -> PcbSnapshot {
    app.interaction_state
        .pcb_canvas
        .active_renderer_snapshot()
        .expect("snapshot")
        .clone()
}

/// The canvas's track lines: (y, colour).
fn lines(app: &Signex) -> Vec<(f32, [f32; 4])> {
    let snapshot = snapshot(app);
    let theme = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors());
    let mut scene = Scene::default();
    PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::LINES, &mut scene);
    snapshot
        .traces
        .iter()
        .zip(&scene.lines)
        .map(|(t, l)| (t.p0[1], l.color))
        .collect()
}

fn run(app: &mut Signex, path: &std::path::Path, name: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a command id");
    let document = format!("document={}", path.display());
    let mut all: Vec<&str> = operands.to_vec();
    all.push(&document);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    app.run_operands(&command, &args).0
}

#[test]
fn a_layer_eye_hides_it_from_the_draw_and_its_command_shows_it() {
    let (mut app, path) = open();
    panel(&mut app, PcbViewMsg::LayerVisibilityToggled(BOTTOM));
    assert!(lines(&app).iter().all(|(y, _)| *y == 0.0), "Bottom is gone");
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_layer_visible",
            &["layer=BottomCopper", "on=true"]
        ),
        CommandOutcome::Ran
    );
    assert_eq!(lines(&app).len(), 2);
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_layer_visible",
            &["layer=BottomCopper", "on=false"]
        ),
        CommandOutcome::Ran
    );
    assert!(app.pcb_layer_view(&path).is_hidden(BOTTOM));
}

#[test]
fn a_colour_change_recolours_the_canvas_and_the_chip() {
    let (mut app, path) = open();
    let before = lines(&app);
    panel(
        &mut app,
        PcbViewMsg::LayerColourSet {
            layer: TOP,
            colour: Some([255, 0, 255]),
        },
    );
    let after = lines(&app);
    let top = |lines: &[(f32, [f32; 4])]| lines.iter().find(|(y, _)| *y == 0.0).unwrap().1;
    assert_eq!(&top(&after)[..3], &[1.0, 0.0, 1.0]);
    assert_ne!(top(&before), top(&after));
    assert_eq!(
        app.document_view.panel_ctx.pcb_layers.colour(TOP),
        iced::Color::from_rgb8(255, 0, 255),
        "the chip shows the canvas colour"
    );
    assert_eq!(
        run(&mut app, &path, "set_layer_color", &["layer=TopCopper"]),
        CommandOutcome::Ran
    );
    assert_eq!(top(&lines(&app)), top(&before), "the palette colour again");
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_layer_color",
            &["layer=TopCopper", "color=#00ff00"]
        ),
        CommandOutcome::Ran
    );
    assert_eq!(&top(&lines(&app))[..3], &[0.0, 1.0, 0.0]);
}

#[test]
fn used_on_and_the_active_layer_run_from_the_panel_and_the_commands() {
    let (mut app, path) = open();
    panel(&mut app, PcbViewMsg::UsedLayersOnlySet(true));
    assert!(app.document_view.panel_ctx.pcb_layers.used.is_some());
    assert_eq!(
        run(&mut app, &path, "show_used_layers_only", &["on=false"]),
        CommandOutcome::Ran
    );
    assert!(app.document_view.panel_ctx.pcb_layers.used.is_none());
    assert_eq!(
        run(&mut app, &path, "set_active_layer", &["layer=BottomCopper"]),
        CommandOutcome::Ran
    );
    assert_eq!(app.pcb_layer_view(&path).active(), BOTTOM);
}

/// #4120: `set_active_layer` refuses a name that is no layer, or a layer
/// the board does not have, naming the board's layers; the active layer
/// stays.
#[test]
fn an_active_layer_the_board_lacks_is_refused_naming_its_layers() {
    let (mut app, path) = open();
    for layer in ["layer=Inner1Copper", "layer=Top Layer"] {
        let outcome = run(&mut app, &path, "set_active_layer", &[layer]);
        let CommandOutcome::Disabled { reason } = &outcome else {
            panic!("{layer}: {outcome:?}");
        };
        let why = signex_i18n::RenderTranslatable::render_en_us(reason);
        assert!(
            why.contains("is not a layer of this board; its layers are TopCopper, BottomCopper"),
            "{layer}: {why}"
        );
        assert_eq!(app.pcb_layer_view(&path).active(), TOP, "{layer}");
    }
}

#[test]
fn single_layer_mode_leaves_only_the_active_layer() {
    let (mut app, _path) = open();
    panel(&mut app, PcbViewMsg::SingleLayerModeToggled);
    assert!(
        lines(&app).iter().all(|(y, _)| *y == 0.0),
        "only Top is drawn"
    );
}

#[test]
fn view_from_bottom_side_mirrors_the_canvas() {
    let (mut app, _path) = open();
    panel(&mut app, PcbViewMsg::BoardFlipToggled);
    assert!(app.interaction_state.pcb_canvas.view_flipped());
}

#[test]
fn a_transparency_changes_the_track_alpha_and_an_object_eye_hides_tracks() {
    let (mut app, path) = open();
    let before = lines(&app);
    panel(
        &mut app,
        PcbViewMsg::ObjectTransparencySet {
            kind: BoardObject::Tracks,
            percent: 50,
        },
    );
    for ((_, a), (_, b)) in before.iter().zip(lines(&app).iter()) {
        assert!((b[3] - a[3] * 0.5).abs() < 1e-6, "{a:?} -> {b:?}");
    }
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_object_transparency",
            &["kind=tracks", "value=0"]
        ),
        CommandOutcome::Ran
    );
    assert_eq!(lines(&app), before);
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_object_visible",
            &["kind=tracks", "on=false"]
        ),
        CommandOutcome::Ran
    );
    assert!(snapshot(&app).traces.is_empty());
    assert_eq!(
        run(
            &mut app,
            &path,
            "set_object_visible",
            &["kind=all", "on=true"]
        ),
        CommandOutcome::Ran
    );
    assert_eq!(snapshot(&app).traces.len(), 2);
}

/// #2693: the Rooms eye, or `set_object_visible kind=rooms`, takes the
/// rooms off the canvas and out of picking; the view keeps it in the
/// preferences, and the eye brings them back.
#[test]
fn the_rooms_eye_hides_the_rooms() {
    use signex_types::pcb::{Room, RoomOutline};
    let (mut app, path) = open();
    let room = Room::drawn(
        Uuid::from_u128(0x90),
        "r".into(),
        "#336699",
        RoomOutline::rect_between(Point::new(0.0, -2.0), Point::new(10.0, 8.0)),
    );
    let add = signex_engine::pcb::BoardCommand::AddRoom {
        room: Box::new(room),
    };
    app.execute_board_commands(&path, vec![add], None)
        .expect("adds");
    app.sync_pcb_canvas_from_visible_board();
    let drawn = |app: &Signex| app.interaction_state.pcb_canvas.board_marks().rooms.len();
    let picked = |app: &mut Signex| {
        app.with_pcb_selection(|sel, board| {
            sel.click(
                board,
                Point::new(5.0, 7.5),
                0.5,
                pcb_geom::ClickMode::Replace,
            );
            sel.selection().items().count()
        })
    };
    assert_eq!(drawn(&app), 1);
    assert_eq!(picked(&mut app), Some(1), "a click inside picks the room");

    panel(
        &mut app,
        PcbViewMsg::ObjectVisibilitySet {
            kind: Some(BoardObject::Rooms),
            visible: false,
        },
    );
    assert_eq!(drawn(&app), 0, "hidden rooms are not drawn");
    assert_eq!(picked(&mut app), Some(0), "nor picked");
    let kept = crate::board_view_prefs::view_to_json(&app.pcb_layer_view(&path));
    assert_eq!(kept["hidden_objects"], serde_json::json!(["rooms"]));
    let read = crate::board_view_prefs::view_from_json(&kept);
    assert!(
        !read.shows_object(BoardObject::Rooms),
        "kept as a view setting"
    );

    assert_eq!(
        run(
            &mut app,
            &path,
            "set_object_visible",
            &["kind=rooms", "on=true"]
        ),
        CommandOutcome::Ran
    );
    assert_eq!(drawn(&app), 1);
}

/// #2326: what the view hides stays out of Select All, so a script hides a
/// layer or a kind before it deletes the rest. The visibility commands run
/// with no window for that reason.
#[test]
fn a_run_with_no_window_leaves_what_it_hid_out_of_select_all() {
    let selected_after = |name: &str, operands: &[&str]| {
        let (mut app, path) = open();
        let mut headless = |name: &str, operands: &[&str]| {
            let command = AppCommandId::new(name).expect("a command id");
            let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
            let (outcome, _task) = app.run_headless_command_in_test(&command, args);
            assert_eq!(outcome, CommandOutcome::Ran, "{name}");
        };
        let document = format!("document={}", path.display());
        headless(name, &[operands, &[document.as_str()]].concat());
        headless("select_all", &[]);
        let selection = app.interaction_state.pcb_selection.selection();
        [1, 2].map(|n| selection.contains(ItemRef::Track(Uuid::from_u128(n))))
    };
    let top_only = [true, false];
    assert_eq!(
        selected_after("hide_layer", &["layer=BottomCopper"]),
        top_only
    );
    assert_eq!(
        selected_after("set_layer_visible", &["layer=BottomCopper", "on=false"]),
        top_only
    );
    assert_eq!(
        selected_after("set_object_visible", &["kind=tracks", "on=false"]),
        [false, false]
    );
}

#[test]
fn a_kind_the_view_cannot_honour_is_refused() {
    let (mut app, path) = open();
    for (name, operands) in [
        ("set_object_visible", vec!["kind=coordinates", "on=false"]),
        ("set_object_transparency", vec!["kind=texts", "value=10"]),
        ("set_object_transparency", vec!["kind=tracks", "value=150"]),
        ("set_layer_visible", vec!["layer=Nowhere", "on=true"]),
        ("set_layer_color", vec!["layer=TopKeepout", "color=#00ff00"]),
    ] {
        assert!(
            matches!(
                run(&mut app, &path, name, &operands),
                CommandOutcome::Disabled { .. }
            ),
            "{name} {operands:?}"
        );
    }
}

/// #2684: on a board that opens read-only `set_layer_color` answers
/// disabled, as `reset_layer_colors` does, and the colours stay.
#[test]
fn set_layer_color_on_a_read_only_board_is_disabled() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = std::env::temp_dir().join("board-view-read-only.snxpcb");
    let mut newer = board();
    newer.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    let magenta = signex_types::theme::Color::new(255, 0, 255, 0xFF);
    newer.options.set_layer_color(TOP, Some(magenta));
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "board-view-read-only".to_string(),
        result: Ok(Box::new(newer)),
    }));
    assert!(app.document_state.pcb_board(&path).is_some());
    let colours = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        board.options.layer_colors.clone()
    };
    let before = colours(&app);
    for operands in [
        vec!["layer=TopCopper", "color=#00ff00"],
        vec!["layer=TopCopper"],
    ] {
        let outcome = run(&mut app, &path, "set_layer_color", &operands);
        assert!(
            matches!(outcome, CommandOutcome::Disabled { .. }),
            "{operands:?}: {outcome:?}"
        );
    }
    let outcome = run(&mut app, &path, "reset_layer_colors", &[]);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_eq!(colours(&app), before, "the board's colours are unchanged");
    assert!(!app.document_state.is_document_dirty(&path));
}
