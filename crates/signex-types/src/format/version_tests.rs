//! Format-version policy and the `.snxpcb` 1.1 pad-key / layer-type
//! round-trips (#104). Policy: see `version.rs`.

use super::tests::empty_board;
use super::*;
use crate::pcb::{Footprint, LayerDef, Pad, PadShape, PadType, Point as PcbPoint};
use uuid::Uuid;

const SCH_ID: &str = "schematic_id = \"00000000-0000-0000-0000-000000000000\"\n";
const PCB_ID: &str = "pcb_id = \"00000000-0000-0000-0000-000000000000\"\n";

#[test]
fn snxsch_accepts_current_and_newer_minor_rejects_other_major() {
    let cur = SnxSchematic::parse(&format!("format = \"snxsch/1\"\n{SCH_ID}")).unwrap();
    assert!(!cur.is_from_newer_minor());

    let newer = SnxSchematic::parse(&format!("format = \"snxsch/1.99\"\n{SCH_ID}")).unwrap();
    assert!(newer.is_from_newer_minor());
    // Saving would drop content this build cannot represent: refused.
    let err = newer.write_string().unwrap_err();
    assert!(err.to_string().contains("snxsch/1.99"), "{err}");
    // Even re-wrapped (as the engine does), the source is remembered.
    assert!(
        SnxSchematic::new(newer.sheet.clone())
            .write_string()
            .is_err()
    );

    for bad in ["snxsch/2", "snxsch/0.9", "snxpcb/1", "snxsch/x"] {
        let err = SnxSchematic::parse(&format!("format = \"{bad}\"\n{SCH_ID}")).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains(bad) && msg.contains(SNXSCH_FORMAT_V1), "{msg}");
    }
}

#[test]
fn snxpcb_older_minor_saves_as_current_newer_minor_is_read_only() {
    let old = SnxPcb::parse(&format!("format = \"snxpcb/1\"\n{PCB_ID}")).unwrap();
    assert!(!old.is_from_newer_minor());
    let out = old.write_string().unwrap();
    assert!(
        out.starts_with(&format!("format = \"{SNXPCB_FORMAT_V1}\"")),
        "{out}"
    );

    let newer = SnxPcb::parse(&format!("format = \"snxpcb/1.99\"\n{PCB_ID}")).unwrap();
    assert!(newer.is_from_newer_minor());
    let err = newer.write_string().unwrap_err();
    assert!(err.to_string().contains("snxpcb/1.99"), "{err}");
    assert!(SnxPcb::new(newer.board.clone()).write_string().is_err());

    assert!(SnxPcb::parse(&format!("format = \"snxpcb/2.0\"\n{PCB_ID}")).is_err());
}

/// Mockup rows 176 and 177: `snxpcb/1.10` (stack materials) is one of this
/// build's own tokens: it opens for editing, and it ranks above 1.9.
#[test]
fn snxpcb_1_10_is_readable_and_opens_for_editing() {
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_V1_10));
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_V1_9));
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_V1_10}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_9));
}

/// #2871 / #2868 (DECISIONS 2026-11-24): `snxpcb/1.11` (pour cutouts, a
/// dimension look) is one of this build's own tokens: it opens for editing,
/// and it ranks above 1.10. #2942, #2797 and #2578 / #2579 made 1.12 the
/// current token.
#[test]
fn snxpcb_1_11_is_readable_and_opens_for_editing() {
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_V1_11));
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_V1_11}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(file.write_string().is_ok(), "this build saves 1.11");
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_11));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_10));
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
}

/// #2942, #2797, #2578 / #2579 and the teardrop rule: `snxpcb/1.12` (a
/// layout plan, length-matching groups, pour corners, hatched fill, a
/// teardrop rule) is one of this build's own tokens: it opens for editing
/// and saves, and it ranks above 1.11.
#[test]
fn snxpcb_1_12_is_readable_and_opens_for_editing() {
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_V1_12));
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_V1_12}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(file.write_string().is_ok(), "this build saves 1.12");
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_12));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_11));
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
}

/// #2688: `SNXPCB_FORMAT_V1_13` (a linear pattern's suppression list) is one
/// of this build's own tokens: it opens for editing, and it ranks above
/// 1.12. #2595 made 1.14 the current token, batch P1 1.15, #3201 1.16.
#[test]
fn snxpcb_1_13_is_readable_and_opens_for_editing() {
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_V1_13));
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_V1_13}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(file.write_string().is_ok(), "this build saves 1.13");
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_13));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_12));
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
}

/// #2595: `snxpcb/1.14` (a pocket depth) is one of this build's own tokens:
/// it opens for editing, and it ranks above 1.13 and below 1.15 (the P1
/// batch). #3201 made 1.16 the current token.
#[test]
fn snxpcb_1_14_is_readable_and_opens_for_editing() {
    assert_ne!(SNXPCB_VERSION.current, SNXPCB_FORMAT_POCKETS);
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_POCKETS));
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_POCKETS}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(file.write_string().is_ok(), "this build saves 1.14");
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_POCKETS));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_13));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_12));
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
}

/// The P1 batch (Caner, 2026-11-29): `snxpcb/1.15` is one of this build's
/// own tokens, one for every P1 board addition: it opens for editing, ranks
/// above 1.14, a build that knows only 1.14 opens it read-only, and 1.99
/// opens read-only here. #3201 made 1.16 the current token, #2581 1.17.
#[test]
fn snxpcb_1_15_is_readable_and_opens_for_editing() {
    assert_ne!(SNXPCB_VERSION.current, SNXPCB_FORMAT_V1_15);
    let at = SNXPCB_VERSION
        .readable
        .iter()
        .position(|t| *t == SNXPCB_FORMAT_V1_15)
        .expect("1.15 is readable");
    let file = SnxPcb::parse(&format!("format = \"{SNXPCB_FORMAT_V1_15}\"\n{PCB_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(file.write_string().is_ok(), "this build saves 1.15");
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_15));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_POCKETS));
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
    let up_to_1_14 = FormatVersion {
        current: SNXPCB_FORMAT_POCKETS,
        readable: &SNXPCB_VERSION.readable[..at],
        ..SNXPCB_VERSION
    };
    assert!(up_to_1_14.is_newer_minor(SNXPCB_FORMAT_V1_15));
    assert!(up_to_1_14.refuse_save(SNXPCB_FORMAT_V1_15).is_err());
}

fn pad(uuid: &str, number: &str) -> Pad {
    Pad {
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::parse_str(uuid).unwrap(),
        number: number.into(),
        pad_type: PadType::Smd,
        shape: PadShape::Rect,
        position: PcbPoint { x: 1.0, y: 2.0 },
        size: PcbPoint { x: 1.0, y: 0.6 },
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

fn footprint(uuid: &str, reference: &str, pad: Pad) -> Footprint {
    Footprint {
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::parse_str(uuid).unwrap(),
        reference: reference.into(),
        value: String::new(),
        footprint_id: "x.snxfpt".into(),
        position: PcbPoint { x: 0.0, y: 0.0 },
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: vec![pad],
        graphics: Vec::new(),
        properties: Vec::new(),
    }
}

#[test]
fn snxpcb_shared_designator_keeps_pads_apart_and_layer_types_round_trip() {
    let mut board = empty_board();
    board.footprints.push(footprint(
        "0192a8c0-0010-7000-8000-000000000001",
        "R1",
        pad("0192a8c0-0011-7000-8000-000000000001", "1"),
    ));
    board.footprints.push(footprint(
        "0192a8c0-0010-7000-8000-000000000002",
        "R1",
        pad("0192a8c0-0011-7000-8000-000000000002", "7"),
    ));
    board.layers = vec![
        LayerDef {
            id: 0,
            name: "Top".into(),
            layer_type: "signal".into(),
            display_name: String::new(),
        },
        LayerDef {
            id: 1,
            name: "Core".into(),
            layer_type: "dielectric".into(),
            display_name: String::new(),
        },
    ];
    let text = SnxPcb::new(board).write_string().unwrap();
    let back = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(back.footprints.len(), 2);
    assert_eq!(back.footprints[0].pads.len(), 1);
    assert_eq!(back.footprints[0].pads[0].number, "1");
    assert_eq!(back.footprints[1].pads.len(), 1);
    assert_eq!(back.footprints[1].pads[0].number, "7");
    assert_eq!(back.layers[0].layer_type, "signal");
    assert_eq!(back.layers[1].layer_type, "dielectric");
}

#[test]
fn snxpcb_1_0_designator_keyed_pads_still_read() {
    let text = format!(
        "format = \"snxpcb/1\"\n{PCB_ID}\n\
[footprints]\ncontent = \"\"\"\n\
uuid ref library pos_x pos_y rotation layer value\n\
0192a8c0-0000-7000-8000-000000001001 R1 l 0 0 0 TopCopper v\n\"\"\"\n\n\
[pads]\ncontent = \"\"\"\n\
uuid footprint_ref pin pos_x pos_y size_x size_y pad_type shape layers drill net_number net_name roundrect_ratio\n\
0192a8c0-0000-7000-8000-000000002001 R1 1 0 0 1000 1000 smd rect TopCopper 0 0 \"\" 0\n\"\"\"\n"
    );
    let back = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(back.footprints.len(), 1, "no synthetic orphan footprint");
    assert_eq!(back.footprints[0].pads.len(), 1);
}

#[test]
fn snxpcb_non_contiguous_layer_ids_round_trip() {
    let mut board = empty_board();
    board.layers = vec![
        LayerDef {
            id: 0,
            name: "Top".into(),
            layer_type: String::new(),
            display_name: String::new(),
        },
        LayerDef {
            id: 31,
            name: "Bottom".into(),
            layer_type: "signal".into(),
            display_name: String::new(),
        },
    ];
    let text = SnxPcb::new(board).write_string().unwrap();
    let back = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(back.layers[0].id, 0);
    assert_eq!(back.layers[1].id, 31);
    assert_eq!(back.layers[1].layer_type, "signal");
}

#[test]
fn newer_minor_sheet_is_read_only() {
    let cur = SnxSchematic::parse(&format!("format = \"snxsch/1\"\n{SCH_ID}")).unwrap();
    assert!(!cur.sheet.is_read_only());
    let newer = SnxSchematic::parse(&format!("format = \"snxsch/1.99\"\n{SCH_ID}")).unwrap();
    assert!(newer.sheet.is_read_only());
    // Re-wrapped (as the engine does), the sheet still says read-only.
    assert!(SnxSchematic::new(newer.sheet).is_from_newer_minor());
}

/// #2209: the re-keyed `lib_symbols` table is `snxsch/1.1`. A file at the old
/// `snxsch/1` loads and saves as 1.1; a 1.1 file loads; a build that only
/// knows `snxsch/1` sees 1.1 as a newer minor, so it opens it read-only
/// instead of finding no bodies.
#[test]
fn snxsch_1_1_loads_and_the_old_token_upgrades_on_save() {
    assert_eq!(SNXSCH_FORMAT_V1, "snxsch/1.1");
    let new = SnxSchematic::parse(&format!("format = \"snxsch/1.1\"\n{SCH_ID}")).unwrap();
    assert!(!new.is_from_newer_minor());
    let old = SnxSchematic::parse(&format!("format = \"snxsch/1\"\n{SCH_ID}")).unwrap();
    assert!(!old.is_from_newer_minor());
    let out = old.write_string().unwrap();
    assert!(out.starts_with("format = \"snxsch/1.1\""), "{out}");
    let one_zero = FormatVersion {
        current: "snxsch/1",
        readable: &["snxsch/1"],
        ..SNXSCH_VERSION
    };
    assert!(one_zero.is_newer_minor("snxsch/1.1"));
    assert!(one_zero.refuse_save("snxsch/1.1").is_err());
}

/// #2207: every `.snxsch` / `.snxpcb` token this build reads loads, a save
/// writes the current one (`snxsch/1.1` for a sheet without No-ERC rule
/// lists, `snxsch/1.2` and `1.3` included), a newer major is refused naming it, and a
/// file with no token is refused.
#[test]
fn every_readable_token_loads_and_saves_as_current() {
    for token in SNXSCH_VERSION.readable {
        let file = SnxSchematic::parse(&format!("format = \"{token}\"\n{SCH_ID}")).unwrap();
        assert!(!file.is_from_newer_minor(), "{token}");
        let out = file.write_string().unwrap();
        assert!(
            out.starts_with(&format!("format = \"{SNXSCH_FORMAT_V1}\"")),
            "{out}"
        );
    }
    for token in SNXPCB_VERSION.readable {
        let file = SnxPcb::parse(&format!("format = \"{token}\"\n{PCB_ID}")).unwrap();
        assert!(!file.is_from_newer_minor(), "{token}");
        let out = file.write_string().unwrap();
        assert!(
            out.starts_with(&format!("format = \"{SNXPCB_FORMAT_V1}\"")),
            "{out}"
        );
    }
    let err = SnxPcb::parse(&format!("format = \"snxpcb/2\"\n{PCB_ID}")).unwrap_err();
    assert!(err.to_string().contains("snxpcb/2"), "{err}");
    assert!(err.to_string().contains("newer Signex"), "{err}");
    let err = SnxSchematic::parse(SCH_ID).unwrap_err();
    assert!(
        matches!(
            err,
            FormatError::Version(FormatVersionError::Missing { .. })
        ),
        "{err:?}"
    );
    let err = SnxPcb::parse(PCB_ID).unwrap_err();
    assert!(
        matches!(
            err,
            FormatError::Version(FormatVersionError::Missing { .. })
        ),
        "{err:?}"
    );
}

/// #2172 guard: the sheet's and the board's own uuid is the first stored key
/// after the token and comes back unchanged, so it can serve as the
/// document's id.
#[test]
fn a_sheet_and_a_board_keep_their_uuid_across_write_and_parse() {
    let sheet_id = uuid::Uuid::parse_str("0193a2f0-7b1c-7cde-8123-456789abcdef").unwrap();
    let mut sheet = super::tests::empty_sheet();
    sheet.uuid = sheet_id;
    let text = SnxSchematic::new(sheet).write_string().unwrap();
    assert!(text.contains(&format!("schematic_id = \"{sheet_id}\"")));
    assert_eq!(SnxSchematic::parse(&text).unwrap().sheet.uuid, sheet_id);

    let board_id = uuid::Uuid::parse_str("0193a2f0-7b1c-7cde-8123-456789abcd00").unwrap();
    let mut board = super::tests::empty_board();
    board.uuid = board_id;
    let text = SnxPcb::new(board).write_string().unwrap();
    assert!(text.contains(&format!("pcb_id = \"{board_id}\"")));
    assert_eq!(SnxPcb::parse(&text).unwrap().board.uuid, board_id);
}

/// Schematic Refinement content writes `snxsch/1.3`: this build reads and
/// edits a 1.3 file, a newer minor (1.99, above every token this build
/// writes) opens read-only and every save of it is refused, and a build that
/// knew only 1.2 sees 1.3 as a newer minor. 1.5 (curves, #1267), 1.6
/// (project bodies, #2212), 1.7 (explicit No fill, #2511), 1.8 (Net
/// Blanket board pours, #2664), 1.9 (pin inside marks, #3229), 1.10
/// (directive Display, #3397), 1.11 (net parameters, #3482), 1.12 (timing
/// diagrams, #3522), 1.13 (device sheet links, #3511), 1.14 (parameter
/// texts, #4070), 1.15 (directive flag look, #4358), 1.16 (symbol pictures,
/// #4367), 1.17 (note colours and author, #4368), 1.18 (text styles, #4394),
/// 1.19 (sheet symbol text fonts, #4400), 1.20 (body text families, #4401),
/// 1.21 (note, image and blanket looks, #4423) and 1.22 (pin pad lists,
/// #4424) are this build's own tokens.
#[test]
fn snxsch_1_3_is_read_and_a_newer_minor_opens_read_only() {
    assert_eq!(SNXSCH_VERSION.current, SNXSCH_FORMAT_PIN_PAD_LISTS);
    for own in [
        SNXSCH_FORMAT_CURVES,
        SNXSCH_FORMAT_PROJECT_BODIES,
        SNXSCH_FORMAT_EXPLICIT_NO_FILL,
        SNXSCH_FORMAT_BLANKET_POURS,
        SNXSCH_FORMAT_PIN_INSIDE_MARKS,
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        SNXSCH_FORMAT_NET_PARAMETERS,
        SNXSCH_FORMAT_TIMING_DIAGRAMS,
        SNXSCH_FORMAT_DEVICE_SHEETS,
        SNXSCH_FORMAT_FIELD_TEXTS,
        SNXSCH_FORMAT_DIRECTIVE_LOOK,
        SNXSCH_FORMAT_SYMBOL_IMAGES,
        SNXSCH_FORMAT_NOTE_STYLE,
        SNXSCH_FORMAT_TEXT_STYLE,
        SNXSCH_FORMAT_SHEET_FONTS,
        SNXSCH_FORMAT_BODY_TEXT_FAMILY,
        SNXSCH_FORMAT_SCH_LOOKS,
        SNXSCH_FORMAT_PIN_PAD_LISTS,
    ] {
        assert!(SNXSCH_VERSION.readable.contains(&own), "{own}");
    }
    assert!(SNXSCH_VERSION.readable.contains(&"snxsch/1.3"));
    let file = SnxSchematic::parse(&format!("format = \"snxsch/1.3\"\n{SCH_ID}")).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
    // Nothing of 1.3 in it, so a save writes the lowest token again.
    let out = file.write_string().unwrap();
    assert!(out.starts_with("format = \"snxsch/1.1\""), "{out}");

    let newer = SnxSchematic::parse(&format!("format = \"snxsch/1.99\"\n{SCH_ID}")).unwrap();
    assert!(newer.is_from_newer_minor());
    assert!(newer.sheet.is_read_only());
    let err = newer.write_string().unwrap_err();
    assert!(err.to_string().contains("snxsch/1.99"), "{err}");
    assert!(
        SnxSchematic::new(newer.sheet.clone())
            .write_string()
            .is_err(),
        "re-wrapped, the source is remembered"
    );

    let one_two = FormatVersion {
        current: SNXSCH_FORMAT_NO_ERC_RULES,
        readable: &["snxsch/1", SNXSCH_FORMAT_V1, SNXSCH_FORMAT_NO_ERC_RULES],
        ..SNXSCH_VERSION
    };
    assert_eq!(
        one_two.read(Some(SNXSCH_FORMAT_REFINEMENT)).as_deref(),
        Ok(SNXSCH_FORMAT_REFINEMENT)
    );
    assert!(one_two.is_newer_minor(SNXSCH_FORMAT_REFINEMENT));
    assert!(one_two.refuse_save(SNXSCH_FORMAT_REFINEMENT).is_err());
}

/// `snxsch/1.6` (project bodies, #2212) landed after the 1.7 of explicit No
/// fill shipped. This build reads it as its own token. A build that reads
/// 1.7 but not 1.6 (the policy before #2212 merged) refuses a 1.6 sheet by
/// name rather than opening it read-only, so it never writes over a sheet
/// whose bodies are in its project.
#[test]
fn snxsch_1_6_is_read_here_and_refused_by_a_build_without_it() {
    assert!(SNXSCH_VERSION.readable.contains(&"snxsch/1.6"));
    assert!(!SNXSCH_VERSION.is_newer_minor("snxsch/1.6"));
    let file = SnxSchematic::parse(&format!("format = \"snxsch/1.6\"\n{SCH_ID}"))
        .expect("1.6 is this build's own");
    assert!(!file.is_from_newer_minor());
    let without_1_6 = FormatVersion {
        current: SNXSCH_FORMAT_EXPLICIT_NO_FILL,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            SNXSCH_FORMAT_NO_ERC_RULES,
            SNXSCH_FORMAT_REFINEMENT,
            SNXSCH_FORMAT_BUS_STYLE,
            SNXSCH_FORMAT_CURVES,
            SNXSCH_FORMAT_EXPLICIT_NO_FILL,
        ],
        ..SNXSCH_VERSION
    };
    let err = without_1_6
        .read(Some("snxsch/1.6"))
        .expect_err("1.6 is refused there");
    assert!(err.to_string().contains("snxsch/1.6"), "{err}");
    assert!(!without_1_6.is_newer_minor("snxsch/1.6"));
}
