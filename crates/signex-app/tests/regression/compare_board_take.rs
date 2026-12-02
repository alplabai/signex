//! #2691 — Compare Board with Schematic takes board changes into the
//! schematic, driven through UI messages on a project read from disk: a pin
//! the board has on another net moves to that net (its own wire comes off,
//! a label of the board's net goes on its tip), and a part only on the board
//! is added to its sheet off the page. One Apply, one schematic undo group,
//! the board untouched.

use std::path::PathBuf;

use signex_app::app::{CompareBoardMsg, EditMsg, Message, Signex, TabInfo, TabKind};
use signex_app::test_adapter::BoardEngines;
use signex_engine::pcb::eco::{
    CompareAction, CompareKind, CompareReport, Direction, EcoBlock, EcoKey, Unavailable,
};
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::schematic::{
    FillType, Graphic, InstancePath, Label, LabelType, LibGraphic, LibPin, LibSymbol, Pin,
    PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol, Wire,
};
use tempfile::TempDir;
use uuid::Uuid;

use crate::compare_board::project_data;
use crate::menu_support::menu_row;
use crate::settle_support::settle;

const R1: Uuid = Uuid::from_u128(0x101);
/// The unit TP3's footprint is linked to: gone from the sheet.
const GONE: Uuid = Uuid::from_u128(0x999);
const FP_R1: Uuid = Uuid::from_u128(0xf1);
const FP_TP3: Uuid = Uuid::from_u128(0xf3);
const PAD_1: Uuid = Uuid::from_u128(0xf100);
/// R1 pin 1's wire, from its tip to the SDA label.
const RUN: Uuid = Uuid::from_u128(0x40);

/// A two-pin part: pin 1's tip 7.62 mm left of the origin, pin 2's right.
fn two_pin() -> LibSymbol {
    let pin = |number: &str, x: f64, rotation: f64| LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(x, 0.0),
            rotation,
            length: 2.54,
            name: number.to_string(),
            number: number.to_string(),
            visible: true,
            name_visible: false,
            number_visible: true,
        },
    };
    LibSymbol {
        id: "R2P".to_string(),
        reference: "R".to_string(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: vec![LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Rectangle {
                start: Point::new(-5.08, 1.27),
                end: Point::new(5.08, -1.27),
                width: 0.0,
                fill: FillType::None,
            },
            authored_fill: None,
        }],
        pins: vec![pin("1", -7.62, 0.0), pin("2", 7.62, 180.0)],
        show_pin_numbers: true,
        show_pin_names: false,
        pin_name_offset: 0.0,
    }
}

/// R1 at (50.8, 50.8): pin 1 wired left to an SDA label, pin 2 wired right
/// to an SCL label.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let lib = two_pin();
    let body_ref = sheet.embed_body(lib.clone()).unwrap();
    sheet.symbols.push(Symbol {
        uuid: R1,
        lib_id: lib.id,
        body_ref,
        reference: "R1".to_string(),
        value: "10k".to_string(),
        position: Point::new(50.8, 50.8),
        ..Default::default()
    });
    let runs = [
        (RUN, (43.18, 50.8), (30.48, 50.8)),
        (Uuid::from_u128(0x41), (58.42, 50.8), (71.12, 50.8)),
    ];
    for (id, a, b) in runs {
        sheet.wires.push(Wire {
            uuid: id,
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
            ..Default::default()
        });
    }
    for (text, x) in [("SDA", 30.48), ("SCL", 71.12)] {
        sheet
            .labels
            .push(Label::new(text, Point::new(x, 50.8), LabelType::Net));
    }
    sheet
}

/// R1 with both pads on SCL, and TP3, whose part is gone from the sheet.
fn board() -> PcbBoard {
    let pad = |uuid: u128, number: &str, net: Option<(u32, &str)>| {
        serde_json::json!({
            "uuid": Uuid::from_u128(uuid), "number": number,
            "pad_type": "smd", "shape": "rect",
            "position": {"x": 0.0, "y": 0.0}, "size": {"x": 0.6, "y": 1.0},
            "drill": null, "layers": ["TopCopper"],
            "net": net.map(|(number, name)| serde_json::json!({"number": number, "name": name}))
        })
    };
    let footprint = |uuid: Uuid, reference: &str, value: &str, pads: Vec<serde_json::Value>| {
        serde_json::json!({
            "uuid": uuid, "reference": reference, "value": value,
            "footprint_id": "R0603", "position": {"x": uuid.as_u128() as f64, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper", "pads": pads
        })
    };
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::nil(),
        "nets": [{"number": 1, "name": "SDA"}, {"number": 2, "name": "SCL"}],
        "footprints": [
            footprint(FP_R1, "R1", "10k", vec![
                pad(0xf100, "1", Some((2, "SCL"))),
                pad(0xf101, "2", Some((2, "SCL"))),
            ]),
            footprint(FP_TP3, "TP3", "TestPoint", vec![pad(0xf300, "1", None)]),
        ]
    }))
    .unwrap();
    board.footprints[0].schematic_link = Some(SymbolLink::new(InstancePath::root(), [R1]));
    board.footprints[1].schematic_link = Some(SymbolLink::new(InstancePath::root(), [GONE]));
    board
}

struct Rig {
    app: Signex,
    root: PathBuf,
    _tmp: TempDir,
}

fn rig() -> Rig {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_path_buf();
    let root_sheet = sheet();
    let root = dir.join("root.snxsch");
    let text = SnxSchematic::new(root_sheet.clone())
        .write_string()
        .unwrap();
    std::fs::write(&root, text).unwrap();
    let board_path = dir.join("Proj.snxpcb");
    std::fs::write(&board_path, SnxPcb::new(board()).write_string().unwrap()).unwrap();
    let data = project_data(&dir);
    let prj = dir.join("Proj.snxprj");
    signex_types::project::write_project(&prj, &data).unwrap();

    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let id = app.document_state.mint_project_id();
    app.document_state
        .projects
        .push(signex_app::app::LoadedProject {
            id,
            path: prj,
            data,
            pending_libraries: Default::default(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
    app.document_state.active_project = Some(id);
    let engine = signex_engine::Engine::new_with_path(root_sheet, Some(root.clone())).unwrap();
    app.document_state.engines.insert(root.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "root".to_string(),
        path: root.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(root.clone());
    Rig {
        app,
        root,
        _tmp: tmp,
    }
}

fn report(rig: &Rig) -> &CompareReport {
    let state = rig
        .app
        .ui_state
        .compare_board
        .as_ref()
        .expect("dialog open");
    assert!(
        state.is_ready(),
        "the report is ready: {:?}",
        state.failure()
    );
    state.report().expect("a report")
}

fn pick(rig: &mut Rig, key: &EcoKey, direction: Direction) {
    let id = report(rig)
        .rows
        .iter()
        .find(|r| r.pcb.as_ref() == Some(key))
        .unwrap_or_else(|| panic!("no row for {key:?}: {:#?}", report(rig).rows))
        .id();
    settle(
        &mut rig.app,
        Message::from(CompareBoardMsg::RowDirectionPicked { row: id, direction }),
    );
}

fn root_sheet(rig: &Rig) -> &SchematicSheet {
    rig.app.document_state.engines[&rig.root].document()
}

fn pad_1() -> EcoKey {
    EcoKey::PadNet {
        footprint: FP_R1,
        pad: PAD_1,
    }
}

#[test]
fn a_board_net_change_and_a_board_only_part_go_to_the_schematic_in_one_undo_group() {
    let mut rig = rig();
    settle(&mut rig.app, menu_row("compare_board_with_schematic"));
    let moved = report(&rig)
        .rows
        .iter()
        .find(|r| r.pcb.as_ref() == Some(&pad_1()))
        .expect("pin 1 is on SCL on the board, SDA on the sheet")
        .clone();
    assert!(moved.allows(Direction::UpdateSchematic), "{moved:?}");
    assert_eq!(
        moved.action(Direction::UpdateSchematic),
        Some(CompareAction::MovePin)
    );
    assert_eq!(moved.direction, Direction::UpdatePcb, "never a default");

    pick(&mut rig, &pad_1(), Direction::UpdateSchematic);
    pick(
        &mut rig,
        &EcoKey::RemoveFootprint(FP_TP3),
        Direction::UpdateSchematic,
    );
    // Only the two rows go anywhere: the rest is skipped.
    let others: Vec<_> = report(&rig)
        .rows
        .iter()
        .filter(|r| r.direction == Direction::UpdatePcb)
        .map(|r| r.id())
        .collect();
    for row in others {
        settle(
            &mut rig.app,
            Message::from(CompareBoardMsg::RowDirectionPicked {
                row,
                direction: Direction::Skip,
            }),
        );
    }
    assert_eq!(report(&rig).counts().to_schematic, 2);
    let board_path = rig.root.with_file_name("Proj.snxpcb");
    let board_undo = |rig: &Rig| {
        rig.app
            .document_state
            .first_tab_board_engine(&board_path)
            .map(|e| e.undo_len())
    };
    let board_before = board_undo(&rig);

    settle(&mut rig.app, Message::from(CompareBoardMsg::ApplyRequested));
    assert!(rig.app.ui_state.compare_board.is_none(), "Apply closes it");
    let sheet = root_sheet(&rig);
    assert!(
        sheet.wires.iter().all(|w| w.uuid != RUN),
        "pin 1's run is off"
    );
    let tip = Point::new(43.18, 50.8).um_key();
    assert!(
        sheet
            .labels
            .iter()
            .any(|l| l.text == "SCL" && l.position.um_key() == tip),
        "an SCL label on pin 1's tip: {:?}",
        sheet.labels
    );
    let tp3 = sheet
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .expect("TP3 added");
    assert_eq!(
        tp3.uuid, GONE,
        "under its link's unit: the link holds again"
    );
    assert!(tp3.position.x > sheet.paper_mm().0, "off the page");
    assert_eq!(board_undo(&rig), board_before, "the board is not touched");

    // Compare again: pin 1 matches now.
    settle(&mut rig.app, menu_row("compare_board_with_schematic"));
    assert!(
        report(&rig)
            .rows
            .iter()
            .all(|r| r.pcb.as_ref() != Some(&pad_1())),
        "{:#?}",
        report(&rig).rows
    );
    assert!(
        report(&rig)
            .rows
            .iter()
            .all(|r| r.pcb.as_ref() != Some(&EcoKey::RemoveFootprint(FP_TP3))),
        "TP3 is linked to its part again"
    );
    settle(&mut rig.app, Message::from(CompareBoardMsg::CloseRequested));

    // One undo on the sheet takes both back.
    let index = rig
        .app
        .document_state
        .tabs
        .iter()
        .position(|t| t.path == rig.root)
        .unwrap();
    let window = rig.app.ui_state.main_window_id.unwrap();
    settle(
        &mut rig.app,
        Message::Tab {
            window_id: window,
            msg: signex_app::tab_bar::TabMessage::Select(index),
        },
    );
    settle(&mut rig.app, Message::Edit(EditMsg::Undo));
    let sheet = root_sheet(&rig);
    assert!(sheet.wires.iter().any(|w| w.uuid == RUN), "the run is back");
    assert!(sheet.symbols.iter().all(|s| s.reference != "TP3"));
    assert!(sheet.labels.iter().all(|l| l.position.um_key() != tip));
}

/// U1's unit A, on the root page.
const U1_A: Uuid = Uuid::from_u128(0x201);
/// U1's unit B, on the second root page.
const U1_B: Uuid = Uuid::from_u128(0x202);

/// U1, a two-unit part the board lacks, as unit `unit` with uuid `uuid`.
fn u1(sheet: &mut SchematicSheet, uuid: Uuid, unit: u32) {
    let lib = two_pin();
    let body_ref = sheet.embed_body(lib.clone()).unwrap();
    sheet.symbols.push(Symbol {
        uuid,
        lib_id: lib.id,
        body_ref,
        reference: "U1".to_string(),
        value: "Dual".to_string(),
        position: Point::new(101.6, 101.6),
        unit,
        ..Default::default()
    });
}

/// The rig with U1 split across two root pages: unit A on `root.snxsch`
/// (open), unit B on `page2.snxsch` (closed).
fn split_rig() -> (Rig, PathBuf) {
    let rig = rig();
    let dir = rig.root.parent().unwrap().to_path_buf();
    let mut root = root_sheet(&rig).clone();
    u1(&mut root, U1_A, 1);
    let mut page2 = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    u1(&mut page2, U1_B, 2);
    let page2_path = dir.join("page2.snxsch");
    let write = |path: &PathBuf, sheet: &SchematicSheet| {
        let text = SnxSchematic::new(sheet.clone()).write_string().unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(&rig.root, &root);
    write(&page2_path, &page2);
    let mut rig = rig;
    let engine = signex_engine::Engine::new_with_path(root, Some(rig.root.clone())).unwrap();
    rig.app
        .document_state
        .engines
        .insert(rig.root.clone(), engine);
    let project = &mut rig.app.document_state.projects[0];
    let mut page = project.data.sheets[0].clone();
    page.name = "page2.snxsch".to_string();
    page.filename = "page2.snxsch".to_string();
    project.data.sheets.push(page);
    signex_types::project::write_project(&project.path, &project.data).unwrap();
    (rig, page2_path)
}

/// The sheet at `path`: its engine's document when open, else the file.
fn sheet_at(rig: &Rig, path: &PathBuf) -> SchematicSheet {
    match rig.app.document_state.engines.get(path) {
        Some(engine) => engine.document().clone(),
        None => {
            let text = std::fs::read_to_string(path).unwrap();
            SnxSchematic::parse(&text).unwrap().sheet
        }
    }
}

/// #2691 review M3: root pages share the empty path, so a take must reach
/// the page file that holds its unit. A part's units are grouped per sheet
/// (`signex_net::design_parts_named`), so U1 on two root pages is two
/// parts, each Missing on board; Remove from schematic on both, in the one
/// Apply, deletes unit A from the root page and unit B from page 2.
#[test]
fn remove_from_schematic_reaches_each_root_page_that_holds_a_unit() {
    let (mut rig, page2) = split_rig();
    settle(&mut rig.app, menu_row("compare_board_with_schematic"));
    let rows = report(&rig).rows.clone();
    let removes: Vec<_> = rows
        .iter()
        .filter(|r| {
            r.action(Direction::UpdateSchematic) == Some(CompareAction::RemoveFromSchematic)
        })
        .collect();
    assert_eq!(removes.len(), 2, "U1 on each root page: {rows:#?}");
    for remove in &removes {
        assert!(remove.allows(Direction::UpdateSchematic), "{remove:?}");
    }
    let remove_ids: Vec<_> = removes.iter().map(|r| r.id()).collect();
    for row in rows.iter().map(|r| r.id()) {
        let direction = if remove_ids.contains(&row) {
            Direction::UpdateSchematic
        } else {
            Direction::Skip
        };
        settle(
            &mut rig.app,
            Message::from(CompareBoardMsg::RowDirectionPicked { row, direction }),
        );
    }
    settle(&mut rig.app, Message::from(CompareBoardMsg::ApplyRequested));
    settle(&mut rig.app, Message::from(CompareBoardMsg::ApplyConfirmed));
    assert!(rig.app.ui_state.compare_board.is_none(), "Apply closes it");
    let root = sheet_at(&rig, &rig.root.clone());
    assert!(
        root.symbols.iter().all(|s| s.uuid != U1_A),
        "unit A is gone"
    );
    let page2 = sheet_at(&rig, &page2);
    assert!(
        page2.symbols.iter().all(|s| s.uuid != U1_B),
        "unit B is gone too"
    );
    assert!(root.symbols.iter().any(|s| s.uuid == R1), "R1 is kept");
}

/// #3394 — TP3 placed on the board without a part (no link, as Place ▸
/// Component on a board leaves it): Update PCB keeps it, and Compare lists
/// it as Extra on board, skipped, its removal blocked with the reason, its
/// Update schematic adding TP3 to the root sheet off the page.
#[test]
fn a_footprint_placed_without_a_part_is_extra_on_board_and_goes_to_the_schematic() {
    let mut rig = rig();
    let board_path = rig.root.with_file_name("Proj.snxpcb");
    let mut unlinked = board();
    unlinked.footprints[1].schematic_link = None;
    std::fs::write(&board_path, SnxPcb::new(unlinked).write_string().unwrap()).unwrap();

    settle(&mut rig.app, menu_row("compare_board_with_schematic"));
    let key = EcoKey::RemoveFootprint(FP_TP3);
    let row = report(&rig)
        .rows
        .iter()
        .find(|r| r.pcb.as_ref() == Some(&key))
        .unwrap_or_else(|| panic!("TP3 has a row: {:#?}", report(&rig).rows))
        .clone();
    assert_eq!(row.kind, CompareKind::ExtraOnBoard);
    assert_eq!(row.direction, Direction::Skip, "Skip by default");
    assert_eq!(
        row.unavailable(Direction::UpdatePcb),
        Some(Unavailable::Board(EcoBlock::PlacedWithoutPart))
    );
    assert!(row.allows(Direction::UpdateSchematic), "{row:?}");
    assert_eq!(
        row.action(Direction::UpdateSchematic),
        Some(CompareAction::AddToSchematic)
    );

    for other in report(&rig).rows.clone() {
        let direction = if other.id() == row.id() {
            Direction::UpdateSchematic
        } else {
            Direction::Skip
        };
        settle(
            &mut rig.app,
            Message::from(CompareBoardMsg::RowDirectionPicked {
                row: other.id(),
                direction,
            }),
        );
    }
    assert_eq!(report(&rig).counts().to_schematic, 1);
    settle(&mut rig.app, Message::from(CompareBoardMsg::ApplyRequested));
    assert!(rig.app.ui_state.compare_board.is_none(), "Apply closes it");
    let sheet = root_sheet(&rig);
    let tp3 = sheet
        .symbols
        .iter()
        .find(|s| s.reference == "TP3")
        .expect("TP3 added");
    assert!(tp3.position.x > sheet.paper_mm().0, "off the page");
}
