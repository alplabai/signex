//! `pdf` over in-memory projects: the file written through the port, `--out`
//! required for the binary output, the page selection, and the exits for a
//! bad page list, a bad variant, a page nobody prints and a failed write.

use std::path::PathBuf;

use crate::args::PdfArgs;
use crate::exit::ExitStatus;
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::testing::{
    MemoryFiles, flat_fixture, hier_fixture, hier_without_stage, shown, variant_fixture,
};

/// `pdf` over the project read as `run` reads it.
fn run_pdf(args: &PdfArgs, files: &MemoryFiles) -> Outcome {
    super::run_pdf(args, files, read_project(files, &args.project))
}

fn args(project: &str, pages: Option<&str>, variant: Option<&str>, out: Option<&str>) -> PdfArgs {
    PdfArgs {
        project: PathBuf::from(project),
        pages: pages.map(str::to_string),
        variant: variant.map(str::to_string),
        out: out.map(PathBuf::from),
    }
}

/// 2026-01-01 00:00:00 UTC.
const NEW_YEAR: i64 = 1_767_225_600;

#[test]
fn the_pdf_is_written_to_out_through_the_port() {
    let files = flat_fixture().at(NEW_YEAR);

    let outcome = run_pdf(&args("p/flat.snxprj", None, None, Some("flat.pdf")), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    assert_eq!(files.written(), [PathBuf::from("/work/flat.pdf")]);
    let pdf = files.get("/work/flat.pdf").expect("the PDF was written");
    assert!(pdf.starts_with(b"%PDF-"), "not a PDF");
}

#[test]
fn without_out_it_is_a_usage_error_and_nothing_is_read_or_written() {
    let files = MemoryFiles::new();

    let outcome = run_pdf(&args("p/none.snxprj", None, None, None), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stdout.is_empty());
    assert!(files.written().is_empty());
    assert!(outcome.stderr.join("\n").contains("--out"));
}

#[test]
fn the_same_project_and_clock_write_the_same_pdf() {
    let first = flat_fixture().at(NEW_YEAR);
    let second = flat_fixture().at(NEW_YEAR);

    run_pdf(&args("p/flat.snxprj", None, None, Some("a.pdf")), &first);
    run_pdf(&args("p/flat.snxprj", None, None, Some("a.pdf")), &second);

    let a = first.get("/work/a.pdf").expect("written");
    assert_eq!(Some(a), second.get("/work/a.pdf"));
}

#[test]
fn a_sheet_placed_twice_prints_a_page_per_placement() {
    let files = hier_fixture().at(NEW_YEAR);

    let three = run_pdf(
        &args("p/hier.snxprj", Some("3"), None, Some("page3.pdf")),
        &files,
    );
    let four = run_pdf(
        &args("p/hier.snxprj", Some("4"), None, Some("page4.pdf")),
        &files,
    );

    assert_eq!(three.status, ExitStatus::Clean, "{:?}", three.stderr);
    assert_eq!(four.status, ExitStatus::Failed, "{:?}", four.stderr);
    assert!(files.get("/work/page3.pdf").is_some());
    assert!(files.get("/work/page4.pdf").is_none());
}

#[test]
fn a_page_nobody_prints_is_refused_with_exit_one_and_nothing_is_written() {
    let files = flat_fixture();

    let outcome = run_pdf(
        &args("p/flat.snxprj", Some("2"), None, Some("x.pdf")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Failed);
    assert!(files.written().is_empty());
    assert!(outcome.stderr.join("\n").contains("PDF export failed"));
}

#[test]
fn pages_take_all_current_and_lists() {
    for pages in ["all", "current", "1", "1-1, 1"] {
        let files = flat_fixture();

        let outcome = run_pdf(
            &args("p/flat.snxprj", Some(pages), None, Some("x.pdf")),
            &files,
        );

        assert_eq!(
            outcome.status,
            ExitStatus::Clean,
            "{pages}: {:?}",
            outcome.stderr
        );
    }
}

#[test]
fn pages_that_do_not_read_are_a_usage_error() {
    let files = flat_fixture();

    let outcome = run_pdf(
        &args("p/flat.snxprj", Some("1-"), None, Some("x.pdf")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
    assert!(outcome.stderr.join("\n").contains("`--pages`"));
}

#[test]
fn a_defined_variant_prints_and_an_unknown_one_exits_two() {
    let files = variant_fixture();

    let lite = run_pdf(
        &args("p/variant.snxprj", None, Some("Lite"), Some("lite.pdf")),
        &files,
    );
    let max = run_pdf(
        &args("p/variant.snxprj", None, Some("Max"), Some("max.pdf")),
        &files,
    );

    assert_eq!(lite.status, ExitStatus::Clean, "{:?}", lite.stderr);
    assert_eq!(max.status, ExitStatus::Usage);
    assert!(max.stderr.join("\n").contains("Base, Lite"));
    assert!(files.get("/work/max.pdf").is_none());
}

#[test]
fn a_project_that_cannot_be_read_exits_two() {
    let files = MemoryFiles::new();

    let outcome = run_pdf(&args("p/none.snxprj", None, None, Some("x.pdf")), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(files.written().is_empty());
}

#[test]
fn a_write_that_fails_exits_two() {
    let files = flat_fixture().read_only();

    let outcome = run_pdf(&args("p/flat.snxprj", None, None, Some("flat.pdf")), &files);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stderr.join("\n").contains("cannot write"));
}

/// The last line of a PDF short of a sheet (#4014).
const INCOMPLETE: &str = "PDF: incomplete result, exit 1: a sheet of the project was not read";

/// #4014: a PDF short of a child sheet prints the pages that exist, says
/// what is missing and exits 1; the whole project exits 0.
#[test]
fn a_partial_pdf_is_written_said_and_exits_one() {
    let files = hier_without_stage();
    let whole = hier_fixture();

    let outcome = run_pdf(&args("p/hier.snxprj", None, None, Some("h.pdf")), &files);
    let control = run_pdf(&args("p/hier.snxprj", None, None, Some("h.pdf")), &whole);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.last().map(String::as_str), Some(INCOMPLETE));
    assert!(
        outcome.stderr.contains(&format!(
            "PDF: sheet {} was not found",
            shown("/work/p/stage.snxsch")
        )),
        "{:?}",
        outcome.stderr
    );
    let pdf = files
        .get("/work/h.pdf")
        .expect("the partial PDF is written");
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(control.status, ExitStatus::Clean, "{:?}", control.stderr);
}

/// #4014: a write failure of a partial PDF exits 2: nothing usable was made.
#[test]
fn a_partial_pdf_that_cannot_be_written_exits_two() {
    let files = hier_without_stage().read_only();

    let outcome = run_pdf(&args("p/hier.snxprj", None, None, Some("h.pdf")), &files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(files.written().is_empty());
    assert!(outcome.stderr.iter().any(|line| line == INCOMPLETE));
    let last = outcome.stderr.last().map_or("", String::as_str);
    assert!(last.starts_with("cannot write "), "{:?}", outcome.stderr);
}

/// #4014: the gap is judged on the pages asked for. `current` prints the
/// root alone, which a missing child cannot be part of, so it exits 0; a
/// page number may have moved with the missing sheet, so a list is refused
/// (Hakan 2026-12-18; `selection_tests.rs`).
#[test]
fn a_page_selection_is_judged_on_the_pages_it_asks_for() {
    let files = hier_without_stage();

    let current = run_pdf(
        &args("p/hier.snxprj", Some("current"), None, Some("c.pdf")),
        &files,
    );
    let first = run_pdf(
        &args("p/hier.snxprj", Some("1"), None, Some("1.pdf")),
        &files,
    );

    assert_eq!(current.status, ExitStatus::Clean, "{:?}", current.stderr);
    assert!(!current.stderr.iter().any(|line| line == INCOMPLETE));
    assert!(files.get("/work/c.pdf").is_some());
    assert_eq!(first.status, ExitStatus::Failed, "{:?}", first.stderr);
    let last = first.stderr.last().map_or("", String::as_str);
    assert!(
        last.starts_with("PDF export refused: page numbers cannot be verified"),
        "{:?}",
        first.stderr
    );
    assert!(files.get("/work/1.pdf").is_none(), "nothing is written");
}
