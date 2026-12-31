//! A track's and via's lock (#2407) and mask settings (#2378) survive a save and a
//! load, and a board that sets none re-saves without their columns. A via
//! side is covered unless its cell marks it open (#4469).

use super::tests::empty_board;
use super::*;
use crate::pcb::{
    MaskExpansion, Point as PcbPoint, Segment, TrackAttributes, Via, ViaAttributes, ViaMaskSide,
    ViaType,
};
use uuid::Uuid;

fn track(n: u128, attributes: TrackAttributes) -> Segment {
    Segment {
        uuid: Uuid::from_u128(0x10 + n),
        start: PcbPoint {
            x: 0.0,
            y: n as f64,
        },
        end: PcbPoint {
            x: 5.0,
            y: n as f64,
        },
        width: 0.25,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        attributes,
        unknown_columns: Default::default(),
    }
}

fn via(n: u128, attributes: ViaAttributes) -> Via {
    Via {
        uuid: Uuid::from_u128(0x20 + n),
        position: PcbPoint {
            x: 1.0,
            y: n as f64,
        },
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        layer_sizes: None,
        removed_rings: Vec::new(),
        locked: false,
        attributes,
        unknown_columns: Default::default(),
    }
}

#[test]
fn default_settings_write_no_new_column() {
    let mut board = empty_board();
    board.segments.push(track(1, TrackAttributes::default()));
    board.vias.push(via(1, ViaAttributes::default()));
    let text = SnxPcb::new(board).write_string().unwrap();
    for column in [
        "locked",
        "paste_mask",
        "solder_mask",
        "tented_top",
        "end_cap",
    ] {
        assert!(!text.contains(column), "{column} written: {text}");
    }
    assert_eq!(SnxPcb::parse(&text).unwrap().write_string().unwrap(), text);
}

#[test]
fn track_and_via_settings_round_trip_beside_default_neighbours() {
    let locked_track = TrackAttributes {
        paste_mask: MaskExpansion::Manual { mm: 0.05 },
        solder_mask: MaskExpansion::Manual { mm: -0.1 },
        ..TrackAttributes::default()
    };
    let tented_via = ViaAttributes {
        top: ViaMaskSide {
            expansion: MaskExpansion::Manual { mm: 0.075 },
            tented: false,
        },
        bottom: ViaMaskSide {
            expansion: MaskExpansion::Rule,
            tented: true,
        },
        from_hole_edge: true,
        ..ViaAttributes::default()
    };
    let mut board = empty_board();
    board.segments.push(track(1, TrackAttributes::default()));
    board.segments.push(Segment {
        locked: true,
        ..track(2, locked_track)
    });
    board.vias.push(Via {
        locked: true,
        ..via(1, tented_via)
    });
    board.vias.push(via(2, ViaAttributes::default()));
    let text = SnxPcb::new(board).write_string().unwrap();
    let parsed = SnxPcb::parse(&text).unwrap();
    let b = &parsed.board;
    assert_eq!(b.segments[0].attributes, TrackAttributes::default());
    assert_eq!(b.segments[1].attributes, locked_track);
    assert_eq!(b.vias[0].attributes, tented_via);
    assert_eq!(b.vias[1].attributes, ViaAttributes::default());
    assert!(!b.segments[0].locked && b.segments[1].locked && b.vias[0].locked);
    assert!(
        b.segments.iter().all(|s| s.unknown_columns.is_empty())
            && b.vias.iter().all(|v| v.unknown_columns.is_empty()),
        "the settings are read, not kept as foreign cells"
    );
    assert_eq!(parsed.write_string().unwrap(), text);
}

/// A board with one via open on the top beside a via with no settings.
fn board_with_an_open_via() -> crate::pcb::PcbBoard {
    let open_top = ViaAttributes {
        top: ViaMaskSide {
            tented: false,
            ..ViaMaskSide::default()
        },
        ..ViaAttributes::default()
    };
    let mut board = empty_board();
    board.vias.push(via(1, open_top));
    board.vias.push(via(2, ViaAttributes::default()));
    board
}

/// #4469: a new file marks an open via side `false`; the neighbour's empty
/// cell reads as covered, and the file re-saves byte-identical.
#[test]
fn a_via_side_marked_open_round_trips_and_an_empty_cell_is_covered() {
    let text = SnxPcb::new(board_with_an_open_via())
        .write_string()
        .unwrap();
    assert!(text.contains("tented_top"), "{text}");
    assert!(!text.contains("tented_bottom"), "{text}");
    assert_eq!(text.matches("false").count(), 1, "{text}");
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1, "no new token: {text}");
    let parsed = SnxPcb::parse(&text).unwrap();
    let vias = &parsed.board.vias;
    assert!(vias[0].attributes.top.is_open() && vias[0].attributes.bottom.tented);
    assert_eq!(vias[1].attributes, ViaAttributes::default());
    assert!(vias.iter().all(|v| v.unknown_columns.is_empty()));
    assert_eq!(
        parsed.write_string().unwrap(),
        text,
        "byte-identical re-save"
    );
}

/// #4469: in a file before the decision, an empty via cell meant open and
/// `true` covered. Both now read as covered. The empty cell is taken, so
/// the board re-saves as one whose vias set nothing; the `true` cell is
/// kept as a foreign cell, so the file re-saves byte for byte and a build
/// before #4469 still reads that side covered. Opening the side writes
/// `false` over it.
#[test]
fn an_old_files_empty_or_true_via_cell_reads_as_covered() {
    let new = SnxPcb::new(board_with_an_open_via())
        .write_string()
        .unwrap();
    let mut plain = board_with_an_open_via();
    plain.vias[0].attributes = ViaAttributes::default();
    let plain = SnxPcb::new(plain).write_string().unwrap();

    let old = new.replacen("false", "\"\"", 1);
    let parsed = SnxPcb::parse(&old).unwrap();
    for v in &parsed.board.vias {
        assert_eq!(v.attributes, ViaAttributes::default());
        assert!(v.unknown_columns.is_empty());
    }
    assert_eq!(parsed.write_string().unwrap(), plain);

    let old = new.replacen("false", "true", 1);
    let mut parsed = SnxPcb::parse(&old).unwrap();
    for v in &parsed.board.vias {
        assert_eq!(v.attributes, ViaAttributes::default());
    }
    let kept = &parsed.board.vias[0].unknown_columns;
    assert_eq!(kept.get("tented_top"), Some("true"), "kept as read");
    assert_eq!(
        parsed.write_string().unwrap(),
        old,
        "byte-identical re-save"
    );
    parsed.board.vias[0].attributes.top.tented = false;
    assert_eq!(parsed.write_string().unwrap(), new, "opened: false over it");
}

fn token_of(text: &str) -> &str {
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("format = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}
