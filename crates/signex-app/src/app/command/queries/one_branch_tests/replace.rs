//! Replace over the project changes only matches found in the state the
//! project is in now (#4445). The person looked at a list; when a branch
//! switch or a reload came since, nothing is replaced and the search runs
//! again.

use std::time::Duration;

use iced::Task;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use super::{CLOSED, OPEN, PROJECT, Scene, brought_by, write_sheet};
use crate::app::Message;
use crate::diagnostics::newest_entry_id;
use crate::find_replace::{FindReplaceMsg, FindScope};

const FOUND: &str = "SIG";
const PUT: &str = "NEW";

/// A sheet with the net label `FOUND`, the same on both branches, and one
/// that only this branch has.
fn page(id: u128, own: &str) -> SchematicSheet {
    let label = |uuid: u128, text: &str, x: f64| Label {
        uuid: Uuid::from_u128(uuid),
        ..Label::new(text, Point::new(x, 0.0), LabelType::Global)
    };
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        labels: vec![label(id + 1, FOUND, 0.0), label(id + 2, own, 40.0)],
        ..SchematicSheet::default()
    }
}

fn open_page(own: &str) -> SchematicSheet {
    page(0xa4445, own)
}

fn closed_page(own: &str) -> SchematicSheet {
    page(0xb4445, own)
}

/// The project with both sheets, one of them open and in view, after a
/// project search for `FOUND`.
fn searched_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, open_page("BEFORE"));
    write_sheet(dir.path(), CLOSED, closed_page("BEFORE"));
    let mut scene = Scene::of(dir, &[OPEN, CLOSED], open_page("BEFORE"));
    let docs = &mut scene.app.document_state;
    docs.active_project = Some(docs.projects[0].id);
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    for message in [
        FindReplaceMsg::ScopeChanged(FindScope::Project),
        FindReplaceMsg::ReplacementChanged(PUT.into()),
        FindReplaceMsg::QueryChanged(FOUND.into()),
    ] {
        let search = send(&mut scene, message);
        scene.settle(search);
    }
    assert_eq!(found(&scene), 2, "one match on each sheet");
    scene
}

fn send(scene: &mut Scene, message: FindReplaceMsg) -> Task<Message> {
    scene.app.update(Message::FindReplaceMsg(message))
}

fn found(scene: &Scene) -> usize {
    scene.app.ui_state.find_replace.matches.len()
}

/// The labels in memory that were replaced. A closed sheet Replace changes
/// is loaded.
fn replaced(scene: &Scene) -> usize {
    let engines = scene.app.document_state.engines.values();
    let labels = engines.flat_map(|engine| &engine.document().labels);
    labels.filter(|label| label.text == PUT).count()
}

/// The switch landed and both sheets are of the other branch on disk. The
/// task holds the reload of the open one.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, open_page("AFTER"));
    write_sheet(&scene.folder, CLOSED, closed_page("AFTER"));
    scene.land_switch(&[OPEN, CLOSED])
}

/// The checkout changed the closed sheet only: no reload runs.
fn land_closed_switch(scene: &mut Scene) -> Task<Message> {
    write_sheet(&scene.folder, CLOSED, closed_page("AFTER"));
    scene.land_switch(&[CLOSED])
}

fn replace_all(scene: &mut Scene) {
    let task = send(scene, FindReplaceMsg::ReplaceAll);
    scene.settle(task);
}

fn assert_refused(scene: &Scene, mark: Option<u64>, document: &str) {
    assert_eq!(replaced(scene), 0, "a match was replaced");
    assert!(scene.has_said_nothing_was_changed(mark, document));
    let find = &scene.app.ui_state.find_replace;
    assert!(!find.is_busy(), "the search did not run again");
}

/// With no time to wait, a Replace that waited would be refused.
#[test]
fn with_no_switch_replace_changes_both_sheets() {
    let mut scene = searched_scene();
    scene.app.agent.read_wait = Duration::ZERO;

    replace_all(&mut scene);

    assert_eq!(replaced(&scene), 2);
}

#[test]
fn matches_found_before_a_switch_are_not_replaced_and_are_searched_again() {
    for has_reload in [true, false] {
        let mut scene = searched_scene();
        let (reloads, document) = if has_reload {
            (switch(&mut scene), OPEN)
        } else {
            scene.begin_switch();
            (land_closed_switch(&mut scene), PROJECT)
        };
        scene.settle(reloads);
        let mark = newest_entry_id();

        replace_all(&mut scene);

        assert_refused(&scene, mark, document);
        assert_eq!(found(&scene), 2);
        // The person sees the new list and asks again.
        replace_all(&mut scene);
        assert_eq!(replaced(&scene), 2);
    }
}

#[test]
fn matches_are_not_replaced_while_the_open_sheet_is_read_again() {
    let mut scene = searched_scene();
    let reloads = switch(&mut scene);
    let mark = newest_entry_id();

    replace_all(&mut scene);

    assert_refused(&scene, mark, OPEN);
    // The list the refusal made is of two branches and does not count either.
    scene.settle(reloads);
    let mark = newest_entry_id();
    replace_all(&mut scene);
    assert_refused(&scene, mark, PROJECT);
}

#[test]
fn matches_beside_a_sheet_left_behind_are_not_replaced() {
    let mut scene = searched_scene();
    let reloads = switch(&mut scene);
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);
    let mark = newest_entry_id();

    replace_all(&mut scene);

    assert_refused(&scene, mark, OPEN);
}

#[test]
fn a_replace_whose_project_changed_while_it_read_replaces_nothing_and_says_why() {
    let mut scene = searched_scene();
    let work = send(&mut scene, FindReplaceMsg::ReplaceAll);
    let read = brought_by(work);
    let reloads = switch(&mut scene);
    let mark = newest_entry_id();

    let left = scene.report(read);
    scene.settle(left);

    assert_refused(&scene, mark, OPEN);
    scene.settle(reloads);
    assert_eq!(replaced(&scene), 0);
}

/// The checkout holds what it read. Dropped, it would leave Replace waiting
/// for it.
#[test]
fn a_replace_whose_read_lands_during_a_checkout_ends_and_says_why() {
    let mut scene = searched_scene();
    let work = send(&mut scene, FindReplaceMsg::ReplaceAll);
    scene.begin_switch();
    let mark = newest_entry_id();

    let left = scene.step(work);
    let landed = land_closed_switch(&mut scene);
    scene.settle(landed);
    scene.settle(left);

    assert_refused(&scene, mark, PROJECT);
}

#[test]
fn a_search_that_lands_during_a_checkout_ends_after_it() {
    let mut scene = searched_scene();
    let search = send(&mut scene, FindReplaceMsg::QueryChanged(FOUND.into()));
    scene.begin_switch();

    let left = scene.step(search);
    let landed = land_closed_switch(&mut scene);
    scene.settle(landed);
    scene.settle(left);

    assert!(!scene.app.ui_state.find_replace.is_busy());
    assert_eq!(found(&scene), 2);
}
