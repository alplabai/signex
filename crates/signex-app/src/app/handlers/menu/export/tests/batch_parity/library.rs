//! #3639: the BOM's price, lifecycle and library-name cells are the same on
//! both sides, over `bom_lib`: a project that declares one library, which the
//! app mounts (as the project's open does) and the CLI reads through its
//! library port. Expected cells: `crates/signex-batch/tests/fixtures/README.md`.

use signex_batch::{BomFormat, library_columns};
use signex_output::{BomColumn, BomExporter, BomOptions, Exporter};

use super::{Fixture, cli, gui, workbook_parts};
use crate::app::handlers::menu::export::build_export_scope_for_source;
use crate::library::bom_prices::{lifecycle_book_in, price_book};

/// The library parts are named `Library/Symbol` in the LibRef column of both
/// sides' default BOM, in each format.
#[test]
fn the_bom_of_library_parts_is_the_same_file_as_csv_html_and_xlsx() {
    for (format, extension) in [
        (BomFormat::Csv, "csv"),
        (BomFormat::Html, "html"),
        (BomFormat::Xlsx, "xlsx"),
    ] {
        let mut app = gui::open(Fixture::BomLib);
        let from_gui = gui::bom(&mut app, None, extension);
        let from_cli = cli::bom(Fixture::BomLib, None, format, &format!("bom.{extension}"));
        if extension == "xlsx" {
            assert_eq!(
                workbook_parts(&from_gui),
                workbook_parts(&from_cli),
                "as {extension}"
            );
            let workbook: String = (workbook_parts(&from_cli).into_iter())
                .map(|(_, text)| text)
                .collect();
            assert!(workbook.contains("Conformance/Resistor"), "{workbook}");
        } else {
            assert_eq!(from_gui, from_cli, "as {extension}");
            let text = String::from_utf8(from_cli).expect("text");
            assert!(
                text.contains("Conformance/Resistor"),
                "as {extension}: {text}"
            );
            assert!(
                text.contains("Conformance/Dual NAND"),
                "as {extension}: {text}"
            );
        }
    }
}

/// #3723: the GUI's library clock is the instant the CLI's clock reads, noon
/// UTC, so a price's age is the same on both sides in every time zone (local
/// noon is a different instant anywhere but UTC).
#[test]
fn the_library_clock_is_the_instant_the_cli_reads() {
    let app = gui::open(Fixture::BomLib);
    assert_eq!(app.library.clock.timestamp(), cli::noon());
}

/// #3723 in a zone east of UTC: the price-age parity test and the clock test
/// above, rerun in this test binary at UTC+3 (the POSIX `TZ` string `UTC-3`,
/// the zone the issue was found in), so CI, which runs at UTC, sees the
/// zone-only failure too. Unix only: chrono reads `TZ` there.
#[cfg(unix)]
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process with its own TZ"
)]
fn the_library_parity_holds_at_utc_plus_three() {
    let module = module_path!()
        .split_once("::")
        .map(|(_, rest)| rest)
        .expect("a module path");
    for test in [
        "the_price_and_lifecycle_cells_are_the_same_on_both_sides",
        "the_library_clock_is_the_instant_the_cli_reads",
    ] {
        let name = format!("{module}::{test}");
        let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
            .env("TZ", "UTC-3")
            .output()
            .expect("rerun the test");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{name} at UTC+3:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("1 passed"), "{name} ran:\n{stdout}");
    }
}

/// What the BOM is priced, ranked and named from is equal, book for book and
/// name for name: the GUI's from its open libraries, the CLI's from the
/// project's declaration.
#[test]
fn the_library_books_and_names_are_the_same_on_both_sides() {
    let app = gui::open(Fixture::BomLib);
    let cli_files = cli::MemFiles::of(Fixture::BomLib);

    let from_cli = library_columns(&Fixture::BomLib.project_path(), &cli_files)
        .unwrap_or_else(|outcome| panic!("the project reads: {:?}", outcome.stderr));

    assert!(from_cli.notes.is_empty(), "{:?}", from_cli.notes);
    assert_eq!(price_book(&app.library), from_cli.price_book);
    assert_eq!(
        lifecycle_book_in(&app.library, None),
        from_cli.lifecycle_book
    );
    assert_eq!(app.library.drift.names, from_cli.names);
    assert_eq!(from_cli.price_book.by_row.len(), 1, "one row is priced");
    assert_eq!(
        from_cli.lifecycle_book.by_row.len(),
        3,
        "every row has a word"
    );
    assert_eq!(from_cli.names.len(), 2, "two library symbols are placed");
}

/// The BOM written with the library columns shown (the CLI has no column
/// choice, so both sides' books go through the one writer over one scope).
#[test]
fn the_price_and_lifecycle_cells_are_the_same_on_both_sides() {
    let app = gui::open(Fixture::BomLib);
    let cli_files = cli::MemFiles::of(Fixture::BomLib);
    let source = app
        .document_state
        .active_path
        .clone()
        .expect("a sheet is in view");
    let templates = app.ui_state.sheet_templates.set().clone();
    let (scope, _) = build_export_scope_for_source(&app.document_state, &source, &templates)
        .expect("the BOM scope");
    let from_cli = library_columns(&Fixture::BomLib.project_path(), &cli_files)
        .unwrap_or_else(|outcome| panic!("the project reads: {:?}", outcome.stderr));
    let columns = vec![
        BomColumn::Designator,
        BomColumn::LibRef,
        BomColumn::UnitPrice,
        BomColumn::Currency,
        BomColumn::Stock,
        BomColumn::Distributor,
        BomColumn::PriceAge,
        BomColumn::Lifecycle,
    ];

    let gui_options = BomOptions {
        library_names: app.library.drift.names.clone(),
        columns: columns.clone(),
        price_book: price_book(&app.library),
        lifecycle_book: lifecycle_book_in(&app.library, None),
        ..BomOptions::default()
    };
    let from_gui = BomExporter
        .export(&scope, &gui_options)
        .expect("the GUI's BOM exports")
        .bytes;

    let cli_options = BomOptions {
        library_names: from_cli.names,
        columns,
        price_book: from_cli.price_book,
        lifecycle_book: from_cli.lifecycle_book,
        ..BomOptions::default()
    };
    let from_cli = BomExporter
        .export(&scope, &cli_options)
        .expect("the CLI's BOM exports")
        .bytes;

    assert_eq!(from_gui, from_cli);
    let csv = String::from_utf8(from_cli).expect("a CSV is UTF-8");
    for cell in [
        "Conformance/Resistor",
        "ExampleDistributor",
        "EUR",
        "5000",
        "Active",
        "Draft",
        "In review",
    ] {
        assert!(csv.contains(cell), "{cell} is in the BOM:\n{csv}");
    }
}

/// A project with no library declares nothing to read: the CLI asks its port
/// for none, and its books and names are empty, as an app with none open.
#[test]
fn a_project_with_no_library_has_blank_columns_on_both_sides() {
    let app = gui::open(Fixture::Flat);
    let cli_files = cli::MemFiles::of(Fixture::Flat);

    let from_cli = library_columns(&Fixture::Flat.project_path(), &cli_files)
        .unwrap_or_else(|outcome| panic!("the project reads: {:?}", outcome.stderr));

    assert!(price_book(&app.library).is_empty());
    assert!(from_cli.price_book.is_empty());
    assert!(from_cli.lifecycle_book.by_row.is_empty());
    assert!(app.library.drift.names.is_empty());
    assert!(from_cli.names.is_empty());
}
