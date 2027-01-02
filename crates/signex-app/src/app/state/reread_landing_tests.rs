//! What a file read back does to the document held: an edit is never lost to
//! it, and what it leaves reads as the file says.

use signex_library::{Footprint, LoadRepair, Symbol};
use signex_types::schematic::SchematicSheet;

use super::*;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Signex, TabInfo, TabKind};

const JOB: &str = "/w/a.snxout";

/// Nothing open; recovery copies are kept, as in the product.
fn state() -> DocumentState {
    let mut docs = Signex::new().0.document_state;
    docs.autosave.set_dir(Some("/recovery".into()));
    docs
}

fn show(docs: &mut DocumentState, path: &Path, kind: TabKind) {
    docs.tabs.push(TabInfo {
        title: "t".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
}

fn hash(bytes: &[u8]) -> ContentHash {
    ContentHash::of(bytes)
}

/// The job that writes to `folder`, which tells two jobs apart.
fn job(folder: &str) -> OutputJob {
    OutputJob {
        folder: folder.into(),
        ..OutputJob::default()
    }
}

/// The job read from its file as `old`.
fn with_job() -> DocumentState {
    let mut docs = state();
    docs.hold_read_output_job(Path::new(JOB), job("old"), hash(b"old"));
    docs
}

#[test]
fn a_job_read_waits_for_the_record_being_written_and_is_repeated_after_one() {
    let path = Path::new(JOB);
    let mut docs = state();
    assert_eq!(docs.plan_read_output_job(path, true, false), JobRead::Land);
    assert_eq!(docs.plan_read_output_job(path, true, true), JobRead::Again);

    docs.output_job_record_begun(path);
    for is_raced in [false, true] {
        let next = docs.plan_read_output_job(path, true, is_raced);
        assert_eq!(next, JobRead::AfterRecord);
        let failed = docs.plan_read_output_job(path, false, is_raced);
        assert_eq!(failed, JobRead::Land, "a failed read says so at once");
    }

    docs.hold_read_output_job(path, job("held"), hash(b"held"));
    assert_eq!(docs.plan_read_output_job(path, true, true), JobRead::Land);
}

/// A draft held meanwhile keeps its edits and its own baseline.
#[test]
fn a_read_never_replaces_a_job_draft_held_meanwhile() {
    let path = Path::new(JOB);
    let mut docs = with_job();
    assert_eq!(docs.recovery_check_due, [path.to_path_buf()]);

    docs.hold_read_output_job(path, job("new"), hash(b"new"));

    assert_eq!(docs.output_jobs[path], job("old"));
    assert_eq!(docs.document_saves.baseline(path), Some(hash(b"old")));
    assert_eq!(docs.recovery_check_due.len(), 1, "no second check");
}

#[test]
fn a_job_is_read_again_only_while_held_and_not_being_saved() {
    let path = Path::new(JOB);
    assert_eq!(state().plan_output_job_reload(path), JobReload::NotHeld);
    let mut docs = with_job();
    let read = JobReload::Read(Box::new(job("old")));
    assert_eq!(docs.plan_output_job_reload(path), read);
    docs.output_job_save_begun(path);
    assert_eq!(docs.plan_output_job_reload(path), JobReload::Saving);
}

/// The file takes the draft's place and the draft reads clean, with the
/// file's baseline; with no tab the draft goes.
#[test]
fn a_job_read_again_replaces_the_draft_it_was_asked_over() {
    let path = Path::new(JOB);
    for has_tab in [true, false] {
        let mut docs = with_job();
        if has_tab {
            show(&mut docs, path, TabKind::OutputJob);
        }
        assert_eq!(docs.has_output_job_tab(path), has_tab);
        docs.set_output_job(path.to_path_buf(), Some(job("edited")));
        docs.mark_document_dirty(path);

        let found = docs.replace_reread_output_job(path, &job("edited"), &job("new"), hash(b"new"));

        assert!(found.is_some());
        assert_eq!(
            docs.output_jobs.get(path),
            has_tab.then(|| job("new")).as_ref()
        );
        assert!(!docs.is_document_dirty(path));
        assert_eq!(docs.document_saves.baseline(path), Some(hash(b"new")));
    }
}

/// An edit made, or a save begun, while the read ran: nothing changes.
#[test]
fn a_job_edited_or_saved_during_the_read_keeps_its_draft() {
    let path = Path::new(JOB);
    for is_saving in [false, true] {
        let mut docs = with_job();
        docs.set_output_job(path.to_path_buf(), Some(job("edited")));
        docs.mark_document_dirty(path);
        let mut asked_over = job("old");
        if is_saving {
            asked_over = job("edited");
            docs.output_job_save_begun(path);
        }

        let found = docs.replace_reread_output_job(path, &asked_over, &job("new"), hash(b"new"));

        assert!(found.is_none());
        assert_eq!(docs.output_jobs[path], job("edited"));
        assert!(docs.is_document_dirty(path));
        assert_eq!(docs.document_saves.baseline(path), Some(hash(b"old")));
    }
}

/// A restore commits a board's bytes only when the file holds the board.
#[test]
fn a_repaired_board_stays_unsaved_and_is_not_committed() {
    let path = Path::new("/w/b.snxpcb");
    let mut docs = state();
    docs.mark_document_dirty(path);
    assert_eq!(docs.settle_reread_board(path, false), LandedRead::CLEAN);
    assert!(!docs.is_document_dirty(path), "the stale mark goes");

    let landed = docs.settle_reread_board(path, true);
    assert!(docs.is_document_dirty(path));
    assert!(landed.is_installed && landed.is_repaired && !landed.commits);
}

/// A repaired footprint stays unsaved as a board does, yet is committed.
#[test]
fn a_repaired_footprint_stays_unsaved_and_is_committed() {
    let path = Path::new("/w/f.snxfpt");
    let mut docs = state();
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    docs.open_read_footprint(path.to_path_buf(), file.clone(), true);
    docs.mark_document_dirty(path);

    let clean = docs.replace_reread_footprint(path, file.clone(), true);
    assert_eq!(clean, LandedRead::CLEAN);
    assert!(!docs.is_document_dirty(path));

    let mut repaired = file;
    repaired.footprints[0].load_repairs = vec![LoadRepair::DanglingRemoved(3)];
    let landed = docs.replace_reread_footprint(path, repaired, false);
    assert!(docs.is_document_dirty(path));
    assert!(landed.is_installed && landed.is_repaired && landed.commits);
    let editor = &docs.footprint_editors[path];
    assert!(editor.gui.state.global_snap_disabled, "the switch given");
}

/// The counter goes on, so a warning raised on the old editor reads stale.
#[test]
fn a_symbol_read_again_is_clean_and_carries_its_history_counter_on() {
    let path = Path::new("/w/s.snxsym");
    let mut docs = state();
    let file = SymbolFile::from_symbol(Symbol::empty("S"));
    docs.open_read_symbol(path.to_path_buf(), file.clone());
    let editor = docs.symbol_editors.get_mut(path).expect("the editor");
    editor.draft.mark_dirty();
    let before = editor.draft.history_generation;
    assert!(docs.is_document_dirty(path));

    assert_eq!(docs.replace_reread_symbol(path, file), LandedRead::CLEAN);

    assert!(!docs.is_document_dirty(path));
    let after = docs.symbol_editors[path].draft.history_generation;
    assert_eq!(after, before + 1);
}

/// A switch reads a clean sheet with a tab again, leaves a dirty one alone
/// and hands the rest to their kinds, in the order the files changed.
#[test]
fn a_branch_switch_reads_clean_documents_again_and_keeps_edits() {
    let mut docs = app_workspace("/w", &[]).document_state;
    let root = Path::new("/w");
    let changed: Vec<PathBuf> = ["clean", "edited", "parked"]
        .map(|stem| PathBuf::from(format!("{stem}.snxsch")))
        .into();
    for rel in &changed {
        open_with(&mut docs, &root.join(rel), SchematicSheet::default());
    }
    for rel in &changed[..2] {
        show(&mut docs, &root.join(rel), TabKind::Schematic);
    }
    docs.mark_document_dirty(&root.join(&changed[1]));
    assert!(docs.is_document_dirty(&root.join(&changed[1])));

    let plan = docs.plan_switch_rereads(root, &changed);

    let clean = SwitchReread::Tab(root.join(&changed[0]));
    let parked = SwitchReread::Untabbed(root.join(&changed[2]));
    assert_eq!(plan, [clean, parked]);
}

#[test]
fn a_parked_sheet_goes_with_its_disk_records() {
    let path = Path::new("/w/a.snxsch");
    let mut docs = state();
    assert!(!docs.drop_parked_sheet(path), "none is held");
    open_with(&mut docs, path, SchematicSheet::default());
    docs.document_saves
        .set_baseline_from_read(path.to_path_buf(), hash(b"a"));

    assert!(docs.drop_parked_sheet(path));

    assert!(!docs.engines.contains_key(path));
    assert_eq!(docs.document_saves.baseline(path), None);
}
