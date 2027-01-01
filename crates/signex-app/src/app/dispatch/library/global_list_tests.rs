//! The global library list (`global_libraries.toml`) as the app reads and
//! writes it: a broken file at startup is said in Messages, a worker writes
//! the file `update` resolved, and two spellings of one library path are
//! one entry only once a probe decided the folder ignores case.

use std::path::PathBuf;

use crate::app::state::project_case::CaseProbeOutcome;
use crate::app::{Message, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::library::messages::LibraryMessage;
use crate::library::stock_copy::{StockCopyMsg, StockCopyState, StockPrimitiveKind};
use crate::panels::components_panel::global_prefs;
use crate::test_scope::OwnLines;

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

    let caught = OwnLines::begin();
    let (app, _startup) = Signex::new();

    assert!(app.library.global_libraries.is_empty());
    assert!(
        caught.said_whole(&file, "could not be read, so no global library is loaded"),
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

/// Promote every library in `paths` from Installed to Global, in order.
fn promote_all(app: &mut Signex, paths: &[&PathBuf]) {
    for path in paths {
        let _ = app.update(Message::Library(
            LibraryMessage::ComponentsPanelPromoteToGlobal((*path).clone()),
        ));
    }
}

fn listed(app: &Signex) -> Vec<PathBuf> {
    app.library
        .global_libraries
        .iter()
        .map(|e| e.path.clone())
        .collect()
}

fn saved_paths() -> Vec<PathBuf> {
    let saved = global_prefs::load().expect("the list reads");
    saved.into_iter().map(|e| e.path).collect()
}

/// app-panels-2-12: two spellings of one library path, in a folder a probe
/// decided ignores case, are one global entry, in memory and in the file.
#[test]
fn two_spellings_of_one_library_are_one_global_entry() {
    let _prefs = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _startup) = Signex::new();
    app.document_state
        .dir_case
        .record(dir.path(), CaseProbeOutcome::Decided(true));
    let one = dir.path().join("Parts.snxlib");
    let other = dir.path().join("PARTS.snxlib");
    app.library.installed_libraries = vec![one.clone(), other.clone()];
    promote_all(&mut app, &[&one, &other]);
    assert_eq!(listed(&app), [one]);
    let saved = std::fs::read_to_string(prefs_file()).expect("the list was written");
    assert!(!saved.contains("PARTS.snxlib"), "{saved}");
}

/// app-panels-2-12: two libraries whose paths differ only in case, in a
/// folder that is case-sensitive or was never probed, are two libraries:
/// promoting both lists both, and neither leaves Installed unlisted.
#[test]
fn case_distinct_libraries_stay_two_global_entries_unless_a_probe_folds_them() {
    for probe in [None, Some(false)] {
        let _prefs = IsolatedConfigRoot::new();
        let dir = tempfile::tempdir().expect("temp dir");
        let (mut app, _startup) = Signex::new();
        if let Some(ignores_case) = probe {
            app.document_state
                .dir_case
                .record(dir.path(), CaseProbeOutcome::Decided(ignores_case));
        }
        let one = dir.path().join("Parts.snxlib");
        let other = dir.path().join("PARTS.snxlib");
        app.library.installed_libraries = vec![one.clone(), other.clone()];
        promote_all(&mut app, &[&one, &other]);
        assert_eq!(listed(&app), [one.clone(), other.clone()], "{probe:?}");
        assert!(app.library.installed_libraries.is_empty(), "{probe:?}");
        assert_eq!(saved_paths(), [one, other], "{probe:?}");
    }
}

/// app-panels-2-12: removing one of two case-distinct libraries in a folder
/// never probed leaves the other's entry in `global_libraries.toml`.
#[test]
fn removing_one_case_distinct_library_keeps_the_other_listed() {
    let _prefs = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _startup) = Signex::new();
    let one = dir.path().join("Parts.snxlib");
    let other = dir.path().join("PARTS.snxlib");
    app.library.installed_libraries = vec![one.clone(), other.clone()];
    promote_all(&mut app, &[&one, &other]);
    app.ui_state
        .start_screen
        .removing_libraries
        .insert(one.clone());

    let task = app.unregister_removed_libraries(std::slice::from_ref(&one));
    let _ = crate::persist::run_task::outputs(task);

    assert_eq!(saved_paths(), [other]);
}
