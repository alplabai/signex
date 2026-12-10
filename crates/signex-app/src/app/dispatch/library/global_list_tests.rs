//! The global library list (`global_libraries.toml`) as the app reads and
//! writes it: a broken file at startup is said in Messages, a worker writes
//! the file `update` resolved, and two spellings of one library path are
//! one entry.

use std::path::PathBuf;

use crate::app::{Message, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::library::messages::LibraryMessage;
use crate::library::stock_copy::{StockCopyMsg, StockCopyState, StockPrimitiveKind};
use crate::panels::components_panel::global_prefs;

fn prefs_file() -> PathBuf {
    global_prefs::prefs_path().expect("the isolated prefs path")
}

/// app-panels-2-10: a `global_libraries.toml` that cannot be parsed at
/// startup is said in Messages, naming the file, and is left as it was.
#[test]
fn a_broken_global_list_at_startup_is_said_in_messages() {
    let _prefs = IsolatedConfigRoot::new();
    let file = prefs_file();
    let broken = "libraries = [ { path = \"/a.snxlib\" }, oops";
    std::fs::write(&file, broken).expect("write the broken list");

    let (app, _startup) = Signex::new();

    assert!(app.library.global_libraries.is_empty());
    assert!(
        crate::diagnostics::said_whole(&file, "could not be read, so no global library is loaded"),
        "Messages does not name the broken list"
    );
    assert_eq!(std::fs::read_to_string(&file).expect("read"), broken);
}

/// app-panels-2-8: a library a stock copy creates is recorded in the list
/// file `update` resolved, not in the one the worker thread would resolve.
#[test]
fn a_library_a_stock_copy_creates_is_recorded_in_the_list_update_read() {
    let _prefs = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _startup) = Signex::new();
    app.library.stock_copy = Some(StockCopyState {
        source: dir.path().join("stock/symbols/R.snxsym"),
        kind: StockPrimitiveKind::Symbol,
        label: "R".into(),
        previous_unavailable: None,
        error: None,
        selected: None,
    });
    let created = dir.path().join("New").join("New.snxlib");
    let task = app.update(Message::Library(LibraryMessage::StockCopy(
        StockCopyMsg::NewLibraryPathChosen(Some(created.clone())),
    )));
    let _ = crate::persist::run_task::outputs(task);

    let saved = std::fs::read_to_string(prefs_file()).unwrap_or_default();
    assert!(
        saved.contains("New.snxlib"),
        "the created library is not in the list update read: {saved:?}"
    );
}

/// app-panels-2-12: two spellings of one library path (a volume that
/// ignores case) are one global entry, in memory and in the file.
#[test]
fn two_spellings_of_one_library_are_one_global_entry() {
    let _prefs = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _startup) = Signex::new();
    let one = dir.path().join("Parts.snxlib");
    let other = dir.path().join("PARTS.snxlib");
    app.library.installed_libraries = vec![one.clone(), other.clone()];
    for path in [&one, &other] {
        let _ = app.update(Message::Library(
            LibraryMessage::ComponentsPanelPromoteToGlobal(path.clone()),
        ));
    }
    let listed: Vec<&PathBuf> = app
        .library
        .global_libraries
        .iter()
        .map(|e| &e.path)
        .collect();
    assert_eq!(listed, [&one]);
    let saved = std::fs::read_to_string(prefs_file()).expect("the list was written");
    assert!(!saved.contains("PARTS.snxlib"), "{saved}");
}
