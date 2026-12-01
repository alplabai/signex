//! #3006 — a row selected in the Library Browser (mockup row 118) draws its
//! symbol and footprint tiles, and its Properties binding cards (mockup row
//! 127) say what is bound, once the reads the selection starts have run; a
//! row whose primitives cannot be found says so instead of "Loading…".
//!
//! The selection goes through `update` and every task it returns runs to
//! completion, as the iced runtime runs them. A caller that drops those
//! tasks leaves both reads marked running, and the tiles and cards stay on
//! "Loading…" / "Reading symbol…": that is what the screenshot harness did.

use std::path::{Path, PathBuf};

use signex_library::{ComponentRow, LibraryAdapter as _, PrimitiveRef, RowId};
use uuid::Uuid;

use super::tile_source;
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};
use crate::library::messages::LibraryMessage;

fn stock_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("stock-library")
        .join("Stock.snxlib")
}

/// An app with the library at `root` mounted (read-only, as the stock
/// library is) and open in a Library Browser tab.
fn app_with_browser_on(root: &Path, read_only: bool) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    if read_only {
        app.library
            .open_library_read_only(root.to_path_buf())
            .expect("mount read-only");
    } else {
        app.library.open_library(root.to_path_buf()).expect("mount");
    }
    settle(
        &mut app,
        Message::Library(LibraryMessage::OpenLibraryBrowser(root.to_path_buf())),
    );
    app
}

/// Select the row `pn` of the library at `root` the way a click does, run
/// what it starts, and return the row.
fn select(app: &mut Signex, root: &Path, pn: &str) -> ComponentRow {
    let lib = app.library.library_at(root).expect("mounted");
    let (table, row) = lib
        .tables
        .iter()
        .find_map(|(table, rows)| {
            rows.iter()
                .find(|r| r.internal_pn.as_str() == pn)
                .map(|r| (table.clone(), r.clone()))
        })
        .unwrap_or_else(|| panic!("the library lists {pn}"));
    settle(
        app,
        Message::Library(LibraryMessage::BrowserSelectRow {
            library_path: root.to_path_buf(),
            table,
            row_id: RowId::from_uuid(row.row_id),
        }),
    );
    row
}

/// The Properties symbol and footprint cards, without Fluent's isolation
/// marks.
fn cards(app: &Signex) -> (String, String) {
    let detail = app
        .document_view
        .panel_ctx
        .library_row_detail
        .as_ref()
        .expect("Properties shows the selected row");
    let plain = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
    (
        plain(detail.symbol_summary.to_string()),
        plain(detail.footprint_summary.to_string()),
    )
}

#[test]
fn a_selected_stock_row_draws_its_symbol_and_footprint_and_its_cards_say_bound() {
    let stock = stock_file();
    let mut app = app_with_browser_on(&stock, true);
    let row = select(&mut app, &stock, "STOCK-R");

    let browser = &app.library.library_browsers[&stock];
    let dangling = &app
        .library
        .library_at(&stock)
        .expect("the library")
        .dangling;
    let source = tile_source(&row, browser, dangling);
    assert!(!source.loading, "the tiles are not left on Loading…");
    let details = source.details.expect("the read of the row landed");
    assert!(details.symbol.is_some(), "the symbol tile draws");
    assert!(details.footprint.is_some(), "the footprint tile draws");
    assert_eq!(browser.preview_error, None);

    let (symbol, footprint) = cards(&app);
    assert!(symbol.starts_with("Symbol bound — "), "{symbol}");
    assert_eq!(footprint, "Footprint bound");
}

/// A library with one row whose symbol and footprint live in a library
/// that is not mounted.
fn library_with_unresolved_row(dir: &Path) -> PathBuf {
    let root = dir.join("Unresolved.snxlib");
    crate::library::commands::create_library_file(&root, &Default::default()).expect("library");
    let adapter =
        signex_library::adapters::local_git::LocalGitAdapter::open(&root).expect("open library");
    let elsewhere = Uuid::now_v7();
    let mut row = crate::library::component_preview::test_row();
    row.internal_pn = signex_library::InternalPn::new("GONE-1");
    row.symbol_ref = PrimitiveRef::new(elsewhere, Uuid::now_v7());
    row.footprint_ref = Some(PrimitiveRef::new(elsewhere, Uuid::now_v7()));
    adapter.insert_row("R", row, "seed").expect("insert row");
    root
}

#[test]
fn a_row_whose_primitives_are_not_mounted_says_so_instead_of_loading() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = library_with_unresolved_row(dir.path());
    let mut app = app_with_browser_on(&root, false);
    let row = select(&mut app, &root, "GONE-1");

    let browser = &app.library.library_browsers[&root];
    let dangling = &app.library.library_at(&root).expect("the library").dangling;
    let source = tile_source(&row, browser, dangling);
    assert!(
        !source.loading,
        "the tiles say Could not be read, not Loading…"
    );
    let details = source.details.expect("the row itself was read");
    assert!(details.symbol.is_none() && details.footprint.is_none());

    let (symbol, footprint) = cards(&app);
    assert_eq!(symbol, "Symbol unresolved (UUID not in mounted libraries)");
    assert_eq!(
        footprint,
        "Footprint unresolved (UUID not in mounted libraries)"
    );
}
