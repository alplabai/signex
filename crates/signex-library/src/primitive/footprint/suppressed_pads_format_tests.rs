//! #3257: a pattern that closes up the numbers of its suppressed instances
//! stores `suppressed_pads = "CloseUp"` on its array, written only then, and
//! makes the file `snxfpt/1.9` (`FootprintFile::needs_1_9`). A file without
//! one keeps its lower token, byte for byte; a build that knows only 1.8
//! refuses a 1.9 file by name, and this build reads it (1.10 is current
//! since #3284, 1.11 is pocket depth and 1.12 is refused:
//! `grid_format_tests`).

use chrono::{DateTime, Utc};
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme, SuppressedPads};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use uuid::Uuid;

use super::format_token::{
    FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_V1_8, SNXFPT_FORMAT_V1_9, SNXFPT_FORMAT_V1_10,
};
use super::{Footprint, FootprintFile};

/// A pad point with a linear pattern of three over it.
fn sketch(suppressed_pads: SuppressedPads) -> SketchData {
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
        kind: ArrayKind::Linear {
            source,
            count_expr: "3".into(),
            dx_expr: "2mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads,
    });
    sketch
}

fn file_of(sketch: SketchData) -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("CLOSEUP", Uuid::from_u128(51), stamp);
    fp.sketch = Some(sketch);
    FootprintFile::with_identity(fp, Uuid::from_u128(52), stamp)
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

/// No migration: a file with no Close up pattern writes the bytes and token it
/// always did, and one whose last Close up goes back to Skip writes those
/// bytes again.
#[test]
fn a_file_without_close_up_keeps_its_token_and_bytes() {
    // One sketch, so both files carry the same entity ids.
    let skip = sketch(SuppressedPads::Skip);
    let before = file_of(skip.clone()).to_toml_string().expect("serialise");
    assert_ne!(token_of(&before), SNXFPT_FORMAT_V1_9, "{before}");
    assert!(!before.contains("suppressed_pads"), "{before}");

    let mut close_up = skip;
    close_up.arrays[0].suppressed_pads = SuppressedPads::CloseUp;
    let closed = file_of(close_up).to_toml_string().expect("serialise");
    let mut reopened = FootprintFile::from_toml_str(&closed).expect("1.9 reads");
    let sketch = reopened.footprints[0].sketch.as_mut().expect("sketch");
    sketch.arrays[0].suppressed_pads = SuppressedPads::Skip;
    assert_eq!(reopened.to_toml_string().expect("serialise"), before);
}

#[test]
fn close_up_round_trips_as_snxfpt_1_9() {
    let file = file_of(sketch(SuppressedPads::CloseUp));
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_9);
    let text = file.to_toml_string().expect("serialise");
    assert_eq!(token_of(&text), SNXFPT_FORMAT_V1_9, "{text}");
    assert_eq!(text.matches("suppressed_pads").count(), 1, "{text}");

    let back = FootprintFile::from_toml_str(&text).expect("1.9 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_9);
    let sketch = back.footprints[0].sketch.as_ref().expect("sketch kept");
    assert_eq!(sketch.arrays[0].suppressed_pads, SuppressedPads::CloseUp);
    assert_eq!(back.to_toml_string().expect("serialise again"), text);
}

#[test]
fn a_1_8_build_refuses_close_up_by_name() {
    const SNXFPT_1_8_ONLY: FormatVersion = FormatVersion {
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
    let file = file_of(sketch(SuppressedPads::CloseUp));
    let refused = SNXFPT_1_8_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.8 build refuses 1.9");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_9));
    let message = refused.to_string();
    assert!(message.contains(SNXFPT_FORMAT_V1_9), "{message}");
    assert!(message.contains("newer Signex"), "{message}");
    // 1.11 is pocket depth (#2595; Caner, 2026-11-29), 1.12 the
    // counter-clockwise sweep, 1.13 the Pin 1 pad (#4219); 1.10 stays
    // readable.
    assert_eq!(FOOTPRINT_FILE_VERSION.current, "snxfpt/1.13");
    assert!(
        FOOTPRINT_FILE_VERSION
            .readable
            .contains(&SNXFPT_FORMAT_V1_10)
    );
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_9))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_9),
        "this build reads it"
    );
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_8))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_8),
        "and still reads 1.8"
    );
}

/// #3255: a sketch pad's name is the other `snxfpt/1.9` trigger, through
/// the same one rule. A named pad writes 1.9 and round-trips; clearing the
/// name writes the file's old bytes and token again.
#[test]
fn a_named_sketch_pad_writes_snxfpt_1_9_and_clearing_it_restores_the_bytes() {
    use signex_sketch::attr::PadAttr;
    // One sketch, so every file carries the same entity ids.
    let base = sketch(SuppressedPads::Skip);
    let with_pad = |name: &str| {
        let mut sketch = base.clone();
        sketch.entities[0].pad = Some(PadAttr {
            number: "1".into(),
            name: name.into(),
            ..PadAttr::default()
        });
        file_of(sketch)
    };
    let before = with_pad("").to_toml_string().expect("serialise");
    assert_ne!(token_of(&before), SNXFPT_FORMAT_V1_9, "{before}");

    let named = with_pad("GND");
    assert_eq!(named.format_token(), SNXFPT_FORMAT_V1_9);
    let text = named.to_toml_string().expect("serialise");
    assert_eq!(token_of(&text), SNXFPT_FORMAT_V1_9, "{text}");
    let mut back = FootprintFile::from_toml_str(&text).expect("1.9 reads");
    let sketch = back.footprints[0].sketch.as_mut().expect("sketch kept");
    let pad = sketch.entities[0].pad.as_mut().expect("the pad");
    assert_eq!(pad.name, "GND");
    pad.name.clear();
    assert_eq!(back.to_toml_string().expect("serialise"), before);
}
