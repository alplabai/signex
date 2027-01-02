//! Git, history and file features on a library-server library (#3425): each
//! is refused with a Messages line that names the feature and the library,
//! the pure-git controls are hidden, and a local library behaves as before.

use std::path::{Path, PathBuf};

use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::library::messages::LibraryMessage;
use crate::library::recovery::{GitMissingChoice, RecoveryDialog};
use crate::library::server_gate_tests::{mount_local_library, mount_server_library, unique_name};
use crate::library::stock_copy::{StockCopyMsg, StockCopyState, StockPrimitiveKind};
use crate::test_scope::OwnLines;
use signex_library::SymbolFile;

const PIN_NAME_CR: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-library/tests/fixtures/snxsym/pin_name_cr.snxsym"
));

/// An app with a mounted library-server library and a mounted local one,
/// each under a name no other test's Messages lines carry.
struct Fixture {
    app: Signex,
    server: PathBuf,
    server_name: String,
    local: PathBuf,
    local_name: String,
    /// The fixture's own lines: each refusal is said by a handler that
    /// holds the app, on the test's thread.
    caught: OwnLines,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, _task) = Signex::new();
        let server_name = unique_name("Srv");
        let local_name = unique_name("Loc");
        let server = mount_server_library(&mut app.library, dir.path(), &server_name);
        let local = mount_local_library(&mut app.library, dir.path(), &local_name);
        Self {
            app,
            server,
            server_name,
            local,
            local_name,
            caught: OwnLines::begin(),
            _dir: dir,
        }
    }

    fn open_tab(&mut self, library: &Path) {
        let tabs = &mut self.app.document_state;
        tabs.tabs.push(TabInfo {
            title: "Library".into(),
            path: library.to_path_buf(),
            project_id: None,
            kind: TabKind::LibraryBrowser(library.to_path_buf()),
        });
        tabs.active_tab = tabs.tabs.len() - 1;
    }
}

/// The start of the refusal line of `feature` for the library `name`.
fn refusal(feature: &str, name: &str) -> String {
    format!("{feature} is not available for a library-server library: {name}")
}

#[test]
fn commit_now_is_refused_on_a_server_library_and_untouched_on_a_local_one() {
    let mut fx = Fixture::new();
    let line = refusal("Commit now", &fx.server_name);
    assert_eq!(fx.caught.count(&line), 0);
    let _ = fx
        .app
        .update(Message::Library(LibraryMessage::BrowserCommitPending {
            library_path: fx.server.clone(),
        }));
    assert_eq!(
        fx.caught.count(&line),
        1,
        "the refusal names feature and library"
    );

    let local_line = refusal("Commit now", &fx.local_name);
    let _ = fx
        .app
        .update(Message::Library(LibraryMessage::BrowserCommitPending {
            library_path: fx.local.clone(),
        }));
    assert_eq!(
        fx.caught.count(&local_line),
        0,
        "a local library is not refused"
    );
}

#[test]
fn history_is_hidden_and_a_restore_refused_on_a_server_library() {
    let mut fx = Fixture::new();
    fx.open_tab(&fx.server.clone());
    assert_eq!(
        fx.app.history_target_path(),
        None,
        "the History panel has nothing to track for a server library"
    );
    let line = refusal("Restoring from history", &fx.server_name);
    let _ = fx.app.handle_history_restore_clicked("0123abc");
    assert_eq!(fx.caught.count(&line), 1);

    // A local library tab still tracks its history, and its restore is not
    // refused for being a server library.
    fx.open_tab(&fx.local.clone());
    assert_eq!(fx.app.history_target_path(), Some(fx.local.clone()));
    let local_line = refusal("Restoring from history", &fx.local_name);
    let _ = fx.app.handle_history_restore_clicked("0123abc");
    assert_eq!(fx.caught.count(&local_line), 0);
}

#[test]
fn enable_version_control_is_refused_on_a_server_library_and_opens_on_a_local_one() {
    let mut fx = Fixture::new();
    let server_dir = fx.server.parent().unwrap().to_path_buf();
    let line = refusal("Enable Version Control", &fx.server_name);
    let _ = fx
        .app
        .open_library_vcs_dialog_at(fx.server.clone(), server_dir);
    assert_eq!(fx.caught.count(&line), 1);
    assert!(fx.app.ui_state.enable_version_control.is_none());

    let local_dir = fx.local.parent().unwrap().to_path_buf();
    let _ = fx
        .app
        .open_library_vcs_dialog_at(fx.local.clone(), local_dir);
    assert!(
        fx.app.ui_state.enable_version_control.is_some(),
        "the dialog still opens for a local library"
    );
}

#[test]
fn a_symbol_file_save_into_a_server_library_folder_is_refused() {
    let mut fx = Fixture::new();
    let beside = |library: &Path| library.parent().unwrap().join("symbols").join("a.snxsym");
    let line = refusal("Saving a symbol or footprint file", &fx.server_name);
    let error = fx
        .app
        .save_primitive_tab_at(&beside(&fx.server))
        .expect_err("the save is refused");
    assert!(error.to_string().contains(&line), "{error}");

    // The same save beside a local library meets its own checks, not this one.
    let error = fx
        .app
        .save_primitive_tab_at(&beside(&fx.local))
        .expect_err("no editor backs the file");
    assert!(
        !error.to_string().contains("library-server library"),
        "{error}"
    );
}

/// What its library refuses is said first, whoever saves: the person's own
/// Save, which writes a repair, would not write this one either.
#[test]
fn a_repaired_symbol_in_a_server_library_folder_is_refused_for_its_library() {
    let mut fx = Fixture::new();
    let path = fx.server.parent().unwrap().join("symbols").join("a.snxsym");
    let (file, repairs) = SymbolFile::from_bytes_repairing(PIN_NAME_CR).expect("opens");
    fx.app.open_symbol_editor_tab(path.clone(), file);
    fx.app.open_repaired_symbol(&path, &repairs);
    let line = refusal("Saving a symbol or footprint file", &fx.server_name);
    for save in [
        fx.app.save_primitive_tab_at(&path),
        fx.app.save_primitive_tab_explicitly(&path),
    ] {
        let error = save.expect_err("the save is refused");
        assert!(error.to_string().contains(&line), "{error}");
    }
    let editor = &fx.app.document_state.symbol_editors[&path];
    assert!(editor.draft.is_read_only(), "the repair is still owed");
}

#[test]
fn a_git_repair_is_refused_on_a_server_library_and_goes_on_for_a_local_one() {
    let mut fx = Fixture::new();
    let dialog = |path: &Path| RecoveryDialog::GitMissing {
        path: path.to_path_buf(),
        remote: None,
        error: None,
    };
    fx.app.library.recovery = Some(dialog(&fx.server));
    let line = refusal("Repairing a git repository", &fx.server_name);
    let reinit = || Message::Library(LibraryMessage::RecoveryGitMissing(GitMissingChoice::ReInit));
    let _ = fx.app.update(reinit());
    assert_eq!(fx.caught.count(&line), 1);
    assert!(fx.app.library.recovery.is_none(), "the dialog closes");

    fx.app.library.recovery = Some(dialog(&fx.local));
    let _ = fx.app.update(reinit());
    let local_line = refusal("Repairing a git repository", &fx.local_name);
    assert_eq!(fx.caught.count(&local_line), 0);
    assert!(
        fx.app.library.recovery.is_some(),
        "the local re-init runs and keeps its dialog until it finishes"
    );
}

#[test]
fn a_stock_copy_into_a_server_library_is_refused_with_a_reason() {
    let mut fx = Fixture::new();
    fx.app.library.stock_copy = Some(StockCopyState {
        source: PathBuf::from("stock.snxsym"),
        kind: StockPrimitiveKind::Symbol,
        label: "R".into(),
        previous_unavailable: None,
        error: None,
        selected: None,
    });
    let _ = fx.app.update(Message::Library(LibraryMessage::StockCopy(
        StockCopyMsg::TargetPicked(fx.server.clone()),
    )));
    let open = fx.app.library.stock_copy.as_ref();
    assert!(
        open.expect("the dialog stays").error.is_some(),
        "it says why"
    );
}

#[test]
fn the_start_libraries_page_marks_a_server_library_so_its_version_control_cell_reads_none() {
    let fx = Fixture::new();
    let screen = &fx.app.ui_state.start_screen;
    let rows = crate::start_screen::loaded_libraries(&fx.app.library, screen);
    let row = |file: &Path| rows.iter().find(|row| row.path == file).expect("listed");
    assert!(row(&fx.server).server);
    assert!(!row(&fx.local).server);
}

#[test]
fn a_branch_switch_holds_only_the_library_file_of_a_server_library() {
    let fx = Fixture::new();
    let root = fx.server.parent().unwrap().parent().unwrap().to_path_buf();
    let held = fx.app.branch_switch_held_paths(&root);
    let server_dir = PathBuf::from(&fx.server_name);
    let local_dir = PathBuf::from(&fx.local_name);
    assert!(held.contains(&server_dir.join(format!("{}.snxlib", fx.server_name))));
    assert!(!held.contains(&server_dir), "its folder is not held");
    assert!(held.contains(&local_dir), "a local folder is still held");
}
