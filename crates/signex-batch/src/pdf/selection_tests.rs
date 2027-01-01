//! #4014 (Hakan, 2026-12-18): a numbered `--pages` selection names sheet
//! numbers, which count placements in walk order (or a sheet symbol's
//! manual number). On a whole project it prints the pages it names; while
//! a sheet of the project is not read, a number may name another page, so
//! the selection is refused, nothing is written and an existing file stays
//! as it was. `--pages all` still prints the partial PDF (exit 1), and
//! `--pages current` prints the root (exit 0).

use std::path::{Path, PathBuf};

use signex_output::{parse_page_range, printed_sheet_paths};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, SheetInstance};
use uuid::Uuid;

use crate::args::PdfArgs;
use crate::clock::document_facts;
use crate::exit::ExitStatus;
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::scope::build_scope;
use crate::testing::{
    MemoryFiles, hier_fixture, hier_without_stage, project_file, sheet_file, shown, valueless_part,
};

/// The start of the line a refused numbered selection ends with.
const REFUSED: &str = "PDF export refused: page numbers cannot be verified because a sheet \
                       of the project was not read";

fn run_pdf(project: &str, pages: &str, out: &str, files: &MemoryFiles) -> Outcome {
    let args = PdfArgs {
        project: PathBuf::from(project),
        pages: Some(pages.to_string()),
        variant: None,
        out: Some(PathBuf::from(out)),
    };
    super::run_pdf(&args, files, read_project(files, &args.project))
}

/// The files `pages` prints from the project at `project`, by file name, as
/// the PDF writer selects them.
fn printed(files: &MemoryFiles, project: &str, pages: &str) -> Vec<String> {
    let scope = build_scope(files, Path::new(project), "PDF", true, document_facts(0))
        .map_err(|outcome| outcome.stderr)
        .expect("the project reads");
    let range = parse_page_range(pages).expect("a page list");
    printed_sheet_paths(&range, &scope.ctx.sheets, 0)
        .expect("the pages are printed")
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

/// A sheet symbol placing `file`, numbered `page` by hand when given.
fn child(id: u128, file: &str, page: Option<&str>) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(id),
        name: file.trim_end_matches(".snxsch").to_string(),
        filename: file.to_string(),
        position: Point::new(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: page
            .map(|page| SheetInstance {
                project: String::new(),
                path: "/".to_string(),
                page: page.to_string(),
            })
            .into_iter()
            .collect(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

/// `/work/p/p.snxprj` whose root places `a.snxsch` then `b.snxsch` (numbered
/// `pages` by hand when given), all three declared as the project's sheets
/// as the `hier` fixture declares its own, each child file there when
/// `present` says so.
fn two_children(pages: [Option<&str>; 2], present: [bool; 2]) -> MemoryFiles {
    let root = SchematicSheet {
        child_sheets: vec![
            child(1, "a.snxsch", pages[0]),
            child(2, "b.snxsch", pages[1]),
        ],
        ..valueless_part()
    };
    let mut files = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "a.snxsch", "b.snxsch"], None),
        )
        .with("/work/p/root.snxsch", sheet_file(&root));
    for (file, here) in ["a.snxsch", "b.snxsch"].into_iter().zip(present) {
        if here {
            files = files.with(
                &format!("/work/p/{file}"),
                sheet_file(&SchematicSheet::default()),
            );
        }
    }
    files
}

fn assert_refused(outcome: &Outcome, files: &MemoryFiles, out: &str) {
    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let last = outcome.stderr.last().map_or("", String::as_str);
    assert!(last.starts_with(REFUSED), "{:?}", outcome.stderr);
    assert!(files.get(out).is_none(), "nothing is written");
}

/// Numbers count placements in walk order: on the whole project page 2 is
/// `a` and page 3 is `b`. With `a` missing, `b` would be page 2, so a
/// selection by number is refused rather than printed against the wrong
/// sheet, and the refusal names the missing sheet.
#[test]
fn a_missing_sheet_that_shifts_later_numbers_refuses_a_numbered_selection() {
    let whole = two_children([None, None], [true, true]);
    let short = two_children([None, None], [false, true]);

    assert_eq!(printed(&whole, "p/p.snxprj", "2"), ["a.snxsch"]);
    assert_eq!(printed(&whole, "p/p.snxprj", "3"), ["b.snxsch"]);
    assert_eq!(
        printed(&short, "p/p.snxprj", "2"),
        ["b.snxsch"],
        "the number the refusal guards against"
    );
    for pages in ["2", "3", "2-3", "1, 3"] {
        let outcome = run_pdf("p/p.snxprj", pages, "x.pdf", &short);
        assert_refused(&outcome, &short, "/work/x.pdf");
        let last = outcome.stderr.last().map_or("", String::as_str);
        assert!(last.contains(&shown("/work/p/a.snxsch")), "{last}");
    }
    let whole_run = run_pdf("p/p.snxprj", "2-3", "x.pdf", &whole);
    assert_eq!(
        whole_run.status,
        ExitStatus::Clean,
        "{:?}",
        whole_run.stderr
    );
}

/// A manual number on the sheet symbol is the page's number: on the whole
/// project `3` names `a` and `2` names `b`; with `b` missing, a numbered
/// selection is refused like any other.
#[test]
fn a_manual_number_names_its_page_and_is_refused_on_a_partial_project() {
    let whole = two_children([Some("3"), Some("2")], [true, true]);
    let short = two_children([Some("3"), Some("2")], [true, false]);

    assert_eq!(printed(&whole, "p/p.snxprj", "3"), ["a.snxsch"]);
    assert_eq!(printed(&whole, "p/p.snxprj", "2"), ["b.snxsch"]);
    let whole_run = run_pdf("p/p.snxprj", "3", "x.pdf", &whole);
    assert_eq!(
        whole_run.status,
        ExitStatus::Clean,
        "{:?}",
        whole_run.stderr
    );

    let outcome = run_pdf("p/p.snxprj", "3", "y.pdf", &short);
    assert_refused(&outcome, &short, "/work/y.pdf");
}

/// A child placed twice is two pages: on the whole project 1 is the top
/// sheet and 2 and 3 are the two placements of `stage`. Without `stage` a
/// numbered selection is refused, `current` prints the top sheet (exit 0)
/// and `all` prints what is there (exit 1).
#[test]
fn repeated_placements_number_each_page_and_a_partial_project_refuses_numbers() {
    let whole = hier_fixture();
    let short = hier_without_stage();

    assert_eq!(printed(&whole, "p/hier.snxprj", "1"), ["top.snxsch"]);
    assert_eq!(
        printed(&whole, "p/hier.snxprj", "2-3"),
        ["stage.snxsch", "stage.snxsch"]
    );
    let current_whole = run_pdf("p/hier.snxprj", "current", "c.pdf", &whole);
    assert_eq!(
        current_whole.status,
        ExitStatus::Clean,
        "{:?}",
        current_whole.stderr
    );

    let numbered = run_pdf("p/hier.snxprj", "1", "n.pdf", &short);
    let current = run_pdf("p/hier.snxprj", "current", "c.pdf", &short);
    let all = run_pdf("p/hier.snxprj", "all", "a.pdf", &short);

    assert_refused(&numbered, &short, "/work/n.pdf");
    assert_eq!(current.status, ExitStatus::Clean, "{:?}", current.stderr);
    assert!(short.get("/work/c.pdf").is_some());
    assert_eq!(all.status, ExitStatus::Failed, "{:?}", all.stderr);
    assert!(
        short.get("/work/a.pdf").is_some(),
        "the partial PDF is written"
    );
}

/// A refused selection leaves a file already at `--out` byte for byte.
#[test]
fn a_refused_selection_leaves_an_existing_file_untouched() {
    let short = hier_without_stage().with("/work/old.pdf", b"the earlier PDF".to_vec());

    // Page 1 (the top sheet) prints on its own, so only the refusal keeps
    // the file as it was.
    let outcome = run_pdf("p/hier.snxprj", "1", "old.pdf", &short);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(
        short.get("/work/old.pdf"),
        Some(b"the earlier PDF".to_vec())
    );
    assert!(short.written().is_empty(), "{:?}", short.written());
}
