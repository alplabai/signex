//! #3174: the block diagram routes past the tab's own buttons each ask the
//! document lease hook (#3076) and leave a held diagram as it is: the
//! window's Undo and Redo, the toast's Undo, Apply in the Re-sync review
//! (the review stays open with its ticks), a Re-sync that lands after a
//! hold began, and a Properties commit (the typed text stays). Driven
//! through `Signex::update` and the handlers its messages reach.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_i18n::{Translatable, ids};

use super::lease_tests::{asked, diagram, diagram_setup, forget_asked, run, send, stacks};
use super::state::{DiagramItem, PropertyField};
use super::{ReviewEvent, TabEvent};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::command::CommandOutcome;
use crate::app::document::{DocumentKey, UndoTarget};
use crate::app::document_lease::tests::{LeaseBook, hold, holder_host};
use crate::app::toast::{ToastMsg, ToastUndo};
use crate::app::{Message, Signex, UiMsg};
use crate::extension::EditKind;
use crate::task_driver::TaskDriver;

/// Alpha and Beta generated to `ProjectA.snxblk` and opened in a tab, with
/// the holder installed, holding nothing yet.
fn generated_and_open(dir: &Path) -> (Signex, PathBuf, Arc<Mutex<LeaseBook>>) {
    write_hierarchy(dir, &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let (host, book) = holder_host();
    let mut app = app_on(dir).with_extensions(host);
    let project = format!("document={}", dir.join("ProjectA.snxprj").display());
    let outcome = run(&mut app, "generate_block_diagram", &[&project]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let file = dir.join("ProjectA.snxblk");
    let task = app.open_block_diagram_file(file.clone());
    TaskDriver::new().settle(&mut app, task).expect("opens");
    assert!(app.open_diagram_view(&file).is_some(), "the tab is open");
    (app, file, book)
}

/// Edit ▸ Undo and Redo of the window (Ctrl+Z, Ctrl+Y) and the toast's
/// Undo ask the hook; a held diagram keeps its steps.
#[test]
fn the_windows_undo_and_redo_and_the_toasts_undo_ask_the_hook() {
    use EditKind::{Redo, Undo};
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, path, book) = diagram_setup(dir.path(), "LeaseWindowUndo");
    assert_eq!(
        app.undo_target(None),
        UndoTarget::Document(DocumentKey::BlockDiagram(path.clone())),
        "fixture: the window's Undo reaches the diagram"
    );
    let before = diagram(&app, &path);
    let id = app.ui_state.toasts.push(
        Translatable::new(ids::BLOCK_DIAGRAM_REVIEW_APPLIED_TOAST).arg("blocks", 1usize),
        ToastUndo::BlockDiagram {
            path: path.clone(),
            steps: 1,
            after: Box::new(before.clone()),
        },
    );
    hold(&book, &path);
    forget_asked(&book);

    app.handle_undo_requested();
    app.handle_redo_requested();
    let _ = app.update(Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(id))));

    assert_eq!(asked(&book, &path), [Undo, Redo, Undo]);
    assert_eq!(diagram(&app, &path), before, "nothing undone or redone");
    assert_eq!(stacks(&app, &path), (1, 1));
}

/// A refused Apply keeps the review open with its ticks, and the diagram
/// and its history as they were.
#[test]
fn a_refused_review_apply_keeps_the_review_open_with_its_ticks() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, book) = generated_and_open(dir.path());
    // Beta's sheet leaves the hierarchy: the Re-sync opens the review.
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch"), ("Gamma", "c.snxsch")]);
    let task = send(&mut app, &file, TabEvent::ResyncPressed);
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let review = (app.open_diagram_view(&file))
        .and_then(|tab| tab.review.clone())
        .expect("the review opened");
    assert!(review.unlink.iter().any(|row| row.checked), "fixture");
    let before = diagram(&app, &file);
    let steps = stacks(&app, &file);
    hold(&book, &file);
    forget_asked(&book);

    // Not settled: the sync check that follows Apply reads the hierarchy.
    let _ = send(&mut app, &file, TabEvent::Review(ReviewEvent::ApplyPressed));

    assert_eq!(asked(&book, &file), [EditKind::Edit]);
    let kept = app
        .open_diagram_view(&file)
        .and_then(|tab| tab.review.clone());
    assert_eq!(kept, Some(review), "open, with its ticks");
    assert_eq!(diagram(&app, &file), before, "nothing unlinked");
    assert_eq!(stacks(&app, &file), steps, "no step");
}

/// A Re-sync asked when it started and held before it lands is not merged.
#[test]
fn a_resync_held_while_it_ran_does_not_land() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, book) = generated_and_open(dir.path());
    let gamma = [
        ("Alpha", "a.snxsch"),
        ("Beta", "b.snxsch"),
        ("Gamma", "c.snxsch"),
    ];
    write_hierarchy(dir.path(), &gamma);
    let before = diagram(&app, &file);
    let steps = stacks(&app, &file);
    let bytes = std::fs::read(&file).expect("the file");

    let task = send(&mut app, &file, TabEvent::ResyncPressed);
    hold(&book, &file);
    forget_asked(&book);
    TaskDriver::new().settle(&mut app, task).expect("settles");

    assert!(
        asked(&book, &file).contains(&EditKind::Edit),
        "asked again when it landed"
    );
    assert_eq!(diagram(&app, &file), before, "Gamma did not come in");
    assert_eq!(stacks(&app, &file), steps, "no step");
    assert_eq!(std::fs::read(&file).expect("the file"), bytes);
}

/// A Properties commit refused by the hold keeps the typed text; once the
/// hold ends the same commit lands and the draft goes.
#[test]
fn a_held_properties_commit_keeps_the_typed_text() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, path, book) = diagram_setup(dir.path(), "LeaseHeldDraft");
    let block = diagram(&app, &path).blocks[0].id;
    let _ = send(
        &mut app,
        &path,
        TabEvent::ItemPicked {
            item: Some(DiagramItem::Block(block)),
            add: false,
        },
    );
    let typed = "Held Name".to_string();
    let field = PropertyField::BlockName;
    let _ = send(&mut app, &path, TabEvent::FieldEdited(field, typed.clone()));
    hold(&book, &path);
    let before = diagram(&app, &path);

    let _ = send(&mut app, &path, TabEvent::FieldCommitted(field));

    assert_eq!(diagram(&app, &path), before, "not renamed");
    let draft = |app: &Signex| {
        (app.open_diagram_view(&path)).and_then(|tab| tab.drafts.get(&field).cloned())
    };
    assert_eq!(draft(&app), Some(typed.clone()), "the typed text stays");

    crate::app::document_lease::tests::release(&book);
    let _ = send(&mut app, &path, TabEvent::FieldCommitted(field));
    let renamed = diagram(&app, &path);
    assert_eq!(
        renamed.block(block).map(|b| b.name.as_str()),
        Some("Held Name")
    );
    assert_eq!(draft(&app), None, "a commit that lands drops its draft");
}
