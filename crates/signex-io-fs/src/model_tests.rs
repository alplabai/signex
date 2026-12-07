//! `read_footprint_models` over the `board_models` fixture library of
//! `signex-batch` (one footprint embedding a 6 mm tall STEP wedge) and over
//! copies of it in a temporary folder (#3663).

use std::path::{Path, PathBuf};

use signex_library::footprint_model::{FootprintModel, body_models};
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use crate::read_footprint_models;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/board_models/libs/Bodies/Bodies.snxlib"
);
const LIBRARY: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0b01);
const TALL: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0b21);

fn source(footprint: Uuid) -> FootprintSourceRef {
    FootprintSourceRef {
        library: LIBRARY,
        footprint,
        version: "1.0.0".into(),
    }
}

#[test]
fn a_footprint_model_is_read_from_a_declared_library_found_by_its_id() {
    let read = read_footprint_models(&[source(TALL)], &[PathBuf::from(FIXTURE)]);

    assert!(read.failures.is_empty(), "{:?}", read.failures);
    let [(found, FootprintModel::Model(model))] = &read.models[..] else {
        panic!("one attached model: {:?}", read.models);
    };
    assert_eq!(found, &source(TALL));
    let top = (model.meshes.iter())
        .flat_map(|mesh| mesh.positions.iter())
        .map(|&p| model.point_on_footprint(p)[2])
        .fold(f64::MIN, f64::max);
    assert!((top - 6.0).abs() < 1e-6, "the wedge is 6 mm tall: {top}");
}

/// A part whose model cannot be read is a failure with its reason, which the
/// shared builder turns into the note both the app and the batch give.
#[test]
fn a_footprint_the_library_does_not_hold_is_a_failure_and_its_note() {
    let missing = source(Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0b99));

    let read = read_footprint_models(std::slice::from_ref(&missing), &[PathBuf::from(FIXTURE)]);

    assert!(read.models.is_empty(), "{:?}", read.models);
    assert_eq!(read.failures.len(), 1, "{:?}", read.failures);
    let (models, notes) = body_models(&read);
    assert!(models.is_empty());
    let prefix = format!("DRC: the 3D model of {missing} could not be read (");
    assert!(notes[0].starts_with(&prefix), "{notes:?}");
    assert!(
        notes[0].ends_with("); its stored height is used"),
        "{notes:?}"
    );
}

/// A library that lives on a library server is not opened as a local copy:
/// its parts are failures, measured by their stored height.
#[test]
fn a_library_server_library_is_passed_over() {
    let dir = tempfile::tempdir().expect("tempdir");
    let remote = copy_library(
        dir.path(),
        "kind = \"database\"\nurl = \"https://library.example/api\"\nauth = \"\"",
    );

    let read = read_footprint_models(&[source(TALL)], &[remote]);

    assert!(read.models.is_empty(), "{:?}", read.models);
    assert!(
        read.failures[0].1.contains("is not open"),
        "{:?}",
        read.failures
    );
}

/// No library given: nothing to find the part in.
#[test]
fn a_part_whose_library_is_not_declared_is_a_failure() {
    let read = read_footprint_models(&[source(TALL)], &[]);

    assert!(read.models.is_empty());
    assert!(
        read.failures[0].1.contains("is not open"),
        "{:?}",
        read.failures
    );
}

/// The fixture library copied under `dir`, its `[mode]` `kind` line replaced
/// by `mode`: the `.snxlib` file of the copy.
fn copy_library(dir: &Path, mode: &str) -> PathBuf {
    let text =
        include_str!("../../signex-batch/tests/fixtures/board_models/libs/Bodies/Bodies.snxlib")
            .replace("kind = \"local_git\"", mode);
    let footprint = include_str!(
        "../../signex-batch/tests/fixtures/board_models/libs/Bodies/footprints/01940000-0000-7000-8000-000000000b21.snxfpt"
    );
    let library = dir.join("Bodies.snxlib");
    std::fs::write(&library, text).expect("fixture library");
    std::fs::create_dir_all(dir.join("footprints")).expect("footprints folder");
    std::fs::write(
        dir.join("footprints")
            .join("01940000-0000-7000-8000-000000000b21.snxfpt"),
        footprint,
    )
    .expect("fixture footprint");
    library
}
