//! `snxfpt/1.6` (#2595): a footprint whose cutout is a
//! pocket with a depth (or a bottom side) writes 1.6 and round-trips it; a
//! file without one keeps the token its other content selects, byte for
//! byte; a 1.4-only build refuses 1.6 by name.

use signex_sketch::SketchData;
use signex_sketch::attr::BoardCutoutAttr;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};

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

#[test]
fn a_pocket_depth_writes_snxfpt_1_6_and_round_trips() {
    for side in [PocketSide::Top, PocketSide::Bottom] {
        let (cutout, attr) = pocket(side);
        let file = file_with(cutout.clone(), attr.clone());
        assert_eq!(file.format_token(), "snxfpt/1.6");
        let text = file.to_toml_string().expect("serialise");
        assert_eq!(token_line(&text), "snxfpt/1.6");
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
fn a_depth_on_the_sketch_attribute_alone_needs_1_6() {
    let (_, attr) = pocket(PocketSide::Top);
    assert_eq!(
        file_with(through_cutout(), attr).format_token(),
        "snxfpt/1.6"
    );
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
fn a_1_4_only_build_refuses_a_pocket_file_by_name() {
    let (cutout, attr) = pocket(PocketSide::Bottom);
    let text = file_with(cutout, attr).to_toml_string().expect("serialise");
    let token = token_line(&text);
    let refused = SNXFPT_1_4_ONLY
        .read(Some(token))
        .expect_err("a 1.4 build refuses 1.6");
    assert_eq!(refused.found(), Some("snxfpt/1.6"));
    let message = refused.to_string();
    assert!(message.contains("snxfpt/1.6"), "{message}");
    assert!(message.contains("newer Signex"), "{message}");
    // This build reads every token it ever wrote.
    for token in [
        "snxfpt/1",
        "snxfpt/1.1",
        "snxfpt/1.2",
        "snxfpt/1.3",
        "snxfpt/1.4",
        "snxfpt/1.5",
        "snxfpt/1.6",
        "snxfpt/1.7",
        "snxfpt/1.8",
    ] {
        assert_eq!(
            FOOTPRINT_FILE_VERSION.read(Some(token)).as_deref(),
            Ok(token)
        );
    }
}
