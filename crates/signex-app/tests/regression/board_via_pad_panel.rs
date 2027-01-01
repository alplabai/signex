//! Mockup rows 96 and 97: the Via panel picks one of the board's via types
//! (those the Layer Stack stores, then those derived from its vias, #2576),
//! edits a via's IPC-4761 protection,
//! a value typed away from the type's is that via's own, and a surface pad's
//! stack is its one copper layer. Driven through `Signex::update` with the
//! panel's messages.

use pcb_geom::{ClickMode, ItemRef};
use signex_app::app::{EditMsg, FileMsg, Message, Signex};
use signex_app::diagnostics;
use signex_app::dock::DockMessage;
use signex_app::panels::pcb_primitive_properties::{
    PcbPrimitiveFacts, PrimitiveField, PrimitiveTarget, SideViewFacts, ViaMsg,
};
use signex_app::panels::{PanelMsg, PcbPrimitiveMsg};
use signex_app::pcb_canvas::PcbCanvasMsg;
use signex_app::test_adapter::BoardEngines;
use signex_types::format::SnxPcb;
use signex_types::pcb::{
    DrillDef, Footprint, LayerDef, NetDef, Pad, PadShape, PadType, PcbBoard, Point, Via, ViaType,
};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_stack::StackMode;
use uuid::Uuid;

const V1: Uuid = Uuid::from_u128(0x201);
const V2: Uuid = Uuid::from_u128(0x202);
const V3: Uuid = Uuid::from_u128(0x203);
const V4: Uuid = Uuid::from_u128(0x204);
const FP: Uuid = Uuid::from_u128(0x301);
const TH: Uuid = Uuid::from_u128(0x302);
const SMD: Uuid = Uuid::from_u128(0x303);

/// A via open on both sides: one with no mask settings is covered (#4469),
/// and these fixtures tent a side by hand.
fn via(uuid: Uuid, x: f64, kind: ViaType, layers: [&str; 2], size: (f64, f64)) -> Via {
    let mut attributes = signex_types::pcb::ViaAttributes::default();
    attributes.top.tented = false;
    attributes.bottom.tented = false;
    Via {
        attributes,
        uuid,
        position: Point::new(x, 10.0),
        diameter: size.0,
        drill: size.1,
        layers: layers.iter().map(|l| (*l).into()).collect(),
        net: 1,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        via_type: kind,
        unknown_columns: Default::default(),
    }
}

fn pad(uuid: Uuid, number: &str, x: f64, smd: bool) -> Pad {
    Pad {
        uuid,
        number: number.into(),
        pad_type: if smd { PadType::Smd } else { PadType::Thru },
        shape: if smd {
            PadShape::Rect
        } else {
            PadShape::Circle
        },
        position: Point::new(x, 0.0),
        size: if smd {
            Point::new(1.0, 0.6)
        } else {
            Point::new(1.2, 1.2)
        },
        drill: (!smd).then(|| DrillDef {
            diameter: 0.5,
            shape: String::new(),
            slot: None,
        }),
        layers: if smd {
            vec!["TopCopper".into()]
        } else {
            vec!["TopCopper".into(), "BottomCopper".into()]
        },
        net: None,
        roundrect_ratio: 0.25,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        layer_sizes: None,
        removed_rings: Vec::new(),
        net_locked: false,
        thermal: Default::default(),
        mask: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// Four copper layers. Through vias V1, V2 (0.6/0.3) and V4 (0.8/0.3, an
/// override of the through type) and a blind Top–Inner 1 via V3
/// (0.3/0.15) tented on top. Footprint U1 at (60,10): a through-hole pad
/// 1 at its origin and a surface pad 2 at (65,10).
fn board() -> PcbBoard {
    let footprint = Footprint {
        uuid: FP,
        reference: "U1".into(),
        value: "Part".into(),
        footprint_id: "Pkg".into(),
        position: Point::new(60.0, 10.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        pads: vec![pad(TH, "1", 0.0, false), pad(SMD, "2", 5.0, true)],
        graphics: Vec::new(),
        properties: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    };
    let mut blind = via(
        V3,
        52.0,
        ViaType::Blind,
        ["TopCopper", "Inner1Copper"],
        (0.3, 0.15),
    );
    blind.attributes.top.tented = true;
    let through = ["TopCopper", "BottomCopper"];
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::from_u128(1),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: ["TopCopper", "Inner1Copper", "Inner2Copper", "BottomCopper"]
            .iter()
            .enumerate()
            .map(|(i, name)| LayerDef {
                id: i as u8,
                name: (*name).into(),
                layer_type: "signal".into(),
                display_name: String::new(),
            })
            .collect(),
        setup: None,
        nets: vec![NetDef {
            number: 1,
            name: "GND".into(),
        }],
        footprints: vec![footprint],
        segments: Vec::new(),
        vias: vec![
            via(V1, 40.0, ViaType::Through, through, (0.6, 0.3)),
            via(V2, 44.0, ViaType::Through, through, (0.6, 0.3)),
            blind,
            via(V4, 48.0, ViaType::Through, through, (0.8, 0.3)),
        ],
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

struct Fixture {
    app: Signex,
    path: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

fn open_board() -> Fixture {
    open(board())
}

fn open(board: PcbBoard) -> Fixture {
    let _ = diagnostics::init_logging();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("board.snxpcb");
    std::fs::write(&path, SnxPcb::new(board).write_string().unwrap()).unwrap();
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let task = app.update(Message::File(FileMsg::Opened(Some(path.clone()))));
    crate::drive::drive(&mut app, task);
    Fixture {
        app,
        path,
        _tmp: tmp,
    }
}

fn send(app: &mut Signex, message: Message) {
    let task = app.update(message);
    crate::drive::drive(app, task);
}

fn live(app: &Signex) -> PcbBoard {
    let docs = &app.document_state;
    docs.tab_board_engine(docs.active_tab)
        .map(|engine| engine.board())
        .expect("a board is open")
        .clone()
}

fn snapshot(app: &Signex) -> String {
    serde_json::to_string(&live(app)).unwrap()
}

fn click(app: &mut Signex, x: f64, y: f64) {
    send(
        app,
        Message::PcbCanvas(PcbCanvasMsg::Clicked {
            at: Point::new(x, y),
            tolerance_mm: 0.05,
            mode: ClickMode::Replace,
        }),
    );
}

fn facts(app: &Signex) -> PcbPrimitiveFacts {
    app.document_view
        .panel_ctx
        .pcb_board
        .as_ref()
        .and_then(|b| b.primitive.clone())
        .expect("the primitive panel")
}

fn via_panel(msg: ViaMsg) -> Message {
    Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        PcbPrimitiveMsg::Via(msg),
    )))
}

fn select_via(f: &mut Fixture, x: f64, id: Uuid) -> PrimitiveTarget {
    click(&mut f.app, x, 10.0);
    let target = PrimitiveTarget {
        board: f.path.clone(),
        items: vec![ItemRef::Via(id)],
    };
    let PcbPrimitiveFacts::Via(via) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    assert_eq!(via.common.target, target);
    target
}

fn via_on(board: &PcbBoard, id: Uuid) -> &Via {
    board.vias.iter().find(|v| v.uuid == id).expect("the via")
}

/// The edit `run` makes is one undo step: one undo restores the board,
/// redo replays it, and a second undo leaves nothing of it.
fn assert_one_step(f: &mut Fixture, run: impl FnOnce(&mut Fixture)) -> PcbBoard {
    let before = snapshot(&f.app);
    run(f);
    let after = snapshot(&f.app);
    assert_ne!(before, after, "the board did not change");
    let edited = live(&f.app);
    send(&mut f.app, Message::Edit(EditMsg::Undo));
    assert_eq!(snapshot(&f.app), before, "one undo restores the board");
    send(&mut f.app, Message::Edit(EditMsg::Redo));
    assert_eq!(snapshot(&f.app), after, "redo replays it");
    send(&mut f.app, Message::Edit(EditMsg::Undo));
    send(&mut f.app, Message::Edit(EditMsg::Undo));
    assert_eq!(snapshot(&f.app), before, "it was a single step");
    edited
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn a_via_lists_the_boards_types_and_names_its_own() {
    let mut f = open_board();
    select_via(&mut f, 40.0, V1);
    let PcbPrimitiveFacts::Via(via) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    let names: Vec<String> = via.types.iter().map(|t| plain(&t.name)).collect();
    assert_eq!(names, ["Thru 1:4", "Blind 1:2"], "through types first");
    let own = via.via_type.expect("V1 is the through type");
    assert_eq!(own.kind, ViaType::Through);
    assert_eq!(plain(&own.spec), "Through 1:4 · 0.6/0.3 · open");
    assert_eq!(via.type_size, Some((0.6, 0.3)), "two of three through vias");
    assert_eq!(via.overridden, Some(false));
    assert_eq!(
        via.drill_pair.as_deref().map(plain).as_deref(),
        Some("Through 1–4")
    );
    assert_eq!(via.reaches, (true, true));
    assert_eq!(via.finished_hole.map(|h| (h * 1000.0).round()), Some(250.0));
}

#[test]
fn picking_a_via_type_is_one_undo_step_and_sets_span_sizes_and_tenting() {
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    let PcbPrimitiveFacts::Via(via) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    let blind = via
        .types
        .iter()
        .find(|c| c.kind == ViaType::Blind)
        .expect("the blind type")
        .key;
    let edited = assert_one_step(&mut f, |f| {
        send(
            &mut f.app,
            via_panel(ViaMsg::TypePicked {
                target: t.clone(),
                key: blind,
            }),
        );
    });
    let v = via_on(&edited, V1);
    assert_eq!(v.via_type, ViaType::Blind);
    assert_eq!(v.layers, ["TopCopper", "Inner1Copper"]);
    assert_eq!((v.diameter, v.drill), (0.3, 0.15));
    assert!(v.attributes.top.tented && !v.attributes.bottom.tented);
    assert_eq!(v.net, 1, "the net stays");
}

fn type_value(f: &mut Fixture, t: &PrimitiveTarget, field: PrimitiveField, value: &str) {
    let msg = |m| Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(m)));
    send(
        &mut f.app,
        msg(PcbPrimitiveMsg::FieldTyped {
            target: t.clone(),
            field,
            text: value.into(),
        }),
    );
    send(
        &mut f.app,
        msg(PcbPrimitiveMsg::FieldSubmitted {
            target: t.clone(),
            field,
        }),
    );
}

fn overridden(f: &Fixture) -> Option<bool> {
    let PcbPrimitiveFacts::Via(via) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    via.overridden
}

#[test]
fn typing_a_size_overrides_the_type_in_one_step_and_its_value_clears_it() {
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    assert_eq!(overridden(&f), Some(false), "V1 is its type");
    let edited = assert_one_step(&mut f, |f| {
        type_value(f, &t, PrimitiveField::Diameter, "0.7");
    });
    assert_eq!(via_on(&edited, V1).diameter, 0.7);

    type_value(&mut f, &t, PrimitiveField::Diameter, "0.7");
    assert_eq!(overridden(&f), Some(true), "its own diameter");
    type_value(&mut f, &t, PrimitiveField::Diameter, "0.6");
    assert_eq!(via_on(&live(&f.app), V1).diameter, 0.6);
    assert_eq!(overridden(&f), Some(false), "the type's value clears it");

    type_value(&mut f, &t, PrimitiveField::HoleSize, "0.35");
    assert_eq!(overridden(&f), Some(true), "its own drill");
    type_value(&mut f, &t, PrimitiveField::HoleSize, "0.3");
    assert_eq!(overridden(&f), Some(false));
}

#[test]
fn a_finished_hole_sets_the_drill_that_leaves_it_in_one_step() {
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    let edited = assert_one_step(&mut f, |f| {
        type_value(f, &t, PrimitiveField::FinishedHole, "0.3");
    });
    assert_eq!(via_on(&edited, V1).drill, 0.35, "0.3 plus the plating");

    type_value(&mut f, &t, PrimitiveField::FinishedHole, "0.3");
    assert_eq!(overridden(&f), Some(true));
    type_value(&mut f, &t, PrimitiveField::FinishedHole, "0.25");
    assert_eq!(via_on(&live(&f.app), V1).drill, 0.3);
    assert_eq!(overridden(&f), Some(false), "back on the type's drill");

    let before = snapshot(&f.app);
    type_value(&mut f, &t, PrimitiveField::FinishedHole, "0");
    assert_eq!(snapshot(&f.app), before, "no hole is refused");
}

#[test]
fn a_locked_via_refuses_a_typed_size() {
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    send(
        &mut f.app,
        Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
            PcbPrimitiveMsg::LockToggled {
                target: t.clone(),
                locked: true,
            },
        ))),
    );
    let before = snapshot(&f.app);
    for field in [
        PrimitiveField::Diameter,
        PrimitiveField::HoleSize,
        PrimitiveField::FinishedHole,
    ] {
        type_value(&mut f, &t, field, "0.2");
        assert_eq!(snapshot(&f.app), before, "{field:?} stays");
    }
}

#[test]
fn a_reset_arrow_puts_one_size_back_in_one_step() {
    let mut f = open_board();
    let t = select_via(&mut f, 48.0, V4);
    let edited = assert_one_step(&mut f, |f| {
        send(
            &mut f.app,
            via_panel(ViaMsg::SizeReset {
                target: t.clone(),
                field: PrimitiveField::Diameter,
            }),
        );
    });
    assert_eq!(via_on(&edited, V4).diameter, 0.6);
}

/// #2576: Fill, Plug From and Cap are stored per via, a pick is one step,
/// and the panel shows the IPC-4761 type they make.
#[test]
fn fill_plug_and_cap_are_stored_per_via_and_a_pick_is_one_step() {
    use signex_types::pcb_via_protection::{Ipc4761, PlugSide, ViaFill, ViaProtection};
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    let fill = |fill| {
        via_panel(ViaMsg::FillPicked {
            target: t.clone(),
            fill,
        })
    };
    let plugged = assert_one_step(&mut f, |f| send(&mut f.app, fill(ViaFill::Plugged)));
    assert_eq!(via_on(&plugged, V1).attributes.fill, ViaFill::Plugged);

    send(&mut f.app, fill(ViaFill::Plugged));
    let side = via_panel(ViaMsg::PlugFromPicked {
        target: t.clone(),
        side: PlugSide::Both,
    });
    send(&mut f.app, side);
    let board = live(&f.app);
    assert_eq!(
        ViaProtection::of_via(via_on(&board, V1)).class(),
        Ipc4761::IIIB
    );
    let PcbPrimitiveFacts::Via(shown) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    assert_eq!(shown.protection.map(|p| p.class()), Some(Ipc4761::IIIB));

    send(&mut f.app, fill(ViaFill::Conductive));
    let cap = via_panel(ViaMsg::CapPicked {
        target: t.clone(),
        capped: true,
    });
    send(&mut f.app, cap);
    let board = live(&f.app);
    let v = via_on(&board, V1);
    assert_eq!(ViaProtection::of_via(v).class(), Ipc4761::VII);
    assert_eq!(v.attributes.plug_from, PlugSide::Top, "no stale plug side");
}

/// #2576: the Protection Type dropdown sets fill, plug side, cap and
/// tenting from the IPC-4761 type in one step; II and Custom set nothing.
#[test]
fn a_protection_type_sets_its_settings_in_one_step() {
    use signex_types::pcb_via_protection::{Ipc4761, ViaProtection};
    let mut f = open_board();
    let t = select_via(&mut f, 40.0, V1);
    let pick = |class| {
        via_panel(ViaMsg::ProtectionTypePicked {
            target: t.clone(),
            class,
        })
    };
    let edited = assert_one_step(&mut f, |f| send(&mut f.app, pick(Ipc4761::VIA)));
    assert_eq!(
        ViaProtection::of_via(via_on(&edited, V1)),
        Ipc4761::VIA.preset().unwrap()
    );
    let before = snapshot(&f.app);
    for class in [Ipc4761::II, Ipc4761::Custom] {
        send(&mut f.app, pick(class));
    }
    assert_eq!(snapshot(&f.app), before, "no settings, no step");
}

#[test]
fn a_surface_pad_is_one_copper_row_on_its_layer() {
    let mut f = open_board();
    click(&mut f.app, 65.0, 10.0);
    let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
        panic!("the pad panel shows");
    };
    assert!(!pad.has_hole, "no hole row, no stack tiles");
    assert_eq!(pad.mode, Some(StackMode::Simple));
    assert!(pad.layer_sizes.is_empty(), "no Middle or Bottom rows");
    assert_eq!(
        pad.layer.as_ref().and_then(|(_, l)| *l),
        Some(PcbLayer::Copper(CopperLayer::Top))
    );
    assert_eq!(pad.plated, None);
    assert_eq!(pad.component_designator.as_deref(), Some("U1"));
    assert_eq!(pad.designator.as_deref(), Some("2"));
}

#[test]
fn a_through_hole_pad_keeps_its_stack() {
    let mut f = open_board();
    click(&mut f.app, 60.0, 10.0);
    let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
        panic!("the pad panel shows");
    };
    assert!(pad.has_hole, "the stack tiles and the Hole row show");
    assert_eq!(pad.plated, Some(true));
    assert_eq!(
        pad.layer.as_ref().and_then(|(_, l)| *l),
        None,
        "Multi-Layer"
    );
    assert_eq!(pad.component_designator.as_deref(), Some("U1"));
}

/// The side view the panel shows (#3618, mockup row 96b): a via's or a
/// pad's, `None` when it shows none.
fn side_view(app: &Signex) -> Option<SideViewFacts> {
    match facts(app) {
        PcbPrimitiveFacts::Via(via) => via.side,
        PcbPrimitiveFacts::Pad(pad) => pad.side,
        _ => panic!("a via or pad panel shows"),
    }
}

fn add_to_selection(app: &mut Signex, x: f64) {
    send(
        app,
        Message::PcbCanvas(PcbCanvasMsg::Clicked {
            at: Point::new(x, 10.0),
            tolerance_mm: 0.05,
            mode: ClickMode::Add,
        }),
    );
}

/// The rows of the span that keep their ring.
fn ringed(side: &SideViewFacts) -> Vec<usize> {
    (side.span.0..=side.span.1)
        .filter(|row| !side.bare_rows.contains(row))
        .collect()
}

/// #3618: a through via whose L2 ring was removed shows L2 as a bare row
/// and its pads on L1, L3 and L4, on the board's four rows.
#[test]
fn a_via_with_its_l2_ring_removed_shows_l2_bare_and_the_others_with_pads() {
    let mut b = board();
    b.vias[0].removed_rings = vec!["Inner1Copper".into()];
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    let side = side_view(&f.app).expect("one via shows its side view");
    assert_eq!(side.copper.len(), 4, "the board's copper rows");
    assert_eq!(side.span, (0, 3));
    assert_eq!(side.bare_rows, [1], "L2 is bare");
    assert_eq!(ringed(&side), [0, 2, 3]);
    assert!(!side.is_micro);
    assert!(side.depth_mm > 0.0);
}

/// #3618: a blind via (L1 to L2) draws only its span; L3 and L4 are
/// outside it and are never bare.
#[test]
fn a_blind_via_shows_only_its_span() {
    let mut f = open_board();
    select_via(&mut f, 52.0, V3);
    let side = side_view(&f.app).expect("one via shows its side view");
    assert_eq!(side.copper.len(), 4);
    assert_eq!(side.span, (0, 1));
    assert!(side.bare_rows.is_empty());
    let through = {
        select_via(&mut f, 40.0, V1);
        side_view(&f.app).expect("the through via")
    };
    assert!(
        side.depth_mm < through.depth_mm,
        "the blind via drills less"
    );
}

/// #3618: a removed-ring token the via does not span (L3 on a blind
/// L1–L2 via) or the board does not have (Inner 5 on four layers) draws
/// no bare row.
#[test]
fn stale_ring_tokens_show_no_bare_row() {
    let mut b = board();
    b.vias[0].removed_rings = vec!["Inner5Copper".into()];
    b.vias[2].removed_rings = vec!["Inner2Copper".into(), "BottomCopper".into()];
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    let side = side_view(&f.app).expect("the through via");
    assert!(side.bare_rows.is_empty(), "{:?}", side.bare_rows);
    assert_eq!(ringed(&side), [0, 1, 2, 3]);
    select_via(&mut f, 52.0, V3);
    let side = side_view(&f.app).expect("the blind via");
    assert!(side.bare_rows.is_empty(), "{:?}", side.bare_rows);
    assert_eq!(side.span, (0, 1));
}

/// #3618, the panel's mixed rule: two vias show the side view only when
/// they agree on span and removed rings; otherwise none is drawn.
#[test]
fn a_mixed_selection_shows_no_side_view() {
    let mut b = board();
    b.vias[0].removed_rings = vec!["Inner1Copper".into()];
    let mut f = open(b.clone());
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    let PcbPrimitiveFacts::Via(via) = facts(&f.app) else {
        panic!("the via panel shows");
    };
    assert_eq!(via.common.target.items.len(), 2, "V1 and V2");
    assert_eq!(via.side, None, "L2 removed on one, kept on the other");

    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 52.0);
    assert_eq!(side_view(&f.app), None, "a through and a blind via");

    b.vias[1].removed_rings = vec!["Inner1Copper".into()];
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    let side = side_view(&f.app).expect("both agree");
    assert_eq!(side.bare_rows, [1]);
}

/// #3618 (mockup row 96b's multi-selection rule, Caner 2026-12-06): vias
/// of one type and the same removed rings that differ in protection, or in
/// a face's mask expansion, show no side view at all.
#[test]
fn vias_that_differ_in_protection_show_no_side_view() {
    use signex_types::pcb::MaskExpansion;
    let mut b = board();
    b.vias[1].attributes.top.tented = true;
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    assert_eq!(side_view(&f.app), None, "one tented, one open");

    let mut b = board();
    b.vias[1].attributes.bottom.expansion = MaskExpansion::Manual { mm: 0.2 };
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    assert_eq!(side_view(&f.app), None, "the bottom openings differ");
}

/// #3618 (a mixed selection shows no side view; a size is never made up):
/// through vias of one span and protection whose diameters or drills
/// differ show no side view, typed or not.
#[test]
fn vias_that_differ_in_size_show_no_side_view() {
    // V1 0.6 and V4 0.8 across, V4 overriding the through type.
    let mut f = open_board();
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 48.0);
    assert_eq!(side_view(&f.app), None, "0.6 and 0.8 across");

    let mut b = board();
    b.vias[0].diameter = 0.5;
    b.vias[1].diameter = 0.8;
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    assert_eq!(side_view(&f.app), None, "0.5 and 0.8 across");

    let mut b = board();
    b.vias[1].drill = 0.4;
    let mut f = open(b);
    select_via(&mut f, 40.0, V1);
    add_to_selection(&mut f.app, 44.0);
    assert_eq!(side_view(&f.app), None, "drills 0.3 and 0.4");
}

/// #3618: two through-hole pads whose solder mask expansion differs show no
/// side view; with the same, they show one.
#[test]
fn through_hole_pads_that_differ_in_mask_expansion_show_no_side_view() {
    use signex_types::pcb_pad_mask::MaskValue;
    let pair = |solder: Option<MaskValue>| {
        let mut b = board();
        let mut th = pad(Uuid::from_u128(0x304), "3", 2.0, false);
        th.mask.solder = solder;
        b.footprints[0].pads.push(th);
        let mut f = open(b);
        click(&mut f.app, 60.0, 10.0);
        add_to_selection(&mut f.app, 62.0);
        let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
            panic!("the pad panel shows");
        };
        assert_eq!(pad.common.target.items.len(), 2, "both pads");
        pad.side
    };
    assert_eq!(
        pair(Some(MaskValue::Length { mm: 0.2 })),
        None,
        "one pad opens wider"
    );
    assert!(pair(None).is_some(), "both follow the rule");
}

/// #3618: two through-hole pads of different sizes, or different holes,
/// show no side view; with the same, they show one.
#[test]
fn through_hole_pads_that_differ_in_size_show_no_side_view() {
    let pair = |size: f64, hole: f64| {
        let mut b = board();
        let mut th = pad(Uuid::from_u128(0x304), "3", 2.0, false);
        th.size = Point::new(size, size);
        if let Some(drill) = th.drill.as_mut() {
            drill.diameter = hole;
        }
        b.footprints[0].pads.push(th);
        let mut f = open(b);
        click(&mut f.app, 60.0, 10.0);
        add_to_selection(&mut f.app, 62.0);
        let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
            panic!("the pad panel shows");
        };
        assert_eq!(pad.common.target.items.len(), 2, "both pads");
        pad.side
    };
    assert_eq!(pair(1.6, 0.5), None, "1.2 and 1.6 across");
    assert_eq!(pair(1.2, 0.8), None, "holes 0.5 and 0.8");
    assert!(pair(1.2, 0.5).is_some(), "the same size and hole");
}

/// #3618 (mockup row 96b, Caner 2026-12-06): a through-hole pad with an
/// inner ring removed shows that row bare; an outer token is stale, and a
/// surface pad has no side view.
#[test]
fn a_through_hole_pad_with_an_inner_ring_removed_shows_the_bare_row() {
    let mut b = board();
    b.footprints[0].pads[0].removed_rings = vec!["Inner2Copper".into(), "TopCopper".into()];
    let mut f = open(b);
    click(&mut f.app, 60.0, 10.0);
    let side = side_view(&f.app).expect("a through-hole pad shows its side view");
    assert_eq!(side.span, (0, 3));
    assert_eq!(side.bare_rows, [2], "L3 bare, the Top token stale");
    assert_eq!(ringed(&side), [0, 1, 3]);
    click(&mut f.app, 65.0, 10.0);
    assert_eq!(side_view(&f.app), None, "a surface pad has none");
}

fn smd_mask(app: &Signex) -> signex_types::pcb_pad_mask::PadMask {
    live(app).footprints[0]
        .pads
        .iter()
        .find(|p| p.uuid == SMD)
        .expect("the surface pad")
        .mask
}

fn pick_source(f: &mut Fixture, t: &PrimitiveTarget, field: PrimitiveField, manual: bool) {
    send(
        &mut f.app,
        Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
            PcbPrimitiveMsg::MaskModePicked {
                target: t.clone(),
                field,
                manual,
            },
        ))),
    );
}

/// #3228 (mockup row 97): under Rule a pad's Expansion is the board rule's
/// value; Manual starts at it as one undo step, a typed value is the pad's
/// own and what the board makes it with, and Rule drops it again.
#[test]
fn a_pads_mask_expansion_shows_the_rule_and_takes_its_own_value() {
    use signex_app::panels::pcb_primitive_properties::PadMaskFacts;
    use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
    let mut b = board();
    b.options.mask_expansion.paste = MaskValue::Percent { pct: -40.0 };
    b.options.mask_expansion.solder = MaskValue::Length { mm: 0.05 };
    let mut f = open(b);
    click(&mut f.app, 65.0, 10.0);
    let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
        panic!("the pad panel shows");
    };
    let rule_paste = PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::Percent { pct: -40.0 }),
        editable: true,
    };
    assert_eq!(pad.paste_mask, rule_paste, "Rule shows the rule's value");
    assert_eq!(pad.solder_mask.value, Some(MaskValue::Length { mm: 0.05 }));
    let t = pad.common.target.clone();
    let edited = assert_one_step(&mut f, |f| {
        pick_source(f, &t, PrimitiveField::SolderMask, true);
    });
    let own = edited.footprints[0].pads.iter().find(|p| p.uuid == SMD);
    assert_eq!(
        own.map(|p| p.mask.solder),
        Some(Some(MaskValue::Length { mm: 0.05 })),
        "Manual starts at the rule's value"
    );
    pick_source(&mut f, &t, PrimitiveField::PasteMask, true);
    type_value(&mut f, &t, PrimitiveField::PasteMask, "-20");
    assert_eq!(
        smd_mask(&f.app).paste,
        Some(MaskValue::Percent { pct: -20.0 })
    );
    let board = live(&f.app);
    let made = board.footprints[0].pads.iter().find(|p| p.uuid == SMD);
    assert_eq!(
        made.map(|p| board.pad_mask_value(p, MaskKind::Paste)),
        Some(MaskValue::Percent { pct: -20.0 }),
        "the outputs read the pad's own value"
    );
    let PcbPrimitiveFacts::Pad(pad) = facts(&f.app) else {
        panic!("the pad panel shows");
    };
    assert_eq!(pad.paste_mask.manual, Some(true));
    pick_source(&mut f, &t, PrimitiveField::PasteMask, false);
    assert!(smd_mask(&f.app).is_rule(), "Rule drops the pad's value");
}
