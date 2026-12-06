//! #3499: the rings Remove Unused Pad Shapes took off a via, a footprint pad
//! or a free pad ride the optional `removed_rings` cell (a free pad's key)
//! and need `snxpcb/1.21`, which an older build opens read-only. A board
//! without one keeps its token and bytes, and a cell that does not name
//! distinct copper layers the item spans is a load error naming the row.

use uuid::Uuid;

use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{DrillDef, Footprint, Pad, PadShape, PadType, PcbBoard, Point, Via, ViaType};

const INNER: &str = "Inner1Copper;Inner2Copper";

fn rings(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|t| t.to_string()).collect()
}

fn via(removed: &[&str]) -> Via {
    Via {
        uuid: Uuid::from_u128(0x31),
        position: Point::new(1.0, 2.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: rings(removed),
        attributes: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn pad(pad_type: PadType, removed: &[&str]) -> Pad {
    Pad {
        uuid: Uuid::from_u128(0x41),
        number: "1".into(),
        pad_type,
        shape: PadShape::Circle,
        position: Point::new(0.0, 0.0),
        size: Point::new(1.6, 1.6),
        drill: Some(DrillDef {
            diameter: 0.8,
            shape: String::new(),
            slot: None,
        }),
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: None,
        roundrect_ratio: 0.0,
        rotation: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        net_locked: false,
        layer_sizes: None,
        removed_rings: rings(removed),
        thermal: Default::default(),
        mask: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn footprint(pads: Vec<Pad>) -> Footprint {
    Footprint {
        cutouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::from_u128(1),
        reference: "J1".into(),
        value: String::new(),
        footprint_id: "x.snxfpt".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads,
        graphics: Vec::new(),
        properties: Vec::new(),
    }
}

/// A board with a through via, a through-hole footprint pad and a free
/// through-hole pad, each with the rings `via`, `fp` and `free` removed.
fn board(via_rings: &[&str], fp_rings: &[&str], free_rings: &[&str]) -> PcbBoard {
    let mut board = empty_board();
    board.vias.push(via(via_rings));
    board
        .footprints
        .push(footprint(vec![pad(PadType::Thru, fp_rings)]));
    let mut free = pad(PadType::Thru, free_rings);
    free.uuid = Uuid::from_u128(0x51);
    board.free.pads.push(free);
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

#[test]
fn removed_rings_round_trip_as_snxpcb_1_21_on_vias_pads_and_free_pads() {
    let inner = ["Inner1Copper", "Inner2Copper"];
    let board = board(&inner, &["Inner2Copper"], &["Inner1Copper"]);
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_21, "{text}");
    assert!(text.contains("removed_rings"), "{text}");
    assert!(
        text.contains(INNER),
        "the cell joins the tokens with ;: {text}"
    );
    let back = SnxPcb::parse(&text).expect("parse");
    assert!(!back.is_from_newer_minor(), "this build edits 1.21");
    assert_eq!(back.board.vias[0].removed_rings, rings(&inner));
    assert_eq!(
        back.board.footprints[0].pads[0].removed_rings,
        rings(&["Inner2Copper"])
    );
    assert_eq!(
        back.board.free.pads[0].removed_rings,
        rings(&["Inner1Copper"])
    );
    assert!(back.board.vias[0].unknown_columns.is_empty(), "not foreign");
    assert_eq!(save(&back.board), text, "a second save is the same bytes");
}

#[test]
fn a_board_without_removed_rings_keeps_its_token_and_bytes() {
    let plain = board(&[], &[], &[]);
    let before = save(&plain);
    assert!(!before.contains("removed_rings"), "{before}");
    assert_ne!(token_of(&before), SNXPCB_FORMAT_V1_21, "{before}");
    let back = SnxPcb::parse(&before).expect("parse");
    assert_eq!(save(&back.board), before, "byte for byte");

    let mut edited = plain.clone();
    edited.vias[0].removed_rings = rings(&["Inner1Copper"]);
    assert_eq!(token_of(&save(&edited)), SNXPCB_FORMAT_V1_21);
    edited.vias[0].removed_rings.clear();
    assert_eq!(
        save(&edited),
        before,
        "clearing the list writes the old file"
    );
}

#[test]
fn each_item_kind_alone_raises_the_token() {
    const ONE: &[&str] = &["Inner1Copper"];
    const NONE: &[&str] = &[];
    for (via_rings, fp_rings, free_rings) in
        [(ONE, NONE, NONE), (NONE, ONE, NONE), (NONE, NONE, ONE)]
    {
        let board = board(via_rings, fp_rings, free_rings);
        assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_21);
    }
}

#[test]
fn an_older_build_opens_a_1_21_board_read_only_and_refuses_its_save() {
    let text = save(&board(&["Inner1Copper"], &[], &[]));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_19,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    assert!(older.is_newer_minor(token_of(&text)));
    assert!(older.refuse_save(SNXPCB_FORMAT_V1_21).is_err());
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_21));
    assert!(SNXPCB_VERSION.is_newer_minor("snxpcb/1.99"));
}

/// The load error `text` gives, which must name `block`, `row` and the
/// `removed_rings` field.
fn assert_refused(text: &str, block: &str, row: usize) {
    match SnxPcb::parse(text).map(|_| ()) {
        Err(FormatError::TsvFieldParse {
            block: b,
            row: r,
            field,
            ..
        }) => {
            assert_eq!(
                (b.as_str(), r, field.as_str()),
                (block, row, "removed_rings")
            );
        }
        other => panic!("expected a load error naming the row, got {other:?}"),
    }
}

#[test]
fn a_malformed_via_cell_is_a_load_error_not_an_empty_list() {
    let text = save(&board(&["Inner1Copper", "Inner2Copper"], &[], &[]));
    for bad in [
        "Inner1Copper;Inner1Copper",
        "Inner1Copper;Silk",
        "Inner1Copper;",
        "Inner1Copper;NoSuchLayer",
    ] {
        assert_refused(&text.replace(INNER, bad), "vias", 0);
    }
}

#[test]
fn a_stale_token_outside_a_blind_vias_span_loads_saves_and_takes_no_effect() {
    let mut board = board(&["Inner1Copper"], &[], &[]);
    board.vias[0].via_type = ViaType::Blind;
    board.vias[0].layers = vec!["TopCopper".into(), "Inner1Copper".into()];
    let text = save(&board);
    assert!(text.contains("removed_rings"), "{text}");
    let outside = text.replacen("Inner1Copper\n", "Inner2Copper;Inner9Copper\n", 1);
    assert_ne!(outside, text, "the cell is the last of the row");
    let back = SnxPcb::parse(&outside).expect("a stale token loads");
    let via = &back.board.vias[0];
    assert_eq!(via.removed_rings, rings(&["Inner2Copper", "Inner9Copper"]));
    assert!(
        via.effective_rings().is_empty(),
        "no effect outside the span"
    );
    assert_eq!(save(&back.board), outside, "saved back byte for byte");
}

#[test]
fn a_malformed_pad_cell_and_free_pad_key_are_load_errors() {
    const FIRST: &str = "Inner1Copper";
    let text = save(&board(&[], &[FIRST], &[]));
    let repeated = text.replacen(FIRST, "Inner1Copper;Inner1Copper", 1);
    assert_refused(&repeated, "pads", 0);
    let text = save(&board(&[], &[], &[FIRST]));
    assert_refused(&text.replacen(FIRST, "Bogus", 1), "free.pads", 0);
}

#[test]
fn a_surface_pad_with_a_stale_token_loads_saves_and_takes_no_effect() {
    let mut smd = empty_board();
    smd.footprints
        .push(footprint(vec![pad(PadType::Smd, &["TopCopper"])]));
    let text = save(&smd);
    assert!(text.contains("removed_rings"), "{text}");
    let back = SnxPcb::parse(&text).expect("a stale token loads");
    let pad = &back.board.footprints[0].pads[0];
    assert_eq!(pad.removed_rings, rings(&["TopCopper"]));
    assert!(
        pad.effective_rings().is_empty(),
        "a surface pad has no ring"
    );
    assert_eq!(save(&back.board), text, "saved back byte for byte");
}

#[test]
fn a_cell_that_is_not_copper_tokens_is_still_a_load_error() {
    let text = save(&board(&["Inner1Copper", "Inner2Copper"], &[], &[]));
    for bad in [
        "Inner1Copper,Inner2Copper",
        "inner1copper",
        "Inner01Copper",
        ";",
    ] {
        assert_refused(&text.replace(INNER, bad), "vias", 0);
    }
}

#[test]
fn the_writer_refuses_a_list_it_could_not_read_back() {
    let board = board(&["Inner1Copper", "Inner1Copper"], &[], &[]);
    assert!(SnxPcb::new(board).write_string().is_err());
}

/// The refusal names the block, the row, the item and the token, not a
/// number that is not finite.
#[test]
fn a_save_refusal_names_the_item_and_the_token() {
    let mut via_board = board(&["Inner1Copper", "Silk"], &[], &[]);
    via_board.vias[0].uuid = Uuid::from_u128(0x77);
    let error = SnxPcb::new(via_board).write_string().unwrap_err();
    let FormatError::UnwritableField {
        block, row, field, ..
    } = &error
    else {
        panic!("not an unwritable field: {error:?}");
    };
    assert_eq!(
        (block.as_str(), *row, field.as_str()),
        ("vias", 0, "removed_rings")
    );
    let message = error.to_string();
    assert!(
        message.contains("\"Silk\" is not a copper layer"),
        "{message}"
    );
    assert!(
        message.contains(&Uuid::from_u128(0x77).to_string()),
        "{message}"
    );
    let repeated = board(&[], &["Inner2Copper", "Inner2Copper"], &[]);
    let message = SnxPcb::new(repeated)
        .write_string()
        .unwrap_err()
        .to_string();
    assert!(message.contains("pad 1 of J1"), "{message}");
    assert!(
        message.contains("Inner2Copper is listed twice"),
        "{message}"
    );
}

/// A list of stale tokens alone keeps its data, so it still writes 1.21.
#[test]
fn a_list_of_stale_tokens_alone_still_writes_1_21() {
    let mut smd = empty_board();
    smd.footprints
        .push(footprint(vec![pad(PadType::Smd, &["Inner5Copper"])]));
    assert_eq!(snxpcb_token(&smd), SNXPCB_FORMAT_V1_21);
    assert_eq!(token_of(&save(&smd)), SNXPCB_FORMAT_V1_21);
}

/// With the content of a lower token (a dimension that is not aligned), a
/// ring still writes 1.21, and clearing the last ring writes what the rest
/// of the board needs. Once the dimension kinds of #2906 write 1.20, this is
/// the 1.20 / 1.21 pair.
#[test]
fn a_ring_outranks_lower_content_and_clearing_it_writes_that_token() {
    let mut both = board(&["Inner1Copper"], &[], &[]);
    let mut dimension = crate::pcb_dimension::LinearDimension::new(
        Uuid::from_u128(0x91),
        Point::new(0.0, 0.0),
        Point::new(20.0, 5.0),
        -2.5,
    );
    dimension.kind = crate::pcb_dimension_kind::DimensionKind::Horizontal;
    both.free.dimensions.push(dimension);
    let lower = {
        let mut cleared = both.clone();
        cleared.vias[0].removed_rings.clear();
        snxpcb_token(&cleared)
    };
    assert_ne!(lower, SNXPCB_FORMAT_V1, "the dimension needs its own token");
    assert_ne!(lower, SNXPCB_FORMAT_V1_21);
    assert_eq!(token_of(&save(&both)), SNXPCB_FORMAT_V1_21);
    both.vias[0].removed_rings.clear();
    let text = save(&both);
    assert_eq!(token_of(&text), lower, "back to the dimension's token");
    assert!(!text.contains("removed_rings"), "{text}");
}
