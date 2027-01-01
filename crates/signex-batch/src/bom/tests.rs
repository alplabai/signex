//! `bom` over in-memory projects: what is written where, what `--variant`
//! changes, and the exits for a bad variant, a binary format without `--out`,
//! a project that cannot be read and a write that fails.

use std::path::{Path, PathBuf};

use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use uuid::Uuid;

use crate::args::{BomArgs, BomFormat};
use crate::exit::ExitStatus;
use crate::files::FileError;
use crate::library_columns::fixture::{LIBRARY_FILE, bom_lib_files, conformance};
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::testing::{
    MemoryFiles, flat_fixture, missing_child_project, one_part_project, project_file, sheet_file,
    valueless_part, variant_fixture,
};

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

/// The last line of a BOM short of a declared page's parts (#4014).
const SHEET_UNREAD: &str = "BOM: incomplete result, exit 1: a sheet of the project was not read";
/// The last line of a BOM short of a child's parts: the netlist the parts
/// come from has the child's hole too.
const CHILD_UNREAD: &str = "BOM: incomplete result, exit 1: a sheet of the project was not read; \
                            the netlist the BOM is built from is incomplete";

/// #4014: the BOM was still written, said `last` last and exits 1.
fn assert_sheet_unread(outcome: &Outcome, last: &str) {
    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.last().map(String::as_str), Some(last));
    assert!(
        text(&outcome.stdout).contains("R1"),
        "the BOM is still written"
    );
}

/// #4014: a missing child's parts are not in the BOM, so it is said, the
/// BOM is still written, and the run exits 1.
#[test]
fn a_missing_child_is_said_the_bom_written_and_the_run_exits_one() {
    let files = missing_child_project();

    let outcome = run_bom(&args("p/p.snxprj", BomFormat::Csv, None, None), &files);

    assert_sheet_unread(&outcome, CHILD_UNREAD);
    let said = outcome.stderr.join("\n");
    assert!(said.contains("could not be found"), "{said}");
}

/// #4014: a partial BOM that cannot be written exits 2, not 1: nothing
/// usable was produced, so the write failure wins over the gap.
#[test]
fn a_partial_bom_that_cannot_be_written_exits_two() {
    let files = missing_child_project().read_only();

    let outcome = run_bom(
        &args("p/p.snxprj", BomFormat::Csv, None, Some("bom.csv")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    assert!(files.written().is_empty());
    assert!(
        outcome.stderr.iter().any(|line| line == CHILD_UNREAD),
        "the gap is still said: {:?}",
        outcome.stderr
    );
    let last = outcome.stderr.last().map_or("", String::as_str);
    assert!(
        last.starts_with("cannot write ") && last.ends_with("the target is read-only"),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: a declared page outside the project folder is not read, so its
/// parts are not in the BOM and the run exits 1.
#[test]
fn a_refused_page_exits_one() {
    let files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "../other/page.snxsch"], None),
        )
        .with("/work/p/root.snxsch", sheet_file(&valueless_part()))
        .with("/work/other/page.snxsch", sheet_file(&valueless_part()));

    let outcome = run_bom(&args("p/p.snxprj", BomFormat::Csv, None, None), &files);

    assert_sheet_unread(&outcome, SHEET_UNREAD);
}

/// #4014: a child reference that escapes the project folder is not
/// followed, so its parts are not in the BOM and the run exits 1.
#[test]
fn an_escaping_child_reference_exits_one() {
    let escaping = ChildSheet {
        uuid: Uuid::from_u128(0x4014_0010),
        name: "outside".to_string(),
        filename: "../outside.snxsch".to_string(),
        position: Point::new(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let root = SchematicSheet {
        child_sheets: vec![escaping],
        ..valueless_part()
    };
    let files = MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&root))
        .with("/work/outside.snxsch", sheet_file(&valueless_part()));

    let outcome = run_bom(&args("p/p.snxprj", BomFormat::Csv, None, None), &files);

    assert_sheet_unread(&outcome, CHILD_UNREAD);
    assert!(
        outcome.stderr.iter().any(|l| l.contains("escapes")),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: validation findings about part data are not a gap; the BOM is
/// whole and exits 0.
#[test]
fn validation_findings_keep_exit_zero() {
    let files = one_part_project(None);

    let outcome = run_bom(&args("p/p.snxprj", BomFormat::Csv, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|l| l.starts_with("BOM: validation found")),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: a sheet waiting for symbol bodies keeps every part in the BOM
/// (its rows come from the placed parts), so it is no gap.
#[test]
fn a_sheet_waiting_for_symbol_bodies_keeps_exit_zero() {
    let files = one_part_project(None);
    let read = read_project(&files, Path::new("p/p.snxprj")).map(|(project, mut set)| {
        set.bodies_pending
            .push(PathBuf::from("/work/p/root.snxsch"));
        (project, set)
    });

    let outcome = super::run_bom(
        &args("p/p.snxprj", BomFormat::Csv, None, None),
        &files,
        read,
    );

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|l| l.contains("waits for symbol bodies")),
        "{:?}",
        outcome.stderr
    );
    assert!(
        text(&outcome.stdout).contains("R1"),
        "the part is still listed"
    );
}

/// #4014: two sheet files the project cannot tell apart leave one of them out
/// of the netlist the BOM is built from, so its parts are missing: the run
/// still writes the BOM and exits 1.
#[test]
fn two_sheet_files_the_project_cannot_tell_apart_exit_one() {
    let files = one_part_project(None);
    let read = read_project(&files, Path::new("p/p.snxprj")).map(|(mut project, mut set)| {
        project.fold = signex_types::path_key::CaseFold::FOLD;
        let root = set.assembled.sheets[&PathBuf::from("/work/p/root.snxsch")].clone();
        set.assembled
            .sheets
            .insert(PathBuf::from("/work/p/ROOT.snxsch"), root);
        (project, set)
    });

    let outcome = super::run_bom(
        &args("p/p.snxprj", BomFormat::Csv, None, None),
        &files,
        read,
    );

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(
        outcome.stderr.last().map(String::as_str),
        Some("BOM: incomplete result, exit 1: the netlist the BOM is built from is incomplete")
    );
    assert!(
        text(&outcome.stdout).contains("R1"),
        "the BOM is still written"
    );
}

/// #4014: each gap `bom` can have, in order; none is no gap. `bom` writes no
/// computed column and always derives its hierarchy today, so those two are
/// pinned here, not end to end.
#[test]
fn the_bom_gaps_are_each_condition_in_order() {
    use super::BomGaps;
    use crate::gaps::{CHILD_PARTS_MISSING, COMPUTED_CELL_EMPTY, NETLIST_INCOMPLETE, UNREAD_SHEET};

    assert!(BomGaps::default().names().is_empty());
    let hierarchy = BomGaps {
        hierarchy_missing: true,
        ..BomGaps::default()
    };
    assert_eq!(hierarchy.names(), [CHILD_PARTS_MISSING]);
    let cell = BomGaps {
        cell_failed: true,
        ..BomGaps::default()
    };
    assert_eq!(cell.names(), [COMPUTED_CELL_EMPTY]);
    let all = BomGaps {
        sheet_unread: true,
        netlist_incomplete: true,
        hierarchy_missing: true,
        cell_failed: true,
    };
    assert_eq!(
        all.names(),
        [
            UNREAD_SHEET,
            NETLIST_INCOMPLETE,
            CHILD_PARTS_MISSING,
            COMPUTED_CELL_EMPTY
        ]
    );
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
