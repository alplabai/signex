//! Caller-minted ids (#2429): a command list run twice from the same sheet
//! and the same `SequentialIds` gives the same document, ids included, and a
//! new id already in the sheet is refused.

use signex_types::object_id::{IdSource, SequentialIds};
use signex_types::schematic::{
    Bus, BusEntry, Junction, Label, LabelType, LibSymbol, NoConnect, Point, SchematicSheet,
    SelectedItem, SelectedKind, Symbol, TextNote, Wire,
};
use uuid::Uuid;

use crate::test_support::test_sheet;
use crate::{
    Command, Engine, EngineError, PlacementPayload, child_sheet_from_corners, new_sheet_entry,
};

/// One item of every kind a paste places, in `fresh_place_commands` order.
fn payload() -> PlacementPayload {
    let mut f = SchematicSheet::default();
    let lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:r"}"#).unwrap();
    f.lib_symbols.insert(lib.id.clone(), lib);
    let source = |n: u128| Uuid::from_u128(0xA00 + n);
    f.symbols.push(Symbol {
        uuid: source(1),
        lib_id: "lib:r".to_owned(),
        reference: "R1".to_owned(),
        position: Point::new(0.0, -20.0),
        unit: 1,
        ..Default::default()
    });
    f.wires.push(Wire {
        uuid: source(2),
        start: Point::new(0.0, 0.0),
        end: Point::new(20.0, 0.0),
        ..Default::default()
    });
    f.buses.push(Bus {
        uuid: source(3),
        start: Point::new(0.0, 30.0),
        end: Point::new(20.0, 30.0),
        ..Default::default()
    });
    f.bus_entries.push(BusEntry {
        uuid: source(4),
        position: Point::new(5.0, 30.0),
        size: (2.54, 2.54),
    });
    f.junctions.push(Junction {
        uuid: source(5),
        position: Point::new(40.0, 40.0),
        ..Default::default()
    });
    f.no_connects.push(NoConnect {
        uuid: source(6),
        position: Point::new(50.0, 0.0),
    });
    f.labels.push(Label {
        uuid: source(7),
        ..Label::new("N", Point::new(0.0, -10.0), LabelType::Net)
    });
    f.text_notes.push(TextNote {
        uuid: source(8),
        text: "note".into(),
        position: Point::new(0.0, 5.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        justify_h: Default::default(),
        justify_v: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
    });
    PlacementPayload::new(f)
}

/// Paste, break the pasted wire, place a sheet symbol and an entry on it:
/// four undo steps, every new id from `ids`.
fn run_steps(start: &SchematicSheet, ids: &mut SequentialIds) -> Engine {
    let mut engine = Engine::new(start.clone()).unwrap();
    let commands = payload()
        .place_commands(Point::new(10.0, 10.0), ids)
        .unwrap();
    engine.execute_batch(commands).unwrap();
    let wire = engine.document().wires[0].uuid;
    let new_wire = ids.next_id();
    let at = Point::new(20.0, 10.0);
    engine
        .execute(Command::BreakWire { wire, at, new_wire })
        .unwrap();
    let corners = (Point::new(50.0, 50.0), Point::new(80.0, 80.0));
    let child_sheet = child_sheet_from_corners(corners.0, corners.1, "sheet1", ids).unwrap();
    let sheet_id = child_sheet.uuid;
    let pin = new_sheet_entry(&child_sheet, Point::new(48.0, 60.0), "P1", None, ids);
    engine
        .execute(Command::PlaceChildSheet { child_sheet })
        .unwrap();
    engine
        .execute(Command::PlaceSheetPin { sheet_id, pin })
        .unwrap();
    engine
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn the_same_commands_twice_give_the_same_document_and_ids() {
    let start = test_sheet();
    let first = run_steps(&start, &mut SequentialIds::default());
    let second = run_steps(&start, &mut SequentialIds::default());
    assert_eq!(first.serialize().unwrap(), second.serialize().unwrap());
    let doc = first.document();
    assert_eq!(doc.symbols[0].uuid, id(1));
    let wire_ids: Vec<Uuid> = doc.wires.iter().map(|w| w.uuid).collect();
    assert_eq!(wire_ids, [id(2), id(9)]);
    assert_eq!(doc.buses[0].uuid, id(3));
    assert_eq!(doc.bus_entries[0].uuid, id(4));
    assert_eq!(doc.junctions[0].uuid, id(5));
    assert_eq!(doc.no_connects[0].uuid, id(6));
    assert_eq!(doc.labels[0].uuid, id(7));
    assert_eq!(doc.text_notes[0].uuid, id(8));
    assert_eq!(doc.child_sheets[0].uuid, id(10));
    assert_eq!(doc.child_sheets[0].pins[0].uuid, id(11));
}

/// The paste id map names, for every copied object, the new id its copy got.
#[test]
fn a_paste_returns_which_new_id_each_copied_object_got() {
    let placed = payload()
        .place_commands_mapped(Point::new(10.0, 10.0), &mut SequentialIds::default())
        .unwrap();
    let expected: Vec<(Uuid, Uuid)> = (1..=8).map(|n| (id(0xA00 + n), id(n))).collect();
    assert_eq!(placed.id_map, expected);
    let plain = payload()
        .place_commands(Point::new(10.0, 10.0), &mut SequentialIds::default())
        .unwrap();
    assert_eq!(
        format!("{:?}", placed.commands),
        format!("{plain:?}"),
        "the same commands as without the map"
    );
}

#[test]
fn undo_then_redo_keeps_every_id() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let done = engine.serialize().unwrap();
    for _ in 0..4 {
        engine.undo().unwrap().expect("an undo step");
    }
    assert!(engine.document().wires.is_empty());
    for _ in 0..4 {
        engine.redo().unwrap().expect("a redo step");
    }
    assert_eq!(engine.serialize().unwrap(), done);
}

/// `command` is refused with `IdInUse(taken)`; sheet and undo depth unchanged.
fn assert_refused(engine: &mut Engine, command: Command, taken: Uuid) {
    let before = engine.serialize().unwrap();
    let depth = engine.undo_depth();
    let refused = engine.execute(command);
    assert!(
        matches!(refused, Err(EngineError::IdInUse(got)) if got == taken),
        "{refused:?}"
    );
    assert_eq!(engine.serialize().unwrap(), before);
    assert_eq!(engine.undo_depth(), depth);
}

#[test]
fn break_wire_refuses_a_second_half_id_already_in_the_sheet() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let wire = engine.document().wires[1].uuid;
    let at = Point::new(25.0, 10.0);
    assert_refused(
        &mut engine,
        Command::BreakWire {
            wire,
            at,
            new_wire: id(8),
        },
        id(8),
    );
}

#[test]
fn a_sheet_symbol_reusing_an_id_is_refused() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let corners = (Point::new(100.0, 50.0), Point::new(130.0, 80.0));
    // A replay from a fresh source: the next ids are the sheet's own 1, 2, ...
    let ids = &mut SequentialIds::default();
    let mut child_sheet = child_sheet_from_corners(corners.0, corners.1, "sheet2", ids).unwrap();
    assert_refused(
        &mut engine,
        Command::PlaceChildSheet {
            child_sheet: child_sheet.clone(),
        },
        id(1),
    );
    // A fresh symbol id, but an entry that reuses one.
    child_sheet.uuid = id(500);
    child_sheet.pins.push(new_sheet_entry(
        &child_sheet,
        Point::new(98.0, 60.0),
        "A",
        None,
        ids,
    ));
    assert_refused(&mut engine, Command::PlaceChildSheet { child_sheet }, id(2));
}

#[test]
fn a_sheet_entry_reusing_an_id_is_refused() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let symbol = engine.document().child_sheets[0].clone();
    let pin = new_sheet_entry(
        &symbol,
        Point::new(82.0, 60.0),
        "P2",
        None,
        &mut SequentialIds::default(),
    );
    let sheet_id = symbol.uuid;
    assert_refused(&mut engine, Command::PlaceSheetPin { sheet_id, pin }, id(1));
}

#[test]
fn a_paste_reusing_an_id_in_the_sheet_is_refused_whole() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let before = engine.serialize().unwrap();
    let depth = engine.undo_depth();
    // A fresh source repeats id 1, which the first paste already placed.
    let commands = payload()
        .place_commands(Point::new(10.0, 40.0), &mut SequentialIds::default())
        .unwrap();
    let refused = engine.execute_batch(commands);
    assert!(matches!(refused, Err(EngineError::IdInUse(got)) if got == id(1)));
    assert_eq!(engine.serialize().unwrap(), before);
    assert_eq!(engine.undo_depth(), depth);
}

fn no_connect(n: u128, x: f64) -> Command {
    Command::PlaceNoConnect {
        no_connect: NoConnect {
            uuid: id(n),
            position: Point::new(x, 90.0),
        },
    }
}

/// The batch index sees ids placed earlier in the same batch.
#[test]
fn a_batch_placing_one_id_twice_is_refused() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    let refused = engine.execute_batch([no_connect(700, 0.0), no_connect(700, 5.0)]);
    assert!(matches!(refused, Err(EngineError::IdInUse(got)) if got == id(700)));
    assert!(engine.document().no_connects.is_empty());
}

/// The sheet's own uuid is in the id space (#3794): a placement under it
/// would get a new id on the next open.
#[test]
fn a_placement_under_the_sheet_uuid_is_refused() {
    let mut sheet = test_sheet();
    sheet.uuid = id(702);
    let mut engine = Engine::new(sheet).unwrap();
    assert_refused(&mut engine, no_connect(702, 0.0), id(702));
}

/// The batch index holds the sheet's own uuid too (#3794).
#[test]
fn a_batch_placing_under_the_sheet_uuid_is_refused() {
    let mut sheet = test_sheet();
    sheet.uuid = id(703);
    let mut engine = Engine::new(sheet).unwrap();
    let refused = engine.execute_batch([no_connect(704, 0.0), no_connect(703, 5.0)]);
    assert!(
        matches!(refused, Err(EngineError::IdInUse(got)) if got == id(703)),
        "{refused:?}"
    );
    assert!(engine.document().no_connects.is_empty());
}

/// An edit that is not a plain placement leaves the batch index stale, so an
/// id it brought into the sheet is refused later in the batch.
#[test]
fn a_batch_refuses_an_id_a_replaced_document_brought_in() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    let mut replaced = engine.document().clone();
    let Command::PlaceNoConnect { no_connect: held } = no_connect(701, 10.0) else {
        unreachable!()
    };
    replaced.no_connects.push(held);
    let replace = Command::ReplaceDocument {
        document: Box::new(replaced),
    };
    let refused = engine.execute_batch([no_connect(700, 0.0), replace, no_connect(701, 5.0)]);
    assert!(matches!(refused, Err(EngineError::IdInUse(got)) if got == id(701)));
}

/// An id deleted earlier in the batch is free again, as for single commands.
#[test]
fn a_batch_may_reuse_an_id_it_deleted() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    engine.execute(no_connect(700, 0.0)).unwrap();
    let delete = Command::DeleteSelection {
        items: vec![SelectedItem::new(id(700), SelectedKind::NoConnect)],
    };
    engine
        .execute_batch([delete, no_connect(700, 5.0)])
        .unwrap();
    assert_eq!(engine.document().no_connects[0].position.x, 5.0);
}

fn wire(n: u128, from: f64, to: f64) -> Command {
    Command::PlaceWireSegment {
        wire: Wire {
            uuid: id(n),
            start: Point::new(from, 0.0),
            end: Point::new(to, 0.0),
            ..Default::default()
        },
    }
}

fn engine_with_wire() -> Engine {
    let mut engine = Engine::new(test_sheet()).unwrap();
    engine.execute(wire(100, 0.0, 10.0)).unwrap();
    engine
}

/// A placement that folds a wire away frees its id for the rest of the batch.
#[test]
fn a_batch_may_reuse_an_id_a_wire_merge_removed() {
    let mut probe = engine_with_wire();
    probe.execute(wire(101, 10.0, 20.0)).unwrap();
    let kept: Vec<Uuid> = probe.document().wires.iter().map(|w| w.uuid).collect();
    assert_eq!(kept.len(), 1, "the collinear wires fold into one");
    let gone = if kept[0] == id(100) { 101 } else { 100 };

    let mut engine = engine_with_wire();
    engine
        .execute_batch([wire(101, 10.0, 20.0), no_connect(gone, 50.0)])
        .unwrap();
    assert_eq!(engine.document().no_connects[0].uuid, id(gone));
}

/// Every command that places an object under a caller-minted id refuses one
/// already in the sheet.
#[test]
fn every_placing_command_refuses_an_id_in_use() {
    let mut engine = run_steps(&test_sheet(), &mut SequentialIds::default());
    let taken = id(1);
    let f = payload().fragment().clone();
    let corners = (Point::new(100.0, 50.0), Point::new(130.0, 80.0));
    let ids = &mut SequentialIds::default();
    let sheet_taken = child_sheet_from_corners(corners.0, corners.1, "sheet2", ids).unwrap();
    assert_eq!(sheet_taken.uuid, taken);
    let mut pin_taken = sheet_taken.clone();
    pin_taken.uuid = id(900);
    let mut entry = new_sheet_entry(&pin_taken, Point::new(98.0, 60.0), "A", None, ids);
    entry.uuid = taken;
    pin_taken.pins.push(entry.clone());
    let at = Point::new(100.0, 100.0);
    let point = signex_types::schematic::NoConnect {
        uuid: taken,
        position: at,
    };
    let commands = vec![
        Command::BreakWire {
            wire: engine.document().wires[1].uuid,
            at: Point::new(25.0, 10.0),
            new_wire: taken,
        },
        Command::PlaceSymbol {
            symbol: Symbol {
                uuid: taken,
                ..f.symbols[0].clone()
            },
        },
        wire(1, 100.0, 110.0),
        Command::PlaceWireSegmentAsIs {
            wire: Wire {
                uuid: taken,
                ..f.wires[0].clone()
            },
        },
        Command::PlaceBus {
            bus: Bus {
                uuid: taken,
                ..f.buses[0].clone()
            },
        },
        Command::PlaceBusEntry {
            bus_entry: BusEntry {
                uuid: taken,
                ..f.bus_entries[0].clone()
            },
        },
        Command::PlaceJunction {
            junction: Junction {
                uuid: taken,
                ..f.junctions[0].clone()
            },
        },
        Command::PlaceNoConnect {
            no_connect: point.clone(),
        },
        Command::PlaceNoErcDirective {
            directive: signex_types::schematic::NoErcDirective::new(point.uuid, point.position),
        },
        Command::PlaceLabel {
            label: Label {
                uuid: taken,
                ..f.labels[0].clone()
            },
        },
        Command::PlaceTextNote {
            text_note: TextNote {
                uuid: taken,
                ..f.text_notes[0].clone()
            },
        },
        Command::PlaceSchDrawing {
            drawing: signex_types::schematic::SchDrawing::Line {
                uuid: taken,
                start: at,
                end: Point::new(110.0, 100.0),
                width: 0.2,
                stroke_color: None,
                locked: false,
            },
        },
        Command::PlaceChildSheet {
            child_sheet: sheet_taken,
        },
        Command::PlaceChildSheet {
            child_sheet: pin_taken,
        },
        Command::PlaceSheetPin {
            sheet_id: engine.document().child_sheets[0].uuid,
            pin: entry,
        },
    ];
    assert_eq!(commands.len(), 15);
    for command in commands {
        assert_refused(&mut engine, command, taken);
    }
}

/// A replacement that repeats a symbol or junction uuid is refused with the
/// save's own refusal, and the sheet is left as it was (#3755).
#[test]
fn a_replacement_that_repeats_a_symbol_or_junction_uuid_is_refused() {
    use signex_types::format::{FormatError, RepeatedUuidSite};

    let mut start = test_sheet();
    start.junctions.push(Junction {
        uuid: id(800),
        position: Point::new(0.0, 0.0),
        ..Default::default()
    });
    let mut engine = Engine::new(start).unwrap();
    let revision = engine.revision();
    let uuids = |engine: &Engine| {
        let doc = engine.document();
        let symbols: Vec<Uuid> = doc.symbols.iter().map(|s| s.uuid).collect();
        let junctions: Vec<Uuid> = doc.junctions.iter().map(|j| j.uuid).collect();
        (symbols, junctions)
    };
    let before = uuids(&engine);

    let mut two_symbols = engine.document().clone();
    let symbol = Symbol {
        uuid: id(801),
        reference: "R1".to_owned(),
        ..Default::default()
    };
    two_symbols.symbols.push(symbol.clone());
    two_symbols.symbols.push(Symbol {
        reference: "R2".to_owned(),
        ..symbol
    });
    let mut two_junctions = engine.document().clone();
    let held = two_junctions.junctions[0].clone();
    two_junctions.junctions.push(Junction {
        position: Point::new(5.0, 0.0),
        ..held
    });

    for (document, kind) in [(two_symbols, "symbol"), (two_junctions, "junction")] {
        let refused = engine
            .execute(Command::ReplaceDocument {
                document: Box::new(document),
            })
            .expect_err("a repeated uuid is refused");
        let format = std::error::Error::source(&refused)
            .and_then(|e| e.downcast_ref::<FormatError>())
            .unwrap_or_else(|| panic!("the save's refusal, got {refused:?}"));
        assert!(
            matches!(
                format,
                FormatError::RepeatedObjectUuid { kind: got, site: RepeatedUuidSite::Sheet, .. }
                    if *got == kind
            ),
            "{format:?}"
        );
        assert_eq!(engine.revision(), revision, "a refusal moves no revision");
        assert!(!engine.can_undo(), "a refusal records no step");
        assert_eq!(uuids(&engine), before, "the sheet is left as it was");
    }
}

/// Two parameter texts sharing a uuid, on two parts, are refused (their save
/// is not: the next load repairs them), and the sheet is left as it was.
#[test]
fn a_replacement_whose_field_texts_share_a_uuid_is_refused() {
    use signex_types::format::{FormatError, RepeatedUuidSite};

    let mut engine = Engine::new(test_sheet()).unwrap();
    let revision = engine.revision();
    let symbols = |engine: &Engine| -> Vec<Uuid> {
        engine.document().symbols.iter().map(|s| s.uuid).collect()
    };
    let before = symbols(&engine);

    let mut document = engine.document().clone();
    for (n, reference) in [(810, "R10"), (811, "R11")] {
        let mut symbol = Symbol {
            uuid: id(n),
            reference: reference.to_owned(),
            ..Default::default()
        };
        symbol.fields.insert("Tolerance".into(), "1%".into());
        let shown = symbol.new_field_text("Tolerance", id(812));
        symbol.field_texts.push(shown);
        document.symbols.push(symbol);
    }

    let refused = engine
        .execute(Command::ReplaceDocument {
            document: Box::new(document),
        })
        .expect_err("a repeated field text uuid is refused");
    assert!(
        matches!(refused, EngineError::RepeatedObjectUuid(_)),
        "{refused:?}"
    );
    let format = std::error::Error::source(&refused)
        .and_then(|e| e.downcast_ref::<FormatError>())
        .unwrap_or_else(|| panic!("the save's refusal, got {refused:?}"));
    assert!(
        matches!(
            format,
            FormatError::RepeatedObjectUuid {
                kind: "field text",
                site: RepeatedUuidSite::Sheet,
                ..
            }
        ),
        "{format:?}"
    );
    assert_eq!(engine.revision(), revision, "a refusal moves no revision");
    assert!(!engine.can_undo(), "a refusal records no step");
    assert_eq!(symbols(&engine), before, "the sheet is left as it was");
}

fn compile_mask(n: u128, x: f64) -> signex_types::schematic::SchDirective {
    signex_types::schematic::SchDirective::CompileMask {
        uuid: id(n),
        start: Point::new(x, 0.0),
        end: Point::new(x + 10.0, 5.0),
    }
}

fn place_directive(n: u128, x: f64) -> Command {
    Command::PlaceDirective {
        directive: compile_mask(n, x),
    }
}

fn union(n: u128, members: &[u128]) -> signex_types::schematic::SchUnion {
    signex_types::schematic::SchUnion {
        uuid: id(n),
        name: format!("Union {n}"),
        tags: Vec::new(),
        members: members.iter().map(|m| id(*m)).collect(),
        locked: false,
    }
}

fn create_union(n: u128, members: &[u128]) -> Command {
    Command::CreateUnion {
        union: union(n, members),
    }
}

/// No-connects 800 and 801, a directive 802 and a union 803 holding 801.
fn engine_with_directive_and_union() -> Engine {
    let mut sheet = test_sheet();
    for (n, x) in [(800, 0.0), (801, 5.0)] {
        sheet.no_connects.push(NoConnect {
            uuid: id(n),
            position: Point::new(x, 90.0),
        });
    }
    sheet.directives.push(compile_mask(802, 20.0));
    sheet.unions.push(union(803, &[801]));
    Engine::new(sheet).unwrap()
}

/// A directive whose id an object, a directive or a union of the sheet
/// already holds is refused, and nothing changes (#3777).
#[test]
fn a_directive_reusing_an_id_in_the_sheet_is_refused() {
    let mut engine = engine_with_directive_and_union();
    for taken in [800, 802, 803] {
        assert_refused(&mut engine, place_directive(taken, 50.0), id(taken));
    }
}

/// A union whose id an object, a directive or another union of the sheet
/// already holds is refused, and nothing changes (#3777).
#[test]
fn a_union_reusing_an_id_in_the_sheet_is_refused() {
    let mut engine = engine_with_directive_and_union();
    for taken in [800, 802, 803] {
        assert_refused(&mut engine, create_union(taken, &[800]), id(taken));
    }
}

/// A batch that repeats a directive or union id among its own commands is
/// refused whole (#3777).
#[test]
fn a_batch_repeating_a_directive_or_union_id_is_refused_whole() {
    let mut engine = engine_with_directive_and_union();
    let before = engine.serialize().unwrap();
    let depth = engine.undo_depth();
    let batches = [
        vec![place_directive(700, 30.0), place_directive(700, 60.0)],
        vec![place_directive(701, 30.0), create_union(701, &[800])],
        vec![create_union(702, &[800]), no_connect(702, 40.0)],
    ];
    for (batch, taken) in batches.into_iter().zip([700, 701, 702]) {
        let refused = engine.execute_batch(batch);
        assert!(
            matches!(refused, Err(EngineError::IdInUse(got)) if got == id(taken)),
            "{refused:?}"
        );
        assert_eq!(engine.serialize().unwrap(), before);
        assert_eq!(engine.undo_depth(), depth);
    }
}

/// Guard: a directive and a union under fresh ids are placed as before,
/// alone and in one batch.
#[test]
fn a_directive_and_a_union_under_fresh_ids_are_placed() {
    let mut engine = engine_with_directive_and_union();
    engine.execute(place_directive(710, 30.0)).unwrap();
    engine.execute(create_union(711, &[800])).unwrap();
    engine
        .execute_batch([
            no_connect(712, 70.0),
            place_directive(713, 60.0),
            create_union(714, &[712, 713]),
        ])
        .unwrap();
    let doc = engine.document();
    let directives: Vec<Uuid> = doc.directives.iter().map(|d| d.uuid()).collect();
    assert_eq!(directives, [id(802), id(710), id(713)]);
    let unions: Vec<Uuid> = doc.unions.iter().map(|u| u.uuid).collect();
    assert_eq!(unions, [id(803), id(711), id(714)]);
    assert_eq!(doc.unions[2].members, [id(712), id(713)]);
}
