//! A headless run's command client and a library outside the run's folders
//! (`docs/CLI.md`, "Only this run's folders are shown"): what a refusal
//! tells of the library, the libraries a search leaves out, and the
//! commands that refuse such a library before reading anything of it.

use std::path::Path;

use serde_json::json;
use signex_i18n::RenderTranslatable;

use super::library_scope::{
    args_of, hold_only, library_on_disk, run_headless, run_with_an_outside_library,
};
use super::library_scope_updates::waiting_entry;
use crate::app::command::CommandOutcome;
use crate::library::updates_dialog::LibraryUpdatesState;

const OUTSIDE: &str = "is outside the folders this run was given";

/// The reason a command was refused for.
fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// A library the run's project file does not list by its path: a refusal
/// names it and its id and tells no path, unless the request itself named
/// it by its path. A search names it among the libraries it left out.
#[test]
fn an_outside_library_not_listed_by_path_is_refused_without_its_path() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_out, file) = run_with_an_outside_library(a.path(), b.path());
    let listed = &mut app.document_state.projects[0].data.libraries;
    listed.retain(|entry| entry.library_id != Some(id_out));
    hold_only(&mut app, &[a.path()]);
    let project = format!("document={}", a.path().join("P.snxprj").display());
    let (_, read) = args_of("query_library", &["library=x".into(), project]);
    let folder = Path::new(&file).parent().expect("a folder");
    let unnamed = format!(
        "library `Outside` ({id_out}) {OUTSIDE}; start the run with `--allow-path` and the \
         folder that holds it, which the library settings in the app show"
    );

    for named in [id_out.to_string(), "Outside".to_string()] {
        let found = app.open_library_named(&named, &read).map(|l| l.library_id);
        assert_eq!(found, Err(unnamed.clone()), "{named}");
    }
    let by_path = app.open_library_named(&file, &read).map(|l| l.library_id);
    let given = format!(
        "library `Outside` ({id_out}) {OUTSIDE}; give its folder with `--allow-path {}`",
        folder.display()
    );
    assert_eq!(by_path, Err(given));
    let reasons = app.run_outside_reasons();
    assert_eq!(reasons.get(&id_out), Some(&unnamed));
    let skipped = app.search_skipped_libraries(&read);
    let expected = json!({"library": "Outside", "id": id_out.to_string(), "reason": unnamed});
    assert_eq!(skipped, [expected]);
    let told = format!("{reasons:?} {skipped:?}");
    let folder = folder.display().to_string();
    assert!(!told.contains(&folder), "{told}");
}

/// The run's project file lists the library's path: the reason gives the
/// folder to allow however the library was named, and a search names it.
#[test]
fn an_outside_library_listed_by_path_is_refused_with_its_folder() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_out, file) = run_with_an_outside_library(a.path(), b.path());
    hold_only(&mut app, &[a.path()]);
    let project = format!("document={}", a.path().join("P.snxprj").display());
    let (_, read) = args_of("query_library", &["library=x".into(), project]);
    let folder = Path::new(&file).parent().expect("a folder").display();
    let given = format!(
        "library `Outside` ({id_out}) {OUTSIDE}; give its folder with `--allow-path {folder}`"
    );

    assert_eq!(app.run_outside_reasons().get(&id_out), Some(&given));
    let skipped = app.search_skipped_libraries(&read);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0]["reason"], json!(given));

    // Its folder allowed: nothing left out.
    hold_only(&mut app, &[a.path(), b.path()]);
    assert!(app.run_outside_reasons().is_empty());
    assert!(app.search_skipped_libraries(&read).is_empty());
}

/// A library renamed while a run holds it keeps no verdict: the old path's
/// goes, and the new path, never judged off the UI thread, counts as
/// outside, even inside the run's folders.
#[test]
fn a_renamed_library_is_unjudged_at_its_new_path() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_out, file) = run_with_an_outside_library(a.path(), b.path());
    hold_only(&mut app, &[a.path(), b.path()]);
    let old = std::path::PathBuf::from(&file);
    assert!(
        app.library.run_reads_root(&old),
        "judged inside as the run starts"
    );
    let new = old.with_file_name("Renamed.snxlib");
    std::fs::rename(&old, &new).expect("rename on disk");

    let moved = app.library.relocate_library(&old, &new);

    moved.expect("relocate");
    assert!(
        !app.library.run_reads_root(&new),
        "unjudged at its new path"
    );
    assert!(
        !app.library.run_reads_root(&old),
        "no verdict left on the old"
    );
    assert!(app.library_id_outside_run(id_out));
}

/// A library mounted during a run gets the verdict its preparing worker
/// reached; `update` judges nothing itself. One opened by a synchronous
/// path has no verdict and counts as outside, even inside the folders.
#[test]
fn a_mounted_library_keeps_the_verdict_its_worker_sent() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::app::Message;
    use crate::library::LibraryMessage;
    use crate::library::mount::{MountIntent, prepare_mount_off_thread_for};
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, ..) = run_with_an_outside_library(a.path(), b.path());
    let (late, synchronous) = (
        b.path().join("late/Late.snxlib"),
        b.path().join("sync/S.snxlib"),
    );
    for file in [&late, &synchronous] {
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
    }
    let (id_late, id_sync) = (library_on_disk(&late), library_on_disk(&synchronous));
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    app.limit_reads_to_run_folders(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        true
    });
    app.library.request_mount(&late, MountIntent::Silent);
    let run = app.run_folders().cloned();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let prepared = runtime.block_on(prepare_mount_off_thread_for(late.clone(), run));
    let judged = calls.load(Ordering::SeqCst);

    let _ = app.update(Message::Library(LibraryMessage::MountFinished {
        path: late.clone(),
        prepared,
    }));
    app.library.open_library(synchronous.clone()).expect("Sync");

    let mut open = app.library.open_libraries.iter();
    assert!(open.any(|library| library.library_id == id_late), "mounted");
    assert!(!app.library_id_outside_run(id_late), "the worker's verdict");
    assert!(
        app.library_id_outside_run(id_sync),
        "unjudged counts as outside"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        judged,
        "update judged nothing"
    );
}

/// `apply_library_updates` checks each part's library before it compares
/// any value: a library value asked of a part of an outside library is
/// refused with that library's reason, not with what its update holds.
#[test]
fn a_library_value_of_an_outside_part_is_refused_before_it_is_compared() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_p, id_out, _) = run_with_an_outside_library(a.path(), b.path());
    hold_only(&mut app, &[a.path()]);
    let sheet = a.path().join("a.snxsch");
    let entries = vec![waiting_entry("U1", id_p), waiting_entry("U7", id_out)];
    let mut state = LibraryUpdatesState::new(sheet.clone(), entries);
    let engine = app.document_state.engines.get(&sheet);
    state.engine_instance = engine.map_or(0, signex_engine::Engine::instance_id);
    app.library.library_updates = Some(state);
    let document = format!("document={}", sheet.display());

    let outcome = run_headless(
        &mut app,
        "apply_library_updates",
        &[&document, "designators=U1", "use_library=U7:mpn"],
    );

    let reason = refusal(&outcome);
    assert!(reason.contains(OUTSIDE), "{reason}");
    assert!(reason.contains(&id_out.to_string()), "{reason}");
    let still = app.library.library_updates.as_ref().expect("still waiting");
    assert_eq!(still.entries.len(), 2, "the dialog is as it was");
}

/// An alternate the project holds for an outside library comes off and
/// can be reordered, as its key is built from the ids alone; a new one of
/// that library is never added.
#[test]
fn an_alternate_of_an_outside_library_comes_off_but_is_never_added() {
    const LINE: &str = "mpn:X";
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_out, _) = run_with_an_outside_library(a.path(), b.path());
    hold_only(&mut app, &[a.path()]);
    let part = uuid::Uuid::now_v7();
    let key = format!("{id_out}/{part}");
    let project = &mut app.document_state.projects[0].data;
    let seeded = project.add_bom_alternate(LINE, &key);
    seeded.expect("seed the alternate");
    let document = format!("document={}", a.path().join("a.snxsch").display());
    let library = format!("library={id_out}");
    let held = format!("part={part}");
    let new = format!("part={}", uuid::Uuid::now_v7());
    let line = format!("line={LINE}");

    let added = run_headless(
        &mut app,
        "bom_add_alternate",
        &[&document, &line, &library, &new],
    );
    let reason = refusal(&added);
    assert!(reason.contains(OUTSIDE), "{reason}");
    let ordered = run_headless(
        &mut app,
        "bom_set_alternate_order",
        &[&document, &line, &library, &held, "position=1"],
    );
    assert!(
        !matches!(ordered, CommandOutcome::Disabled { .. }),
        "{ordered:?}"
    );
    let removed = run_headless(
        &mut app,
        "bom_remove_alternate",
        &[&document, &line, &library, &held],
    );

    assert!(
        !matches!(removed, CommandOutcome::Disabled { .. }),
        "{removed:?}"
    );
    let alternates = app.document_state.projects[0].data.bom_alternates_of(LINE);
    assert!(alternates.is_empty(), "{alternates:?}");
}
