//! `snxfpt/1.11` (#2595; Caner, 2026-11-29): a footprint whose cutout is a
//! pocket with a depth (or a bottom side) writes 1.11, whatever else it
//! holds, and round-trips it; a file without one keeps the token its other
//! content selects, byte for byte; a build released without pockets (it reads
//! up to 1.8, or up to 1.10 with L5+L6) refuses 1.11 by name. `snxfpt/1.6` is
//! retired: this build refuses it by name.

use signex_sketch::SketchData;
use signex_sketch::attr::BoardCutoutAttr;
use signex_sketch::constraint::{Constraint, ConstraintKind};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::format_version::{FormatVersion, FormatVersionError, MissingToken, NewerMinor};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use super::*;

/// The `.snxfpt` policy of a build that knows only 1.4.
const SNXFPT_1_4_ONLY: FormatVersion = FormatVersion {
    current: "snxfpt/1.4",
    readable: &[
        "snxfpt/1",
        "snxfpt/1.1",
        "snxfpt/1.2",
        "snxfpt/1.3",
        "snxfpt/1.4",
    ],
    newer_minor: NewerMinor::Refused,
    missing: MissingToken::Refused,
};

/// The `.snxfpt` policy of a build released without pockets: it reads up to
/// 1.8 (1.7 and 1.8 shipped before pockets landed).
const SNXFPT_1_8_RELEASED: FormatVersion = FormatVersion {
    current: "snxfpt/1.8",
    readable: &[
        "snxfpt/1",
        "snxfpt/1.1",
        "snxfpt/1.2",
        "snxfpt/1.3",
        "snxfpt/1.4",
        "snxfpt/1.5",
        "snxfpt/1.7",
        "snxfpt/1.8",
    ],
    newer_minor: NewerMinor::Refused,
    missing: MissingToken::Refused,
};

/// The `.snxfpt` policy of a build released with L5+L6 but without pockets:
/// it reads up to 1.10.
const SNXFPT_1_10_RELEASED: FormatVersion = FormatVersion {
    current: "snxfpt/1.10",
    readable: &[
        "snxfpt/1",
        "snxfpt/1.1",
        "snxfpt/1.2",
        "snxfpt/1.3",
        "snxfpt/1.4",
        "snxfpt/1.5",
        "snxfpt/1.7",
        "snxfpt/1.8",
        "snxfpt/1.9",
        "snxfpt/1.10",
    ],
    newer_minor: NewerMinor::Refused,
    missing: MissingToken::Refused,
};

fn square() -> Polygon {
    Polygon::new(vec![[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]])
}

/// A sketch with one Line tagged as a cutout carrying `attr`.
fn sketch_with(attr: BoardCutoutAttr) -> SketchData {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let a = SketchEntityId::new();
    let b = SketchEntityId::new();
    sketch
        .entities
        .push(Entity::new(a, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
    sketch
        .entities
        .push(Entity::new(b, plane, EntityKind::Point { x: 3.0, y: 0.0 }));
    let mut line = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Line { start: a, end: b },
    );
    line.board_cutout = Some(attr);
    sketch.entities.push(line);
    sketch
}

fn file_with(cutout: FpCutout, attr: BoardCutoutAttr) -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("POCKET", Uuid::from_u128(7), stamp);
    fp.cutouts.push(cutout);
    fp.sketch = Some(sketch_with(attr));
    FootprintFile::with_identity(fp, Uuid::from_u128(8), stamp)
}

fn through_cutout() -> FpCutout {
    FpCutout {
        boundary: square(),
        edge_radius_mm: 0.0,
        through: true,
        depth_mm: None,
        side: PocketSide::Top,
    }
}

fn pocket(side: PocketSide) -> (FpCutout, BoardCutoutAttr) {
    (
        FpCutout {
            through: false,
            depth_mm: Some(0.6),
            side,
            ..through_cutout()
        },
        BoardCutoutAttr {
            through: false,
            depth_expr: Some("0.6mm".into()),
            side,
            ..BoardCutoutAttr::default()
        },
    )
}

fn token_line(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|l| l.strip_prefix("format = \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("a format line")
}

/// Save `file`, read it back and save it again: the text, the file read and
/// whether the re-save was byte-identical.
fn round_trip(file: &FootprintFile) -> (String, FootprintFile, bool) {
    let text = file.to_toml_string().expect("serialise");
    let back = FootprintFile::from_toml_str(&text).expect("reads back");
    let again = back.to_toml_string().expect("serialise");
    let same = again == text;
    (text, back, same)
}

#[test]
fn a_pocket_depth_writes_snxfpt_1_11_and_round_trips() {
    for side in [PocketSide::Top, PocketSide::Bottom] {
        let (cutout, attr) = pocket(side);
        let file = file_with(cutout.clone(), attr.clone());
        assert_eq!(file.format_token(), "snxfpt/1.11");
        let text = file.to_toml_string().expect("serialise");
        assert_eq!(token_line(&text), "snxfpt/1.11");
        let back = FootprintFile::from_toml_str(&text).expect("reads back");
        let fp = &back.footprints[0];
        assert_eq!(fp.cutouts, vec![cutout]);
        let read_attr = fp
            .sketch
            .as_ref()
            .and_then(|s| s.entities.iter().find_map(|e| e.board_cutout.clone()))
            .expect("the cutout attribute is kept");
        assert_eq!(read_attr, attr);
        let again = back.to_toml_string().expect("serialise");
        assert_eq!(again, text, "a re-save is byte-identical");
    }
}

#[test]
fn a_depth_on_the_sketch_attribute_alone_needs_1_11() {
    let (_, attr) = pocket(PocketSide::Top);
    assert_eq!(
        file_with(through_cutout(), attr).format_token(),
        "snxfpt/1.11"
    );
}

/// A pocket beside graphics on another board layer (1.7 content) writes
/// 1.11, not 1.7: a released 1.7 build would read 1.7 as its own and drop the
/// depth on save (Caner, 2026-11-29). Both round-trip.
#[test]
fn a_pocket_beside_other_layer_graphics_writes_1_11() {
    let (cutout, attr) = pocket(PocketSide::Top);
    let mut file = file_with(cutout.clone(), attr);
    file.footprints[0].layer_graphics.push(FpLayerGraphic::new(
        PcbLayer::Technical(TechnicalLayer::AssemblyTop),
        FpGraphic::drawn(
            FpGraphicKind::Line {
                from: [-1.0, 0.0],
                to: [1.0, 0.0],
            },
            0.1,
            false,
        ),
    ));
    assert_eq!(file.format_token(), "snxfpt/1.11");
    let (text, back, same) = round_trip(&file);
    assert_eq!(token_line(&text), "snxfpt/1.11");
    assert_eq!(back.footprints[0].cutouts, vec![cutout]);
    assert_eq!(
        back.footprints[0].layer_graphics,
        file.footprints[0].layer_graphics
    );
    assert!(same, "a re-save is byte-identical");
}

/// A pocket beside a suppressed sketch constraint (1.8 content) writes 1.11,
/// not 1.8, for the same reason. Both round-trip.
#[test]
fn a_pocket_beside_a_suppressed_constraint_writes_1_11() {
    let (cutout, attr) = pocket(PocketSide::Bottom);
    let mut file = file_with(cutout.clone(), attr);
    let sketch = file.footprints[0].sketch.as_mut().expect("a sketch");
    let line = sketch
        .entities
        .iter()
        .find(|e| e.board_cutout.is_some())
        .expect("the cutout line")
        .id;
    sketch.constraints.push(Constraint {
        id: ConstraintId::new(),
        kind: ConstraintKind::Horizontal { line },
        suppressed: true,
    });
    assert!(sketch.has_suppressed_constraint(), "1.8 content is present");
    assert_eq!(file.format_token(), "snxfpt/1.11");
    let (text, back, same) = round_trip(&file);
    assert_eq!(token_line(&text), "snxfpt/1.11");
    assert_eq!(back.footprints[0].cutouts, vec![cutout]);
    assert_eq!(back.footprints[0].sketch, file.footprints[0].sketch);
    assert!(same, "a re-save is byte-identical");
}

#[test]
fn a_footprint_without_a_depth_stays_snxfpt_1_1_byte_for_byte() {
    // A pocket flag alone was already written by 1.1: it stays 1.1.
    let flagged = BoardCutoutAttr {
        through: false,
        ..BoardCutoutAttr::default()
    };
    for attr in [BoardCutoutAttr::default(), flagged] {
        let cutout = FpCutout {
            through: attr.through,
            ..through_cutout()
        };
        let file = file_with(cutout, attr);
        assert_eq!(file.format_token(), "snxfpt/1.1");
        let text = file.to_toml_string().expect("serialise");
        assert_eq!(token_line(&text), "snxfpt/1.1");
        // The key itself, not a longer key that starts with it
        // (`side_color` of the 3D body).
        for key in ["depth_mm", "depth_expr", "side"] {
            let written = [format!("\n{key} ="), format!(" {key} =")]
                .iter()
                .any(|needle| text.contains(needle.as_str()));
            assert!(!written, "{key} written: {text}");
        }
        let again = FootprintFile::from_toml_str(&text)
            .expect("reads back")
            .to_toml_string()
            .expect("serialise");
        assert_eq!(again, text, "a re-save is byte-identical");
    }
}

/// #3320 (Caner, 2026-11-30): a through cutout that kept `side = Bottom`
/// from when it was a pocket has the side cleared on save, on the baked
/// cutout and on its sketch attribute, so the file keeps its lower token.
#[test]
fn a_through_cutout_with_a_stale_bottom_side_saves_without_it_and_keeps_the_lower_token() {
    let cutout = FpCutout {
        side: PocketSide::Bottom,
        ..through_cutout()
    };
    let attr = BoardCutoutAttr {
        side: PocketSide::Bottom,
        ..BoardCutoutAttr::default()
    };
    let file = file_with(cutout, attr);
    assert_eq!(file.format_token(), "snxfpt/1.1");
    let (text, back, same) = round_trip(&file);
    assert_eq!(token_line(&text), "snxfpt/1.1");
    let written = ["\nside =", " side ="]
        .iter()
        .any(|needle| text.contains(needle));
    assert!(!written, "a stale side is written: {text}");
    let fp = &back.footprints[0];
    assert_eq!(fp.cutouts, vec![through_cutout()]);
    let read_attr = fp
        .sketch
        .as_ref()
        .and_then(|s| s.entities.iter().find_map(|e| e.board_cutout.clone()))
        .expect("the cutout attribute is kept");
    assert_eq!(read_attr, BoardCutoutAttr::default());
    assert!(same, "a re-save is byte-identical");
}

/// #3320, implementation note: a through cutout's leftover depth is no
/// pocket either, so it does not raise the token.
#[test]
fn a_through_cutout_with_a_stale_depth_keeps_the_lower_token() {
    let cutout = FpCutout {
        depth_mm: Some(0.6),
        ..through_cutout()
    };
    let attr = BoardCutoutAttr {
        depth_expr: Some("0.6mm".into()),
        ..BoardCutoutAttr::default()
    };
    assert_eq!(file_with(cutout, attr).format_token(), "snxfpt/1.1");
}

#[test]
fn a_file_whose_last_depth_goes_saves_with_the_lower_token() {
    let (cutout, attr) = pocket(PocketSide::Top);
    let mut file = file_with(cutout, attr);
    let fp = &mut file.footprints[0];
    fp.cutouts[0].depth_mm = None;
    if let Some(sketch) = fp.sketch.as_mut() {
        for e in &mut sketch.entities {
            if let Some(attr) = e.board_cutout.as_mut() {
                attr.depth_expr = None;
            }
        }
    }
    assert_eq!(file.format_token(), "snxfpt/1.1");
}

#[test]
fn older_builds_refuse_a_pocket_file_by_name() {
    let (cutout, attr) = pocket(PocketSide::Bottom);
    let text = file_with(cutout, attr).to_toml_string().expect("serialise");
    let token = token_line(&text);
    for (build, older) in [
        ("1.4", SNXFPT_1_4_ONLY),
        ("1.8", SNXFPT_1_8_RELEASED),
        ("1.10", SNXFPT_1_10_RELEASED),
    ] {
        let refused = older
            .read(Some(token))
            .expect_err("an older build refuses 1.11");
        assert_eq!(refused.found(), Some("snxfpt/1.11"), "{build}");
        let message = refused.to_string();
        assert!(message.contains("snxfpt/1.11"), "{build}: {message}");
        assert!(message.contains("newer Signex"), "{build}: {message}");
    }
    // This build reads every token it writes.
    for token in [
        "snxfpt/1",
        "snxfpt/1.1",
        "snxfpt/1.2",
        "snxfpt/1.3",
        "snxfpt/1.4",
        "snxfpt/1.5",
        "snxfpt/1.7",
        "snxfpt/1.8",
        "snxfpt/1.9",
        "snxfpt/1.10",
        "snxfpt/1.11",
    ] {
        assert_eq!(
            FOOTPRINT_FILE_VERSION.read(Some(token)).as_deref(),
            Ok(token)
        );
    }
}

/// `snxfpt/1.6` is retired (it was the pockets token before Caner moved it,
/// 2026-11-29): it is below this build's current 1.11 but not one of its
/// tokens, so a file carrying it is refused by name, never read as something
/// it is not.
#[test]
fn the_retired_snxfpt_1_6_is_refused_by_name() {
    let token = "snxfpt/1.6";
    let refused = FOOTPRINT_FILE_VERSION
        .read(Some(token))
        .expect_err("refused");
    assert!(
        matches!(refused, FormatVersionError::Unsupported { .. }),
        "{token}: {refused:?}"
    );
    assert_eq!(refused.found(), Some(token));
    assert!(refused.to_string().contains(token), "{refused}");
}

/// A pocket beside a named sketch pad (1.9 content, #3255) writes 1.11, not
/// 1.9: a released 1.9 or 1.10 build would read 1.9 as its own and drop the
/// depth on save (Caner, 2026-11-29). Both round-trip.
#[test]
fn a_pocket_beside_a_named_sketch_pad_writes_1_11() {
    use signex_sketch::attr::PadAttr;
    let (cutout, attr) = pocket(PocketSide::Top);
    let mut file = file_with(cutout.clone(), attr);
    let sketch = file.footprints[0].sketch.as_mut().expect("a sketch");
    sketch.entities[0].pad = Some(PadAttr {
        number: "1".into(),
        name: "GND".into(),
        ..PadAttr::default()
    });
    assert!(sketch.has_1_9_content(), "1.9 content is present");
    assert_eq!(file.format_token(), "snxfpt/1.11");
    let (text, back, same) = round_trip(&file);
    assert_eq!(token_line(&text), "snxfpt/1.11");
    assert_eq!(back.footprints[0].cutouts, vec![cutout]);
    assert_eq!(back.footprints[0].sketch, file.footprints[0].sketch);
    assert!(same, "a re-save is byte-identical");
}

/// A pocket beside a stored grid list (1.10 content, #3284) writes 1.11, not
/// 1.10, for the same reason. Both round-trip.
#[test]
fn a_pocket_beside_a_custom_grid_list_writes_1_11() {
    let (cutout, attr) = pocket(PocketSide::Bottom);
    let mut file = file_with(cutout.clone(), attr);
    file.grids = vec![FpGrid {
        name: "Pads".into(),
        step_mm: 1.27,
        ..FpGrid::base()
    }];
    assert!(file.has_custom_grids(), "1.10 content is present");
    assert_eq!(file.format_token(), "snxfpt/1.11");
    let (text, back, same) = round_trip(&file);
    assert_eq!(token_line(&text), "snxfpt/1.11");
    assert_eq!(back.footprints[0].cutouts, vec![cutout]);
    assert_eq!(back.grids, file.grids);
    assert!(same, "a re-save is byte-identical");
}
