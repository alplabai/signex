//! `bom` over in-memory projects: what is written where, what `--variant`
//! changes, and the exits for a bad variant, a binary format without `--out`,
//! a project that cannot be read and a write that fails.

use std::path::PathBuf;

use crate::args::{BomArgs, BomFormat};
use crate::exit::ExitStatus;
use crate::files::FileError;
use crate::library_columns::fixture::{LIBRARY_FILE, bom_lib_files, conformance};
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::testing::{MemoryFiles, flat_fixture, missing_child_project, variant_fixture};

/// `bom` over the project read as `run` reads it.
fn run_bom(args: &BomArgs, files: &MemoryFiles) -> Outcome {
    super::run_bom(args, files, read_project(files, &args.project))
}

fn args(project: &str, format: BomFormat, variant: Option<&str>, out: Option<&str>) -> BomArgs {
    BomArgs {
        project: PathBuf::from(project),
        format,
        variant: variant.map(str::to_string),
        out: out.map(PathBuf::from),
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("a CSV or HTML BOM is UTF-8")
}

fn csv_of(files: &MemoryFiles, project: &str, variant: Option<&str>) -> String {
    let outcome = run_bom(&args(project, BomFormat::Csv, variant, None), files);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    text(&outcome.stdout)
}

fn written(outcome: &Outcome, files: &MemoryFiles) -> Vec<PathBuf> {
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    files.written()
}

#[test]
fn csv_goes_to_out_through_the_port_and_not_to_standard_output() {
    let files = flat_fixture();

    let outcome = run_bom(
        &args("p/flat.snxprj", BomFormat::Csv, None, Some("bom.csv")),
        &files,
    );

    assert_eq!(written(&outcome, &files), [PathBuf::from("/work/bom.csv")]);
    assert!(outcome.stdout.is_empty());
    let csv = text(&files.get("/work/bom.csv").expect("the BOM was written"));
    assert!(csv.contains("10k"), "{csv}");
    assert!(csv.contains("100n"), "{csv}");
}

#[test]
fn csv_without_out_is_standard_output_and_writes_nothing() {
    let files = flat_fixture();

    let outcome = run_bom(&args("p/flat.snxprj", BomFormat::Csv, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(files.written().is_empty());
    assert!(text(&outcome.stdout).contains("10k"));
}

#[test]
fn html_is_a_markup_document() {
    let files = flat_fixture();

    let outcome = run_bom(&args("p/flat.snxprj", BomFormat::Html, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(text(&outcome.stdout).trim_start().starts_with('<'));
}

#[test]
fn xlsx_with_out_writes_a_workbook() {
    let files = flat_fixture();

    let outcome = run_bom(
        &args("p/flat.snxprj", BomFormat::Xlsx, None, Some("bom.xlsx")),
        &files,
    );

    assert_eq!(written(&outcome, &files), [PathBuf::from("/work/bom.xlsx")]);
    let workbook = files.get("/work/bom.xlsx").expect("the BOM was written");
    assert!(workbook.starts_with(b"PK"), "a workbook is a zip archive");
}

#[test]
fn xlsx_without_out_is_a_usage_error_before_anything_is_read() {
    let files = MemoryFiles::new();

    let outcome = run_bom(&args("p/none.snxprj", BomFormat::Xlsx, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stdout.is_empty());
    assert!(files.written().is_empty());
    assert!(outcome.stderr.join("\n").contains("--out"));
}

#[test]
fn the_variant_changes_the_bom() {
    let files = variant_fixture();

    let base = csv_of(&files, "p/variant.snxprj", None);
    let base_named = csv_of(&files, "p/variant.snxprj", Some("Base"));
    let lite = csv_of(&files, "p/variant.snxprj", Some("Lite"));

    assert_eq!(base, base_named, "no variant is Base");
    assert!(!base.contains("47k"), "{base}");
    assert!(lite.contains("47k"), "{lite}");
    assert_ne!(base, lite);
}

#[test]
fn an_unknown_variant_exits_two_naming_the_known_ones_and_writes_nothing() {
    let files = variant_fixture();

    let outcome = run_bom(
        &args(
            "p/variant.snxprj",
            BomFormat::Csv,
            Some("Max"),
            Some("bom.csv"),
        ),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
    let said = outcome.stderr.join("\n");
    assert!(said.contains("`Max`"), "{said}");
    assert!(said.contains("Base, Lite"), "{said}");
}

#[test]
fn a_project_that_cannot_be_read_exits_two() {
    let files = MemoryFiles::new();

    let outcome = run_bom(
        &args("p/none.snxprj", BomFormat::Csv, None, Some("bom.csv")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
    assert!(
        outcome
            .stderr
            .join("\n")
            .contains("cannot read the project")
    );
}

#[test]
fn a_write_that_fails_exits_two() {
    let files = flat_fixture().read_only();

    let outcome = run_bom(
        &args("p/flat.snxprj", BomFormat::Csv, None, Some("bom.csv")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stderr.join("\n").contains("cannot write"));
}

#[test]
fn a_missing_child_is_said_but_the_bom_is_still_written() {
    let files = missing_child_project();

    let outcome = run_bom(&args("p/p.snxprj", BomFormat::Csv, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let said = outcome.stderr.join("\n");
    assert!(said.contains("could not be found"), "{said}");
}

/// #3639: the LibRef column names a library part by its library and symbol,
/// not by the raw `uuid:uuid` it is placed by.
#[test]
fn the_libref_column_names_a_library_part() {
    let files = bom_lib_files().with_library(LIBRARY_FILE, conformance());

    let outcome = run_bom(
        &args("p/bom_lib.snxprj", BomFormat::Csv, None, None),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(
        !outcome.stderr.join("\n").contains("skipped"),
        "{:?}",
        outcome.stderr
    );
    let csv = text(&outcome.stdout);
    assert!(csv.contains("Conformance/Resistor"), "{csv}");
    assert!(csv.contains("Conformance/Dual NAND"), "{csv}");
    assert!(
        !csv.contains("01940000-0000-7000-8000-000000000001:"),
        "{csv}"
    );
}

/// #3639: a library that cannot be read is said, and the BOM is still
/// written with the library's parts left as placed.
#[test]
fn a_library_that_cannot_be_read_is_said_and_the_bom_is_still_written() {
    let files = bom_lib_files().with_unreadable_library(
        LIBRARY_FILE,
        FileError::Other("belongs to a library server (mode = database)".into()),
    );

    let outcome = run_bom(
        &args("p/bom_lib.snxprj", BomFormat::Csv, None, None),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let said = outcome.stderr.join("\n");
    assert!(said.contains("skipped"), "{said}");
    assert!(said.contains("belongs to a library server"), "{said}");
    let csv = text(&outcome.stdout);
    assert!(!csv.contains("Conformance/Resistor"), "{csv}");
    assert!(
        csv.contains("01940000-0000-7000-8000-000000000001:"),
        "{csv}"
    );
}

/// #3639: a project that declares no library reads none.
#[test]
fn a_project_with_no_library_asks_the_port_for_none() {
    let files = flat_fixture();

    let outcome = run_bom(&args("p/flat.snxprj", BomFormat::Csv, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(files.asked_libraries().is_empty());
}
