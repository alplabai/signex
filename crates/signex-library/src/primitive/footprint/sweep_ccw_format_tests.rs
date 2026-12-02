//! Mockup row 221: a pattern numbered counter-clockwise from pin 1 stores
//! `sweep = "CounterClockwise"` and makes the file `snxfpt/1.12`
//! (`FootprintFile::needs_1_12`). A file without one keeps its lower token,
//! byte for byte; a build that knows only 1.11 refuses a 1.12 file by name
//! (`.snxfpt` refuses a newer minor rather than open it read-only).

use chrono::{DateTime, Utc};
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, GridSweep, NumberingScheme};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use uuid::Uuid;

use super::format_token::{FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_POCKETS, SNXFPT_FORMAT_V1_12};
use super::{Footprint, FootprintFile};

/// A pad point with a 3 x 3 grid over it, numbered along `sweep`.
fn sketch(sweep: GridSweep) -> SketchData {
    let plane = PlaneId::new();
    let source = SketchEntityId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    sketch.entities.push(Entity::new(
        source,
        plane,
        EntityKind::Point { x: 1.0, y: 0.0 },
    ));
    sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Grid {
            source,
            nx_expr: "3".into(),
            ny_expr: "3".into(),
            dx_expr: "1mm".into(),
            dy_expr: "1mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::LinearIncrement {
            start_expr: "1".into(),
            step_expr: "1".into(),
            sweep,
        },
        suppressed_pads: Default::default(),
    });
    sketch
}

fn file_of(sketch: SketchData) -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("CCW", Uuid::from_u128(61), stamp);
    fp.sketch = Some(sketch);
    FootprintFile::with_identity(fp, Uuid::from_u128(62), stamp)
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

#[test]
fn a_counter_clockwise_pattern_round_trips_as_snxfpt_1_12() {
    let file = file_of(sketch(GridSweep::CounterClockwise));
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_12);
    let text = file.to_toml_string().expect("serialise");
    assert_eq!(token_of(&text), "snxfpt/1.12", "{text}");
    assert_eq!(text.matches("CounterClockwise").count(), 1, "{text}");

    let back = FootprintFile::from_toml_str(&text).expect("1.12 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_12);
    let sketch = back.footprints[0].sketch.as_ref().expect("sketch kept");
    assert!(matches!(
        &sketch.arrays[0].numbering,
        NumberingScheme::LinearIncrement {
            sweep: GridSweep::CounterClockwise,
            ..
        }
    ));
    assert_eq!(back.to_toml_string().expect("serialise again"), text);
}

/// No migration: a file whose patterns number any other way writes the
/// token and bytes it always did, and one whose last counter-clockwise
/// pattern goes back to row by row writes those bytes again.
#[test]
fn a_file_without_the_sweep_keeps_its_token_and_bytes() {
    let plain = sketch(GridSweep::RowByRow);
    let before = file_of(plain.clone()).to_toml_string().expect("serialise");
    assert_ne!(token_of(&before), "snxfpt/1.12", "{before}");
    assert!(!before.contains("CounterClockwise"), "{before}");

    let dip = file_of(sketch(GridSweep::DownThenUp));
    assert_ne!(dip.format_token(), SNXFPT_FORMAT_V1_12);

    let mut ccw = plain;
    ccw.arrays[0].numbering = NumberingScheme::LinearIncrement {
        start_expr: "1".into(),
        step_expr: "1".into(),
        sweep: GridSweep::CounterClockwise,
    };
    let written = file_of(ccw).to_toml_string().expect("serialise");
    let mut reopened = FootprintFile::from_toml_str(&written).expect("1.12 reads");
    let sketch = reopened.footprints[0].sketch.as_mut().expect("sketch");
    sketch.arrays[0].numbering = NumberingScheme::LinearIncrement {
        start_expr: "1".into(),
        step_expr: "1".into(),
        sweep: GridSweep::RowByRow,
    };
    assert_eq!(reopened.to_toml_string().expect("serialise"), before);
}

/// A build that knows up to 1.11 refuses a 1.12 file by name; this build
/// reads it, and 1.13 is newer than this build.
#[test]
fn a_1_11_build_refuses_the_sweep_by_name() {
    const SNXFPT_1_11_ONLY: FormatVersion = FormatVersion {
        current: SNXFPT_FORMAT_POCKETS,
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
            SNXFPT_FORMAT_POCKETS,
        ],
        newer_minor: NewerMinor::Refused,
        missing: MissingToken::Refused,
    };
    let file = file_of(sketch(GridSweep::CounterClockwise));
    let refused = SNXFPT_1_11_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.11 build refuses 1.12");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_12));
    let message = refused.to_string();
    assert!(message.contains("snxfpt/1.12"), "{message}");
    assert!(message.contains("newer Signex"), "{message}");

    assert_eq!(FOOTPRINT_FILE_VERSION.current, "snxfpt/1.12");
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_12))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_12)
    );
}

/// The sweep wins over lower content in the same file (Close up is 1.9).
#[test]
fn the_sweep_wins_over_the_lower_tokens() {
    let mut sketch = sketch(GridSweep::CounterClockwise);
    sketch.arrays[0].suppressed_pads = signex_sketch::array::SuppressedPads::CloseUp;
    assert_eq!(file_of(sketch).format_token(), SNXFPT_FORMAT_V1_12);
}
