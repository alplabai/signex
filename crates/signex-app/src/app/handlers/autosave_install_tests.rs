//! What a recovery copy a person chose to restore does to its open document,
//! for every kind a copy is kept for: it goes in as unsaved edits, and the
//! copy on disk is this session's again. Refusals are in
//! `autosave_lease_tests.rs` and `state/recovery_landing.rs`.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_library::{Symbol, SymbolFile};

use super::autosave_lease_tests::{
    Case, diagram, footprint, job, notebook, pcb, row, schematic, symbol,
};
use crate::app::sheet_repairs::tests::repaired_sheet;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Signex, SymbolDocument, TabKind};
use crate::autosave::{DocStamp, RecoveryOffer, RestoreLoaded, RestoredDocument};
use crate::test_adapter::boardless_tab;
use crate::test_scope::OwnLines;

const STAMP: DocStamp = DocStamp { revision: 1 };

/// A kind by name, and what builds its open document and its copy.
type NamedCase = (&'static str, fn() -> Case);

/// Land the copy the person chose for the document at `path`, as the read of
/// it hands it over.
fn land(app: &mut Signex, path: &Path, copy: RestoredDocument) {
    // The check at open found the copy. The answer to the prompt then holds
    // autosave back until the copy is in.
    app.document_state.autosave.finish_check(path);
    app.document_state.autosave.defer(path);
    assert!(!app.document_state.autosave.needs_write(path, STAMP));
    let offer = RecoveryOffer {
        path: path.to_path_buf(),
        age_secs: 0,
        older_than_file: false,
        saved_age_secs: Some(0),
        checked_at: std::time::SystemTime::UNIX_EPOCH,
    };
    let _task = app.restore_loaded(RestoreLoaded {
        path: path.to_path_buf(),
        offer,
        looked_under: Default::default(),
        result: Ok(copy),
    });
}

fn open_another_sheet(app: &mut Signex) -> PathBuf {
    let path = PathBuf::from("/w/restore-install/other.snxsch");
    app.open_schematic_tab(path.clone(), "other".into(), Default::default());
    path
}

fn path_in_view(app: &Signex) -> &Path {
    &app.document_state.tabs[app.document_state.active_tab].path
}

/// The copy is in, unsaved, and autosave may write for the document again.
fn assert_restored(app: &Signex, path: &Path, what: &str) {
    assert!(app.holds_recoverable_edits(path), "{what}: unsaved");
    assert!(app.document_view.error_notice.is_none(), "{what}");
    let autosave = &app.document_state.autosave;
    assert!(autosave.current_offer().is_none(), "{what}: not offered");
    assert!(autosave.needs_write(path, STAMP), "{what}: autosave is on");
}

#[test]
fn a_copy_goes_into_the_open_document_and_brings_its_tab_forward() {
    let cases: [NamedCase; 8] = [
        ("schematic", schematic),
        ("symbol", symbol),
        ("footprint", footprint),
        ("pcb", pcb),
        ("row", row),
        ("diagram", diagram),
        ("job", job),
        ("notebook", notebook),
    ];
    for (what, case) in cases {
        let Case {
            mut app,
            path,
            copy,
            unchanged,
            ..
        } = case();
        let other = open_another_sheet(&mut app);
        assert_eq!(path_in_view(&app), other, "{what}: fixture");
        assert!(!app.holds_recoverable_edits(&path), "{what}: fixture");

        land(&mut app, &path, copy);

        assert!(!unchanged(&app), "{what}: the copy is in");
        assert_eq!(path_in_view(&app), path, "{what}");
        assert_restored(&app, &path, what);
        assert!(!app.holds_recoverable_edits(&other), "{what}: other sheet");
    }
}

/// A project has no tab of its own to bring forward.
#[test]
fn a_project_copy_goes_in_behind_the_tab_in_view() {
    let mut app = crate::app::handlers::menu::export::tests::app_workspace("/w/install", &[]);
    let other = open_another_sheet(&mut app);
    let path = app.document_state.projects[0].path.clone();
    let mut copy = app.document_state.projects[0].data.clone();
    copy.description = Some("restored".into());

    land(&mut app, &path, RestoredDocument::Project(Box::new(copy)));

    let data = &app.document_state.projects[0].data;
    assert_eq!(data.description.as_deref(), Some("restored"));
    assert_eq!(path_in_view(&app), other);
    assert_restored(&app, &path, "project");
}

/// What reading the copy repaired is said once and not kept on the sheet.
#[test]
fn restoring_a_sheet_copy_logs_and_clears_its_repairs() {
    let needle = "install_repair.snxsch repaired on load";
    let mut app = Signex::new().0;
    let path = PathBuf::from("/w/restore-install/install_repair.snxsch");
    app.open_schematic_tab(path.clone(), "sheet".into(), Default::default());
    let caught = OwnLines::begin();

    let copy = RestoredDocument::Schematic(Box::new(repaired_sheet(false)));
    land(&mut app, &path, copy);

    assert_eq!(caught.count(needle), 1);
    let sheet = app.document_state.engines[&path].document();
    assert!(sheet.unknown.load_repairs.is_empty());
    assert_restored(&app, &path, "schematic");
}

/// The kind that takes a copy goes by the file name, a sheet's here, and the
/// copy is of the symbol editor held at that path. The sheet kind does not
/// take it: the copy stays on offer, which keeps autosave from replacing it.
#[test]
fn a_copy_of_another_kind_stays_on_offer_and_holds_autosave() {
    let mut app = Signex::new().0;
    let path = PathBuf::from("/w/restore-install/symbol.snxsch");
    let file = SymbolFile::from_symbol(Symbol::empty("A"));
    let mut copy = file.clone();
    copy.symbols.push(Symbol::empty("B"));
    let editor = SymbolDocument::new(path.clone(), file);
    let state = &mut app.document_state;
    state.symbol_editors.insert(path.clone(), editor);
    let kind = TabKind::SymbolEditor(path.clone());
    state.tabs.push(boardless_tab("t", path.clone(), kind));

    land(&mut app, &path, RestoredDocument::Symbol(Box::new(copy)));

    let held = &app.document_state.symbol_editors[&path].draft.file;
    assert_eq!(held.symbols.len(), 1, "the open document is as it was");
    assert!(!app.holds_recoverable_edits(&path));
    let autosave = &app.document_state.autosave;
    let offered = autosave.current_offer().map(|offer| offer.path.as_path());
    assert_eq!(offered, Some(path.as_path()), "on offer again");
    assert!(!autosave.needs_write(&path, STAMP), "autosave is held");
    let notice = app.document_view.error_notice.as_ref();
    let detail = notice.expect("the person is told").detail.render_en_us();
    assert!(detail.contains("holds no schematic"), "{detail}");
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_copy_goes_in_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 3] = [
        a_copy_goes_into_the_open_document_and_brings_its_tab_forward,
        a_project_copy_goes_in_behind_the_tab_in_view,
        restoring_a_sheet_copy_logs_and_clears_its_repairs,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
