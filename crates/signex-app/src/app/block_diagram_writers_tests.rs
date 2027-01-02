//! #3174: every change of a block diagram (`.snxblk`), as an undo step or a
//! file write, asks the document lease hook. The changes are found by a
//! source scan for the ways a diagram's history moves or its file is
//! written, and each must be in [`WRITERS`]: asked by named functions that
//! call the hook, or exempt with the reason. A new one fails the scan until
//! it is listed. The behaviour is tested in `block_diagram/lease_tests.rs`.
//! The scan helpers are the project-file writers scan's.

use std::collections::BTreeSet;

use super::writers_tests::{
    asks_the_hook, declared_fn, fn_body, is_test_file, production_lines, rust_files, src,
};

/// How a change is covered: the `(file, fn)` that asks the hook before it,
/// or the reason it is no edit of a held diagram.
enum Cover {
    Asked(&'static str, &'static str),
    Exempt(&'static str),
}

use Cover::{Asked, Exempt};

const EDIT: &str = "app/block_diagram/edit.rs";
const SYNC_JOB: &str = "app/block_diagram_sync/operands.rs";
const HISTORY: &str = "app/handlers/document_files/history.rs";

/// Every function that moves a diagram's history or writes its file:
/// `(file under src/, fn, how it is covered)`.
#[rustfmt::skip]
const WRITERS: &[(&str, &str, Cover)] = &[
    (EDIT, "edit_block_diagram", Asked(EDIT, "edit_block_diagram")),
    ("app/state/step_lease.rs", "take_block_diagram_step",
        Asked(EDIT, "try_step_block_diagram")),
    ("app/block_diagram/review.rs", "apply_review",
        Asked("app/block_diagram/review.rs", "apply_review")),
    ("app/block_diagram_sync/tab_merge.rs", "merge_into_tab",
        Asked("app/block_diagram_sync/tab_merge.rs", "merge_into_tab")),
    ("app/block_diagram_sync/job.rs", "generate", Asked(SYNC_JOB, "block_diagram_sync_job")),
    ("app/block_diagram_sync/job.rs", "regenerate", Asked(SYNC_JOB, "block_diagram_sync_job")),
    ("app/state/diagram_save.rs", "encoded_diagram",
        Exempt("Save, which the hook is never asked about")),
    ("app/block_diagram/restore.rs", "install_restored_block_diagram",
        Asked(HISTORY, "handle_history_restore_clicked")),
    ("app/state/document_kinds/block_diagram.rs", "install",
        Asked(HISTORY, "handle_history_restore_clicked")),
    ("app/state/document.rs", "take_block_diagram_copy",
        Asked("app/handlers/autosave_recovery.rs", "restore_loaded")),
    ("app/state/document_kinds/block_diagram.rs", "begin_copy",
        Exempt("the recovery copy, not the diagram's file")),
        ("app/project_save_as/unsaved.rs", "encode_unlisted",
            Exempt("Save Project As, which writes the diagram into the copy only")),
];

/// The ways a diagram's history moves, its open diagram is changed in place
/// (even without an undo step) or its file is written.
const WRITE_SITES: &[&str] = &[
    "editor.record(",
    "editor.step(",
    "editor.take_copy(",
    "editor.take_resync(",
    "&mut editor.diagram",
    "write_block_diagram(",
    "encode_block_diagram(",
    "replace_block_diagram(",
    "install_restored_block_diagram(",
];

fn is_write_site(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("use ") {
        return false;
    }
    let declares = |site: &str| line.contains(&format!("fn {site}"));
    assigns_the_diagram(line)
        || WRITE_SITES
            .iter()
            .any(|site| line.contains(site) && !declares(site))
}

/// `editor.diagram = …`, an assignment and not an `==` comparison.
fn assigns_the_diagram(line: &str) -> bool {
    const SITE: &str = "editor.diagram =";
    (line.match_indices(SITE)).any(|(at, _)| !line[at + SITE.len()..].starts_with('='))
}

/// Every `(file, fn)` holding a write site, in production code.
fn scanned_writers() -> BTreeSet<(String, String)> {
    let mut files = Vec::new();
    rust_files(&src(), &mut files);
    let mut found = BTreeSet::new();
    for rel in files.into_iter().filter(|f| !is_test_file(f)) {
        let text = std::fs::read_to_string(src().join(&rel)).expect("read source");
        let mut current = String::new();
        for line in production_lines(&text) {
            if let Some(name) = declared_fn(&line) {
                current = name.to_string();
            }
            if is_write_site(&line) {
                found.insert((rel.clone(), current.clone()));
            }
        }
    }
    found
}

#[test]
fn every_block_diagram_writer_is_listed() {
    let scanned = scanned_writers();
    let listed: BTreeSet<(String, String)> = WRITERS
        .iter()
        .map(|(file, name, _)| (file.to_string(), name.to_string()))
        .collect();
    let unlisted: Vec<_> = scanned.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "block diagram writers missing from WRITERS (ask the lease hook, then list them): \
         {unlisted:?}"
    );
    let gone: Vec<_> = listed.difference(&scanned).collect();
    assert!(
        gone.is_empty(),
        "WRITERS entries with no write site left: {gone:?}"
    );
}

#[test]
fn every_listed_block_diagram_asker_calls_the_lease_hook() {
    let mut silent = Vec::new();
    for (file, name, cover) in WRITERS {
        match cover {
            Asked(asker_file, asker) => match fn_body(asker_file, asker) {
                Some(body) if asks_the_hook(&body) => {}
                Some(_) => silent.push(format!("{asker_file} {asker} (for {file} {name})")),
                None => silent.push(format!("{asker_file} {asker} not found (for {name})")),
            },
            Exempt(reason) => assert!(
                !reason.trim().is_empty(),
                "{file} {name}: exempt with no reason"
            ),
        }
    }
    assert!(
        silent.is_empty(),
        "askers that do not ask the hook: {silent:?}"
    );
}

/// The scan finds a step and a file write, and skips a declaration and a
/// comment.
#[test]
fn the_scan_finds_a_step_and_a_write_and_skips_declarations() {
    assert!(is_write_site("            editor.record(before, depth);"));
    assert!(is_write_site("        if !editor.step(undo) {"));
    assert!(is_write_site(
        "        write_block_diagram(&self.target, &diagram, token)?;"
    ));
    assert!(!is_write_site(
        "    pub(crate) fn install_restored_block_diagram(&mut self, path: &Path) {"
    ));
    assert!(!is_write_site(
        "    /// see `install_restored_block_diagram(`"
    ));
}

/// The open diagram changed in place, with no undo step, is a write site; a
/// comparison of it is not.
#[test]
fn the_scan_finds_a_diagram_changed_in_place_and_skips_a_comparison() {
    assert!(is_write_site(
        "    let before = std::mem::replace(&mut editor.diagram, next);"
    ));
    assert!(is_write_site(
        "        let blocks = &mut editor.diagram.blocks;"
    ));
    assert!(is_write_site("        editor.diagram = restored;"));
    assert!(!is_write_site("        && editor.diagram == **after"));
    assert!(!is_write_site("    if editor.diagram != base {"));
}
