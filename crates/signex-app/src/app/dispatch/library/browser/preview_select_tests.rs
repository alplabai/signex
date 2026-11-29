//! #3006 (mockup rows 118 and 127): selecting a Library Browser row starts
//! the preview read in the task the selection returns. A caller that drops
//! the task (the audit harness did) leaves the preview on "Loading…" for
//! good. That the settled task draws the row's symbol and footprint is
//! pinned by `library::browser::preview_selection_tests`.

use std::path::{Path, PathBuf};

use crate::app::{Message, Signex};
use crate::library::messages::LibraryMessage;
use crate::task_driver::TaskDriver;

/// Dock layouts these tests produce go nowhere: the per-process prefs file
/// they would land in is read back by every other test's `Signex::new`.
struct DiscardLayouts;

impl crate::dock::DockLayoutStore for DiscardLayouts {
    fn write(&self, _layout: &crate::dock::DockLayoutSnapshot) -> Result<(), String> {
        Ok(())
    }
}

fn stock_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library/Stock.snxlib")
}

/// The app with the stock library mounted read-only and its Browser tab
/// open and active. Returns the library's root as mounted.
fn app_with_stock_browser() -> (Signex, PathBuf) {
    let (mut app, _boot) = Signex::new();
    app.document_view.dock_layout_sync = crate::dock::DockLayoutSync::new(
        std::sync::Arc::new(DiscardLayouts),
        crate::dock::DockLayoutSnapshot::capture(&app.document_view.dock),
    );
    app.ui_state.first_run_tour_open = false;
    app.library.pending_mounts.clear();
    app.library.open_libraries.clear();
    let stock = stock_root();
    app.library.stock_library_root = Some(stock.clone());
    app.library
        .open_library_read_only(stock)
        .expect("mount the stock library");
    let root = app
        .library
        .open_libraries
        .last()
        .expect("the stock library is open")
        .root
        .clone();
    TaskDriver::new()
        .send(
            &mut app,
            Message::Library(LibraryMessage::OpenLibraryBrowser(root.clone())),
        )
        .expect("the browser opened");
    assert!(app.library.library_browsers.contains_key(&root));
    (app, root)
}

/// The stock resistor row, which binds a symbol and a footprint.
fn resistor_row(app: &Signex, root: &Path) -> (String, signex_library::RowId) {
    app.library
        .library_at(root)
        .expect("mounted")
        .tables
        .iter()
        .find_map(|(table, rows)| {
            rows.iter()
                .find(|row| row.internal_pn.as_str() == "STOCK-R")
                .map(|row| (table.clone(), signex_library::RowId::from_uuid(row.row_id)))
        })
        .expect("the stock library has STOCK-R")
}

/// A selection whose task is dropped never reads: the state the audit
/// captures of mockup rows 118 and 127 showed. Later messages do not start
/// a second read while the first is still owed.
#[test]
fn a_dropped_selection_task_leaves_the_preview_waiting() {
    let (mut app, root) = app_with_stock_browser();
    let (table, row_id) = resistor_row(&app, &root);
    drop(
        app.update(Message::Library(LibraryMessage::BrowserSelectRow {
            library_path: root.clone(),
            table,
            row_id,
        })),
    );
    let generation = app.library.library_browsers[&root].preview.generation;

    drop(
        app.update(Message::Library(LibraryMessage::BrowserMoreMenuToggled {
            library_path: root.clone(),
        })),
    );

    let preview = &app.library.library_browsers[&root].preview;
    assert!(preview.in_flight());
    assert_eq!(preview.generation, generation, "no second read");
    assert!(preview.loaded.is_none());
}
