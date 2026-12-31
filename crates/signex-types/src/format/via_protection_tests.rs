//! #2576 — a via's hole protection (fill, plug side, cap) and the via types
//! stored with the layer stack: written only when set, read back as saved,
//! and a board with either writes `snxpcb/1.15`, which a build that knows
//! only 1.14 opens read-only. A board with neither keeps its token, byte
//! for byte.

use uuid::Uuid;

use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point, Via, ViaAttributes, ViaType};
use crate::pcb_stack::{LayerStack, StackViaType};
use crate::pcb_via_protection::{Ipc4761, PlugSide, ViaFill, ViaProtection};

fn via(attributes: ViaAttributes) -> Via {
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
        removed_rings: Vec::new(),
        attributes,
        unknown_columns: Default::default(),
    }
}

fn plugged() -> ViaAttributes {
    let preset = Ipc4761::IVA.preset().expect("IV-a has settings");
    ViaProtection {
        plug_from: PlugSide::Both,
        tented_bottom: true,
        ..preset
    }
    .applied_to(ViaAttributes::default())
}

fn stack_type(protection: ViaProtection) -> StackViaType {
    StackViaType {
        kind: ViaType::Through,
        from: "TopCopper".into(),
        to: "BottomCopper".into(),
        diameter_mm: 0.45,
        drill_mm: 0.2,
        protection,
        read: Default::default(),
    }
}

fn board_with_types(types: Vec<StackViaType>) -> PcbBoard {
    let mut board = empty_board();
    board.stackup = Some(LayerStack {
        via_types: types,
        ..LayerStack::derived(&board.layers, board.thickness)
    });
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn token_of(text: &str) -> &str {
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("format = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

/// The policy of a build that stops at `snxpcb/1.14`, before batch P1.
fn one_fourteen() -> FormatVersion {
    FormatVersion {
        current: SNXPCB_FORMAT_POCKETS,
        readable: &[
            "snxpcb/1",
            "snxpcb/1.1",
            "snxpcb/1.2",
            "snxpcb/1.3",
            SNXPCB_FORMAT_V1,
            SNXPCB_FORMAT_LAYER_COLORS,
            SNXPCB_FORMAT_ROOMS,
            SNXPCB_FORMAT_BOARD_SKETCH_TARGETS,
            SNXPCB_FORMAT_V1_8,
            SNXPCB_FORMAT_V1_9,
            SNXPCB_FORMAT_V1_10,
            SNXPCB_FORMAT_V1_11,
            SNXPCB_FORMAT_V1_12,
            SNXPCB_FORMAT_V1_13,
            SNXPCB_FORMAT_POCKETS,
        ],
        ..SNXPCB_VERSION
    }
}

#[test]
fn a_via_fill_plug_and_cap_write_1_15_and_round_trip() {
    let mut board = empty_board();
    board.vias.push(via(plugged()));
    let mut capped = via(Ipc4761::VII
        .preset()
        .expect("VII has settings")
        .applied_to(ViaAttributes::default()));
    capped.uuid = Uuid::from_u128(0x32);
    board.vias.push(capped);
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
    for cell in ["via_fill", "plug_from", "capped", "conductive", "both"] {
        assert!(text.contains(cell), "{cell} missing: {text}");
    }
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor(), "this build reads 1.15");
    assert_eq!(file.board.vias, board.vias);
    assert_eq!(
        ViaProtection::of_via(&file.board.vias[1]).class(),
        Ipc4761::VII
    );
    assert_eq!(file.write_string().unwrap(), text, "byte-identical re-save");
}

#[test]
fn stored_via_types_write_1_15_and_round_trip() {
    let filled = ViaProtection {
        fill: ViaFill::Resin,
        tented_top: true,
        ..ViaProtection::default()
    };
    let board = board_with_types(vec![
        stack_type(ViaProtection::default()),
        stack_type(filled),
    ]);
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
    assert!(text.contains("[[stackup.via_types]]"), "{text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor());
    assert_eq!(file.board.stackup, board.stackup);
    assert_eq!(file.write_string().unwrap(), text, "byte-identical re-save");
}

/// #4469: a board saved before #4469 wrote a stored type's tenting keys
/// only when `true`. Its I-a, I-b and V tables now read as covered where a
/// key is missing, and re-save byte for byte while the type is unchanged;
/// changing the type writes both keys.
#[test]
fn an_old_stored_types_table_re_saves_byte_for_byte() {
    let open = |top: bool| ViaProtection {
        tented_top: top,
        ..ViaProtection::default()
    };
    let filled = ViaProtection {
        fill: ViaFill::Resin,
        ..ViaProtection::default()
    };
    // What this build writes, and the edit that makes the older bytes.
    let cases = [
        (open(true), "tented_bottom = false\n", ""),
        (
            open(true),
            "tented_bottom = false\n",
            "tented_bottom = true\n",
        ),
        (filled, "tented_top = false\ntented_bottom = false\n", ""),
    ];
    for (protection, now, then) in cases {
        let text = save(&board_with_types(vec![stack_type(protection)]));
        assert!(text.contains(now), "{now:?} in {text}");
        let old = text.replacen(now, then, 1);
        let mut file = SnxPcb::parse(&old).unwrap();
        let types = &mut file.board.stackup.as_mut().expect("a stack").via_types;
        assert!(
            types[0].protection.tented_bottom,
            "a missing key is covered"
        );
        assert_eq!(file.write_string().unwrap(), old, "byte-identical re-save");
        let types = &mut file.board.stackup.as_mut().expect("a stack").via_types;
        types[0].protection.plug_from = PlugSide::Both;
        let changed = file.write_string().unwrap();
        assert!(changed.contains("tented_top = "), "{changed}");
        assert!(changed.contains("tented_bottom = true"), "{changed}");
    }
}

/// Tenting alone has been stored since #2378: it keeps the board's token.
/// Taking the last fill off writes the bytes the board had before.
#[test]
fn a_board_without_hole_protection_or_via_types_keeps_its_token() {
    let tented = ViaAttributes {
        top: crate::pcb::ViaMaskSide {
            tented: true,
            ..Default::default()
        },
        ..ViaAttributes::default()
    };
    let mut board = empty_board();
    board.vias.push(via(tented));
    let before = save(&board);
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1, "{before}");
    for cell in ["via_fill", "plug_from", "capped", "via_types"] {
        assert!(!before.contains(cell), "{cell} written: {before}");
    }
    board.vias[0].attributes.fill = ViaFill::Resin;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_15);
    board.vias[0].attributes.fill = ViaFill::None;
    assert_eq!(save(&board), before, "the file is what it was");
}

/// A build whose policy stops at `snxpcb/1.14` sees a board with via
/// protection or stored via types as newer: it opens it read-only and
/// refuses its saves instead of dropping them.
#[test]
fn via_protection_opens_read_only_in_a_build_that_knows_only_1_14() {
    let mut protected = empty_board();
    protected.vias.push(via(plugged()));
    let typed = board_with_types(vec![stack_type(ViaProtection::default())]);
    let older = one_fourteen();
    for board in [protected, typed] {
        let text = save(&board);
        let token = token_of(&text);
        assert_eq!(token, SNXPCB_FORMAT_V1_15);
        assert!(older.is_newer_minor(token), "{token}");
        assert!(older.refuse_save(token).is_err(), "{token}");
    }
}
