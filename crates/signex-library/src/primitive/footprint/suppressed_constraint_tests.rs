//! #2687: a suppressed footprint sketch constraint is stored as
//! `suppressed = true` on the constraint, written only while set, and makes
//! the file `snxfpt/1.8` (`FootprintFile::needs_1_8`). A file without one
//! keeps its lower token, byte for byte; a build that knows only 1.7
//! refuses a 1.8 file by name.

use chrono::{DateTime, Utc};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use uuid::Uuid;

use super::format_token::{FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_V1_7, SNXFPT_FORMAT_V1_8};
use super::{Footprint, FootprintFile, FpGraphic, FpGraphicKind, FpLayerGraphic};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

/// Two points 5 mm apart with a distance between them and a horizontal on
/// their line; the ids of the distance and the horizontal.
fn sketch() -> (SketchData, ConstraintId, ConstraintId) {
    let plane = PlaneId::new();
    let (p1, p2, line) = (
        SketchEntityId::new(),
        SketchEntityId::new(),
        SketchEntityId::new(),
    );
    let (distance, horizontal) = (ConstraintId::new(), ConstraintId::new());
    let sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }),
            Entity::new(line, plane, EntityKind::Line { start: p1, end: p2 }),
        ],
        constraints: vec![
            Constraint {
                id: distance,
                kind: ConstraintKind::DistancePtPt {
                    p1,
                    p2,
                    target: DimTarget::Literal(5.0),
                },
                suppressed: false,
            },
            Constraint {
                id: horizontal,
                kind: ConstraintKind::Horizontal { line },
                suppressed: false,
            },
        ],
        ..SketchData::default()
    };
    (sketch, distance, horizontal)
}

fn file_of(sketch: SketchData) -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("SUPPRESS", Uuid::from_u128(41), stamp);
    fp.sketch = Some(sketch);
    FootprintFile::with_identity(fp, Uuid::from_u128(42), stamp)
}

fn the_sketch(file: &FootprintFile) -> &SketchData {
    file.footprints[0].sketch.as_ref().expect("sketch kept")
}

#[test]
fn a_suppressed_constraint_round_trips_as_snxfpt_1_8() {
    let (mut sketch, distance, horizontal) = sketch();
    assert!(sketch.set_suppressed(distance, true));
    let text = file_of(sketch).to_toml_string().expect("serialise");
    assert!(
        text.starts_with(&format!("format = \"{SNXFPT_FORMAT_V1_8}\"\n")),
        "{text}"
    );
    assert_eq!(text.matches("suppressed = true").count(), 1, "{text}");
    assert!(!text.contains("suppressed = false"), "{text}");

    let back = FootprintFile::from_toml_str(&text).expect("1.8 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_8);
    assert!(the_sketch(&back).is_suppressed(distance));
    assert!(!the_sketch(&back).is_suppressed(horizontal));
    assert_eq!(back.to_toml_string().expect("serialise again"), text);
}

/// No migration: a file without a suppressed constraint keeps its token
/// and bytes, and one whose last suppressed constraint is switched on again
/// writes those bytes again.
#[test]
fn a_file_without_a_suppressed_constraint_keeps_its_bytes() {
    let (sketch, distance, _) = sketch();
    let before = file_of(sketch).to_toml_string().expect("serialise");
    assert!(before.starts_with("format = \"snxfpt/1.1\"\n"), "{before}");
    assert!(!before.contains("suppressed"), "{before}");

    let mut file = FootprintFile::from_toml_str(&before).expect("reads");
    let sketch = file.footprints[0].sketch.as_mut().expect("sketch");
    assert!(sketch.set_suppressed(distance, true));
    let text = file.to_toml_string().expect("serialise");
    let mut reopened = FootprintFile::from_toml_str(&text).expect("1.8 reads");
    let sketch = reopened.footprints[0].sketch.as_mut().expect("sketch");
    assert!(sketch.set_suppressed(distance, false));
    assert_eq!(reopened.format_token(), "snxfpt/1.1");
    assert_eq!(reopened.to_toml_string().expect("serialise"), before);
}

/// 1.8 is checked first: it wins over the 1.7 content.
#[test]
fn a_suppressed_constraint_beside_layer_graphics_writes_1_8() {
    let (mut sketch, _, horizontal) = sketch();
    let mut file = file_of(sketch.clone());
    file.footprints[0].layer_graphics = vec![FpLayerGraphic::new(
        PcbLayer::Technical(TechnicalLayer::AssemblyTop),
        FpGraphic::drawn(
            FpGraphicKind::Line {
                from: [0.0, 0.0],
                to: [1.0, 0.0],
            },
            0.1,
            false,
        ),
    )];
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_7);
    sketch.set_suppressed(horizontal, true);
    file.footprints[0].sketch = Some(sketch);
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_8);
}

#[test]
fn a_1_7_build_refuses_a_suppressed_constraint_by_name() {
    const SNXFPT_1_7_ONLY: FormatVersion = FormatVersion {
        current: "snxfpt/1.7",
        readable: &[
            "snxfpt/1",
            "snxfpt/1.1",
            "snxfpt/1.2",
            "snxfpt/1.3",
            "snxfpt/1.4",
            "snxfpt/1.5",
            "snxfpt/1.7",
        ],
        newer_minor: NewerMinor::Refused,
        missing: MissingToken::Refused,
    };
    let (mut sketch, distance, _) = sketch();
    sketch.set_suppressed(distance, true);
    let file = file_of(sketch);
    let refused = SNXFPT_1_7_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.7 build refuses 1.8");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_8));
    let message = refused.to_string();
    assert!(message.contains(SNXFPT_FORMAT_V1_8), "{message}");
    assert!(message.contains("newer Signex"), "{message}");
    // 1.11 is pocket depth (#2595; Caner, 2026-11-29), 1.12 the
    // counter-clockwise sweep, 1.13 the Pin 1 pad (#4219).
    assert_eq!(FOOTPRINT_FILE_VERSION.current, "snxfpt/1.13");
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_8))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_8),
        "this build reads it"
    );
}
