//! What a read, a reload, a change on disk or a save that ended leaves in a
//! notebook.

use std::path::PathBuf;
use std::time::SystemTime;

use signex_notebook::{NotebookDocument, NotebookLoad, NotebookSources};

use super::{NotebookChange, NotebookFound, NotebookLanded, NotebookReload, NotebookSaveEnd};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, ProjectId};
use crate::persist::ContentHash;

const TEXT: &str = "= Power\n";
/// A header that is never closed: the one thing no notebook file holds.
const NO_NOTEBOOK: &str = "+++\n= Power\n";

/// A project with its notebook read from [`TEXT`], and the notebook's path.
fn with_notebook() -> (DocumentState, ProjectId, PathBuf) {
    let mut docs = app_workspace("/w/notebook-reads", &[]).document_state;
    docs.autosave.set_dir(Some(PathBuf::from("/w/recovery")));
    let id = docs.projects[0].id;
    let path = docs.notebook_path_of(id).expect("a loaded project");
    let mut notebook = NotebookDocument::reading(path.clone());
    notebook.open_text(TEXT).expect("a notebook");
    docs.notebooks.insert(id, notebook);
    (docs, id, path)
}

fn notebook(docs: &mut DocumentState, id: ProjectId) -> &mut NotebookDocument {
    docs.notebooks.get_mut(&id).expect("held")
}

fn body(docs: &DocumentState, id: ProjectId) -> Option<&str> {
    docs.notebooks[&id].body.as_deref()
}

/// Text typed since the last read or save.
fn type_text(docs: &mut DocumentState, id: ProjectId, text: &str) {
    let path = docs.notebooks[&id].path.clone();
    notebook(docs, id).body = Some(text.to_string());
    docs.mark_document_dirty(&path);
}

fn file(text: &str) -> NotebookFound {
    let mut notebook = Box::new(NotebookDocument::reading(PathBuf::from("read.snxnbk")));
    let fault = notebook.open_text(text).err();
    NotebookFound::File { notebook, fault }
}

fn no_file() -> NotebookFound {
    NotebookFound::NoFile(NotebookSources::new("design.snxnbk", Vec::new()))
}

fn hash(text: &str) -> ContentHash {
    ContentHash::of(text.as_bytes())
}

#[test]
fn a_read_lands_in_the_notebook_that_waits_for_it() {
    let (mut docs, id, path) = with_notebook();
    docs.begin_notebook_read(id, &path);
    assert_eq!(docs.notebook_being_read(id), Some(path.clone()));

    let landed = docs.land_notebook_read(id, file("= New\n"));

    assert_eq!(landed, NotebookLanded::Shown);
    assert_eq!(body(&docs, id), Some("= New\n"));
    assert_eq!(docs.notebooks[&id].path, path, "its own path");
    assert!(!docs.notebooks[&id].is_unsaved());
    assert_eq!(docs.recovery_check_due, [path], "an earlier run's copy");
}

#[test]
fn a_read_over_text_held_is_two_changes_and_a_first_read_none() {
    let (mut docs, id, path) = with_notebook();
    docs.begin_notebook_read(id, &path);
    let dropped = docs.document_revision(&path);
    assert!(dropped.is_some(), "the text held is gone");
    docs.land_notebook_read(id, file("= New\n"));
    assert_ne!(docs.document_revision(&path), dropped);

    let (mut docs, id, path) = with_notebook();
    docs.notebooks.clear();
    docs.begin_notebook_read(id, &path);
    docs.land_notebook_read(id, file(TEXT));
    assert_eq!(docs.document_revision(&path), None, "an open");
}

/// A template or an import filled the notebook while its file was read.
#[test]
fn a_read_nothing_waits_for_changes_nothing() {
    let (mut docs, id, _) = with_notebook();
    type_text(&mut docs, id, "= Typed\n");
    for found in [
        file("= New\n"),
        no_file(),
        NotebookFound::Unreadable("x".into()),
    ] {
        let landed = docs.land_notebook_read(id, found);
        assert_eq!(landed, NotebookLanded::Dropped);
    }
    assert_eq!(body(&docs, id), Some("= Typed\n"));
    assert_eq!(docs.notebooks[&id].load, NotebookLoad::Open);

    docs.notebooks.clear();
    let landed = docs.land_notebook_read(id, file("= New\n"));
    assert_eq!(landed, NotebookLanded::Dropped, "its project closed");
}

#[test]
fn a_missing_file_leaves_an_empty_notebook_and_a_bad_one_says_why() {
    let (mut docs, id, path) = with_notebook();
    docs.begin_notebook_read(id, &path);
    assert_eq!(
        docs.land_notebook_read(id, no_file()),
        NotebookLanded::Missing
    );
    assert_eq!(docs.notebooks[&id].load, NotebookLoad::Missing);
    assert_eq!(body(&docs, id), None);

    docs.recovery_check_due.clear();
    for found in [
        NotebookFound::Unreadable("denied".into()),
        file(NO_NOTEBOOK),
    ] {
        docs.begin_notebook_read(id, &path);
        let NotebookLanded::Unread(why) = docs.land_notebook_read(id, found) else {
            panic!("it does not open");
        };
        assert_eq!(docs.notebooks[&id].load, NotebookLoad::Failed(why));
        assert_eq!(body(&docs, id), None, "nothing to edit or save");
    }
    assert!(docs.recovery_check_due.is_empty(), "it takes no copy");
}

#[test]
fn a_reload_replaces_the_unsaved_text_it_was_asked_for() {
    let (mut docs, id, path) = with_notebook();
    type_text(&mut docs, id, "= Typed\n");

    let reloaded = docs.reload_notebook(id, Some("= Typed\n"), file("= New\n"));

    assert_eq!(reloaded, NotebookReload::Replaced { path: path.clone() });
    assert_eq!(body(&docs, id), Some("= New\n"));
    assert!(!docs.is_document_dirty(&path));
}

#[test]
fn a_reload_keeps_the_unsaved_text_when_it_cannot_replace_it() {
    let (mut docs, id, path) = with_notebook();
    type_text(&mut docs, id, "= Typed\n");
    let cases = [
        (Some("= Older\n"), file("= New\n"), "edited or saved"),
        (Some("= Typed\n"), no_file(), "no longer on disk"),
        (
            Some("= Typed\n"),
            file(NO_NOTEBOOK),
            "does not open as a notebook",
        ),
        (
            Some("= Typed\n"),
            NotebookFound::Unreadable("denied".into()),
            "denied",
        ),
    ];
    for (asked_over, found, expected) in cases {
        let NotebookReload::Kept { path: at, why } = docs.reload_notebook(id, asked_over, found)
        else {
            panic!("{expected}: the text went");
        };
        assert_eq!(at, path);
        assert!(why.contains(expected), "{why}");
        assert_eq!(body(&docs, id), Some("= Typed\n"), "{expected}");
        assert!(docs.is_document_dirty(&path), "{expected}");
    }

    docs.note_notebook_saving(id);
    let while_saving = docs.reload_notebook(id, Some("= Typed\n"), file("= New\n"));
    assert!(matches!(while_saving, NotebookReload::Kept { .. }));

    docs.notebooks.clear();
    let closed = docs.reload_notebook(id, None, file("= New\n"));
    assert_eq!(closed, NotebookReload::Closed);
}

#[test]
fn a_changed_file_is_read_again_when_saved_and_asked_about_when_not() {
    let (mut docs, id, path) = with_notebook();
    let (known, found) = (hash(TEXT), hash("= Outside\n"));

    let same = docs.notebook_change_found(id, known, None, None, true);
    assert_eq!(same, NotebookChange::Unchanged);
    let clean = docs.notebook_change_found(id, known, Some(found), None, true);
    assert_eq!(clean, NotebookChange::ReadAgain(path.clone()));
    assert_eq!(docs.document_saves.seen_version(&path), None);

    type_text(&mut docs, id, "= Typed\n");
    let no_card = docs.notebook_change_found(id, known, Some(found), None, false);
    assert_eq!(no_card, NotebookChange::Ignored, "a later tick asks");
    assert_eq!(docs.document_saves.seen_version(&path), None);
    let asked = docs.notebook_change_found(id, known, Some(found), None, true);
    let ask = NotebookChange::Ask {
        path: path.clone(),
        found,
    };
    assert_eq!(asked, ask);
    let seen = docs.document_saves.seen_version(&path);
    assert_eq!(seen, Some(Some(found)), "what Overwrite may replace");

    let again = docs.notebook_change_found(id, known, Some(found), Some(found), true);
    assert_eq!(again, NotebookChange::Ignored, "once per change");
}

/// A save, a read or a branch switch owns the file's state, or the file
/// holds what this process wrote itself.
#[test]
fn a_change_found_while_something_else_owns_the_file_is_ignored() {
    type Owns = fn(&mut DocumentState, ProjectId);
    let (known, found) = (hash(TEXT), hash("= Outside\n"));
    let owners: [(&str, Owns); 5] = [
        ("a save", |docs, id| docs.note_notebook_saving(id)),
        ("a read", |docs, id| {
            notebook(docs, id).load = NotebookLoad::Reading;
        }),
        ("a newer save", |docs, id| {
            notebook(docs, id).disk_text = Some("= Saved\n".into());
        }),
        ("a branch switch", |docs, _| {
            docs.branch_switch = Some(PathBuf::from("/w/notebook-reads"));
        }),
        ("a lost save", |docs, id| {
            let path = docs.notebooks[&id].path.clone();
            docs.document_saves.store_write_started(&path);
            let lost = Some(hash("= Outside\n"));
            docs.document_saves.store_write_ended(&path, lost);
        }),
    ];
    for (owner, take) in owners {
        let (mut docs, id, _) = with_notebook();
        take(&mut docs, id);
        let change = docs.notebook_change_found(id, known, Some(found), None, true);
        assert_eq!(change, NotebookChange::Ignored, "{owner}");
    }
}

#[test]
fn a_written_notebook_is_saved_unless_it_was_edited_meanwhile() {
    let now = SystemTime::UNIX_EPOCH;
    for (typed_meanwhile, is_dirty) in [(None, false), (Some("= Later\n"), true)] {
        let (mut docs, id, path) = with_notebook();
        type_text(&mut docs, id, "= Typed\n");
        docs.note_notebook_saving(id);
        if let Some(text) = typed_meanwhile {
            type_text(&mut docs, id, text);
        }

        let end = docs.notebook_save_ended(id, "= Typed\n", Ok(()), now);

        let written = NotebookSaveEnd::Written {
            path: path.clone(),
            fault: None,
        };
        assert_eq!(end, Some(written));
        let doc = &docs.notebooks[&id];
        assert!(!doc.saving);
        assert_eq!(doc.saved_at, Some(now));
        assert_eq!(doc.is_unsaved(), is_dirty);
        assert_eq!(docs.is_document_dirty(&path), is_dirty);
    }
}

#[test]
fn a_failed_save_leaves_the_text_unsaved_with_the_reason() {
    let (mut docs, id, path) = with_notebook();
    type_text(&mut docs, id, "= Typed\n");
    docs.note_notebook_saving(id);

    let result = Err("the disk is full".to_string());
    let end = docs.notebook_save_ended(id, "= Typed\n", result, SystemTime::UNIX_EPOCH);

    let why = "the disk is full".to_string();
    let not_written = NotebookSaveEnd::NotWritten {
        path: path.clone(),
        why: why.clone(),
    };
    assert_eq!(end, Some(not_written));
    let doc = &docs.notebooks[&id];
    assert!(!doc.saving && doc.is_unsaved());
    assert_eq!(doc.save_error, Some(why));
    assert!(docs.is_document_dirty(&path));

    docs.notebooks.clear();
    let closed = docs.notebook_save_ended(id, "", Ok(()), SystemTime::UNIX_EPOCH);
    assert_eq!(closed, None);
}
