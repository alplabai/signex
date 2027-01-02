//! Board-open integrity (#1886): a repeated object uuid is repaired.

use super::tests::empty_board;
use super::*;
use crate::pcb::{
    BoardText, Footprint, Pad, PadShape, PadType, PcbBoard, Point as PcbPoint, Segment, Via,
    ViaType, Zone,
};
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn pt(x: f64) -> PcbPoint {
    PcbPoint { x, y: 0.0 }
}

fn track(n: u128, end_x: f64) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: id(n),
        start: pt(0.0),
        end: pt(end_x),
        width: 0.2,
        layer: "TopCopper".into(),
        net: 0,
        unknown_columns: Default::default(),
    }
}

fn via(n: u128, x: f64) -> Via {
    Via {
        attributes: Default::default(),
        uuid: id(n),
        position: pt(x),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        via_type: ViaType::Through,
        unknown_columns: Default::default(),
    }
}

fn zone(n: u128, name: &str) -> Zone {
    Zone {
        uuid: id(n),
        net: 0,
        net_name: name.into(),
        layer: "TopCopper".into(),
        outline: vec![pt(0.0), pt(1.0)],
        holes: Vec::new(),
        priority: 0,
        fill_type: "solid".into(),
        thermal_relief: true,
        thermal_gap: 0.5,
        thermal_width: 0.5,
        clearance: 0.2,
        min_thickness: 0.2,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        unknown: Default::default(),
        locked: false,
    }
}

fn text(n: u128, body: &str) -> BoardText {
    BoardText {
        uuid: id(n),
        text: body.into(),
        position: pt(0.0),
        layer: "TopSilk".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn pad(n: u128, number: &str) -> Pad {
    Pad {
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: id(n),
        number: number.into(),
        pad_type: PadType::Smd,
        shape: PadShape::Rect,
        position: pt(0.0),
        size: pt(1.0),
        drill: None,
        layers: vec!["TopCopper".into()],
        net: None,
        roundrect_ratio: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        layer_sizes: None,
        removed_rings: Vec::new(),
        net_locked: false,
        thermal: Default::default(),
        mask: Default::default(),
    }
}

fn footprint(n: u128, reference: &str, pads: Vec<Pad>) -> Footprint {
    Footprint {
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: id(n),
        reference: reference.into(),
        value: String::new(),
        footprint_id: "x.snxfpt".into(),
        position: pt(0.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads,
        graphics: Vec::new(),
        properties: Vec::new(),
    }
}

fn reopen(board: &PcbBoard) -> PcbBoard {
    let text = SnxPcb::new(board.clone()).write_string().unwrap();
    SnxPcb::parse(&text).unwrap().board
}

fn board() -> PcbBoard {
    let mut board = empty_board();
    board.uuid = id(1);
    board
}

#[test]
fn a_unique_board_has_nothing_to_repair() {
    let mut b = board();
    b.segments = vec![track(10, 1.0), track(11, 2.0)];
    b.vias = vec![via(12, 1.0)];
    let loaded = reopen(&b);
    assert!(loaded.unknown.load_repairs.is_empty());
}

#[test]
fn an_exact_copy_of_a_track_is_dropped() {
    let mut b = board();
    b.segments = vec![track(10, 1.0), track(10, 1.0)];
    let mut loaded = reopen(&b);
    assert_eq!(loaded.segments.len(), 1);
    let repairs = loaded.take_load_repairs();
    assert!(matches!(repairs[..], [SheetLoadRepair::CopyDropped { .. }]));
    assert!(loaded.take_load_repairs().is_empty());
}

#[test]
fn a_different_track_with_a_taken_id_gets_a_new_one() {
    let mut b = board();
    b.segments = vec![track(10, 1.0), track(10, 2.0)];
    let loaded = reopen(&b);
    assert_eq!(loaded.segments.len(), 2);
    assert_eq!(loaded.segments[0].uuid, id(10));
    assert_ne!(loaded.segments[1].uuid, id(10));
    assert_eq!(loaded.segments[1].end.x, 2.0);
    // The new id is the same on every parse of the same file.
    assert_eq!(reopen(&b).segments[1].uuid, loaded.segments[1].uuid);
}

#[test]
fn every_kind_shares_one_id_space() {
    let mut b = board();
    b.footprints = vec![footprint(20, "R1", vec![pad(21, "1")])];
    b.segments = vec![track(20, 1.0)];
    b.vias = vec![via(21, 1.0)];
    b.zones = vec![zone(22, "GND")];
    b.texts = vec![text(22, "hello"), text(1, "board id")];
    let loaded = reopen(&b);
    let mut all: Vec<Uuid> = loaded.footprints.iter().map(|f| f.uuid).collect();
    all.extend(
        loaded
            .footprints
            .iter()
            .flat_map(|f| f.pads.iter().map(|p| p.uuid)),
    );
    all.extend(loaded.segments.iter().map(|s| s.uuid));
    all.extend(loaded.vias.iter().map(|v| v.uuid));
    all.extend(loaded.zones.iter().map(|z| z.uuid));
    all.extend(loaded.texts.iter().map(|t| t.uuid));
    all.push(loaded.uuid);
    let unique: std::collections::HashSet<_> = all.iter().collect();
    assert_eq!(unique.len(), all.len());
    assert_eq!(loaded.unknown.load_repairs.len(), 4);
}

/// `board` saved, then every `from` id in the text made `to`: a save refuses
/// two pads sharing an id (#3779), so a file holding them is made by hand.
fn reopen_with_id_repeated(board: &PcbBoard, from: u128, to: u128) -> PcbBoard {
    let text = SnxPcb::new(board.clone()).write_string().unwrap();
    let repeated = text.replace(&id(from).to_string(), &id(to).to_string());
    assert_ne!(repeated, text, "fixture: the id is in the file");
    SnxPcb::parse(&repeated).unwrap().board
}

#[test]
fn a_pad_copied_onto_another_footprint_is_kept_with_a_new_id() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![pad(30, "1")]),
        footprint(21, "R2", vec![pad(31, "1")]),
    ];
    let loaded = reopen_with_id_repeated(&b, 31, 30);
    assert_eq!(loaded.footprints[1].pads.len(), 1);
    assert_ne!(loaded.footprints[1].pads[0].uuid, id(30));
    assert_eq!(loaded.footprints[0].pads[0].uuid, id(30));
}

#[test]
fn a_reminted_pad_names_its_footprint_not_a_sheet_symbol() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![pad(30, "1")]),
        footprint(21, "R2", vec![pad(31, "1")]),
    ];
    let mut loaded = reopen_with_id_repeated(&b, 31, 30);
    let text = loaded.take_load_repairs()[0].describe();
    assert!(text.contains("on footprint R2"), "{text}");
    assert!(!text.contains("sheet symbol"), "{text}");
}

#[test]
fn a_footprint_carrying_the_board_id_is_not_silently_kept() {
    let mut b = board();
    b.footprints = vec![footprint(1, "R1", vec![pad(30, "1")])];
    let mut loaded = reopen(&b);
    assert_ne!(loaded.footprints[0].uuid, loaded.uuid);
    assert_eq!(loaded.footprints[0].pads.len(), 1);
    let repairs = loaded.take_load_repairs();
    assert!(matches!(
        repairs[..],
        [SheetLoadRepair::UuidReminted { ref object, .. }] if object.kind == "footprint"
    ));
    // The pad stays attached to the footprint across another save and read.
    assert_eq!(reopen(&loaded).footprints[0].pads.len(), 1);
}

/// #3801: the `[extras.footprints]` row of a footprint re-minted off the
/// board's id is that footprint's own (no other footprint may hold the id),
/// is read into it at load, and is saved under its new uuid next time.
#[test]
fn a_footprint_reminted_off_the_board_id_keeps_its_extras_row() {
    let mut b = board();
    let mut part = footprint(1, "R1", vec![pad(30, "1")]);
    part.locked = true;
    b.footprints = vec![part];
    let mut loaded = reopen(&b);
    assert!(loaded.footprints[0].locked, "the row was read at load");
    let new = loaded.footprints[0].uuid;
    assert_eq!(loaded.take_load_repairs().len(), 1, "one re-mint note");
    let text = SnxPcb::new(loaded).write_string().unwrap();
    // The old id is left only on the board itself; the row moved.
    assert_eq!(text.matches(&id(1).to_string()).count(), 1, "{text}");
    let again = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(again.footprints[0].uuid, new);
    assert!(again.footprints[0].locked, "the row follows the new uuid");
    assert!(again.unknown.load_repairs.is_empty());
}

fn drawing(n: u128, kind: &str, x: f64) -> crate::pcb::BoardGraphic {
    crate::pcb::BoardGraphic {
        uuid: id(n),
        graphic_type: kind.into(),
        layer: "TopSilkscreen".into(),
        width: 0.1,
        start: Some(pt(x)),
        end: Some(PcbPoint { x: x + 4.0, y: 3.0 }),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled: false,
    }
}

/// #2424: a text frame's id, text (line breaks included) and text height
/// come back from the file as they were saved.
#[test]
fn a_text_frame_round_trips_with_its_id_text_and_height() {
    let mut b = board();
    let mut frame = drawing(40, "text_frame", 1.0);
    frame.text = "REV A\nBOARD \"2\" = x".into();
    frame.font_size = 1.5;
    b.graphics = vec![drawing(41, "line", 0.0), frame];
    let loaded = reopen(&b);
    assert!(loaded.unknown.load_repairs.is_empty());
    assert_eq!(loaded.graphics, b.graphics);
}

/// #2424: drawings saved before they had ids get one each on load, the
/// same on every read, with no repair note, and two equal ones both stay.
#[test]
fn drawings_saved_without_ids_get_stable_ones_silently() {
    let mut b = board();
    b.graphics = vec![
        drawing(0, "line", 0.0),
        drawing(0, "line", 0.0),
        drawing(0, "rect", 5.0),
    ];
    let text = SnxPcb::new(b).write_string().unwrap();
    let first = SnxPcb::parse(&text).unwrap().board;
    let again = SnxPcb::parse(&text).unwrap().board;
    assert!(first.unknown.load_repairs.is_empty());
    assert_eq!(first.graphics.len(), 3, "equal old drawings both stay");
    let ids: Vec<Uuid> = first.graphics.iter().map(|g| g.uuid).collect();
    assert!(ids.iter().all(|u| !u.is_nil() && *u != first.uuid));
    assert_ne!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
    let again_ids: Vec<Uuid> = again.graphics.iter().map(|g| g.uuid).collect();
    assert_eq!(ids, again_ids, "every read names them alike");
}

fn drilled(n: u128, number: &str, shape: &str) -> Pad {
    Pad {
        pad_type: PadType::Thru,
        drill: Some(crate::pcb::DrillDef {
            diameter: 0.4,
            shape: shape.into(),
            slot: None,
        }),
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        ..pad(n, number)
    }
}

/// #3779: `[extras.pads]` is keyed by pad uuid, so two pads sharing one
/// would save one pad's drill shape over the other's. The save refuses.
#[test]
fn a_board_whose_pads_share_a_uuid_is_not_saved() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![drilled(30, "1", "round")]),
        footprint(21, "R2", vec![drilled(30, "1", "square")]),
    ];
    let err = match SnxPcb::new(b).write_string() {
        Ok(_) => panic!("a board whose pads share a uuid was saved"),
        Err(err) => err,
    };
    assert!(
        matches!(
            &err,
            FormatError::RepeatedObjectUuid {
                kind: "pad",
                uuid,
                site: RepeatedUuidSite::Board { first, second },
            } if *uuid == id(30).to_string() && first == "R1" && second == "R2"
        ),
        "{err}"
    );
}

/// #3779: a file already saved with two pads on one uuid has one
/// `[extras.pads]` row for both, so the pad given a new uuid on load took a
/// row that may not be its own. The load says so.
#[test]
fn a_reminted_pad_that_took_a_shared_pad_row_is_noted() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![drilled(30, "1", "round")]),
        footprint(21, "R2", vec![drilled(31, "1", "")]),
    ];
    let mut loaded = reopen_with_id_repeated(&b, 31, 30);
    let pad = &loaded.footprints[1].pads[0];
    assert_ne!(pad.uuid, id(30));
    let shape = pad.drill.as_ref().map(|d| d.shape.as_str());
    assert_eq!(shape, Some("round"), "fixture: R2's pad took R1's row");
    let notes: Vec<String> = loaded
        .take_load_repairs()
        .iter()
        .map(SheetLoadRepair::describe)
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].contains("on footprint R2"), "{notes:?}");
    assert!(notes[1].contains("already damaged"), "{notes:?}");
}

/// #3800: the pad that kept the shared uuid read the same row, so the note
/// names it too.
#[test]
fn a_shared_pad_row_note_names_the_pad_that_kept_the_uuid() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![drilled(30, "7", "round")]),
        footprint(21, "R2", vec![drilled(31, "1", "")]),
    ];
    let mut loaded = reopen_with_id_repeated(&b, 31, 30);
    let notes: Vec<String> = loaded
        .take_load_repairs()
        .iter()
        .map(SheetLoadRepair::describe)
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes[1].contains("on footprint R2 shared uuid"),
        "{notes:?}"
    );
    assert!(notes[1].contains("with pad 7 on footprint R1"), "{notes:?}");
}

/// A re-minted pad with no `[extras.pads]` row took nothing: no note.
#[test]
fn a_reminted_pad_without_a_pad_row_has_no_note() {
    let mut b = board();
    b.footprints = vec![
        footprint(20, "R1", vec![drilled(30, "1", "")]),
        footprint(21, "R2", vec![drilled(31, "1", "")]),
    ];
    let loaded = reopen_with_id_repeated(&b, 31, 30);
    assert_eq!(loaded.unknown.load_repairs.len(), 1);
}

/// Messages names only the first 20 repairs, so each shared-row note comes
/// right after its pad's re-mint, not after every re-mint.
#[test]
fn shared_row_notes_follow_their_remints_so_the_first_twenty_show_one() {
    let mut b = board();
    b.footprints = (0..22u128)
        .map(|n| {
            let shape = if n == 0 { "round" } else { "" };
            let reference = format!("R{}", n + 1);
            footprint(0x100 + n, &reference, vec![drilled(0x200 + n, "1", shape)])
        })
        .collect();
    let mut text = SnxPcb::new(b).write_string().unwrap();
    for n in 1..22u128 {
        text = text.replace(&id(0x200 + n).to_string(), &id(0x200).to_string());
    }
    let repairs = SnxPcb::parse(&text).unwrap().board.unknown.load_repairs;
    assert_eq!(repairs.len(), 42, "21 re-mints, each with its note");
    assert!(
        repairs[..20]
            .iter()
            .any(|r| matches!(r, SheetLoadRepair::PadRowShared { .. })),
        "{repairs:?}"
    );
}
