//! `read_library` over the `bom_lib` fixture library of `signex-batch` and
//! over files in a temporary folder.

use std::path::Path;

use uuid::Uuid;

use crate::{FsError, read_library};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/bom_lib/libs/Conformance/Conformance.snxlib"
);
const LIBRARY: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0001);
const RESISTOR: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0011);
const NAND: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0012);
const PRICED_ROW: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0041);

#[test]
fn a_local_library_is_read_with_its_rows_prices_and_symbol_names() {
    let rows =
        read_library(Path::new(FIXTURE), &[(LIBRARY, RESISTOR), (LIBRARY, NAND)]).expect("reads");

    assert_eq!(rows.library_id, LIBRARY);
    assert_eq!(rows.name, "Conformance");
    assert_eq!(rows.tables["resistors"].len(), 2);
    assert_eq!(rows.tables["logic"].len(), 1);
    assert_eq!(
        rows.pricing[&PRICED_ROW]["ExampleDistributor"]["ED-123"].currency,
        "EUR"
    );
    assert_eq!(rows.symbol_names[&RESISTOR], "Conformance/Resistor");
    assert_eq!(rows.symbol_names[&NAND], "Conformance/Dual NAND");
    assert!(rows.problems.is_empty(), "{:?}", rows.problems);
}

#[test]
fn a_symbol_of_another_library_is_not_looked_up() {
    let elsewhere = (Uuid::from_u128(7), RESISTOR);

    let rows = read_library(Path::new(FIXTURE), &[elsewhere]).expect("reads");

    assert!(rows.symbol_names.is_empty());
}

#[test]
fn a_missing_file_is_not_found() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("Gone.snxlib");

    let error = read_library(&path, &[]).expect_err("missing");

    assert!(matches!(error, FsError::NotFound(_)), "{error:?}");
}

#[test]
fn a_file_that_is_not_a_library_is_refused_with_its_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("Bad.snxlib");
    std::fs::write(&path, "this is not a library").expect("fixture file");

    let error = read_library(&path, &[]).expect_err("not a library");

    assert!(matches!(error, FsError::Library { .. }), "{error:?}");
    assert!(error.to_string().contains("Bad.snxlib"), "{error}");
}

/// A library that lives on a library server is not read as a local copy: the
/// batch CLI has no network.
#[test]
fn a_library_server_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("Remote.snxlib");
    let text = include_str!(
        "../../signex-batch/tests/fixtures/bom_lib/libs/Conformance/Conformance.snxlib"
    )
    .replace(
        "kind = \"local_git\"",
        "kind = \"database\"\nurl = \"https://library.example/api\"\nauth = \"\"",
    );
    std::fs::write(&path, text).expect("fixture file");

    let error = read_library(&path, &[]).expect_err("a library-server library");

    assert!(matches!(error, FsError::Library { .. }), "{error:?}");
}
