//! A save into a folder that is not bound for writing, and the ways out of
//! it (#4025, write-ledger.md, shared pieces S2 and S3): the refusal names
//! the reason and offers a copy, and the copy holds the unsaved edits.

use signex_io::{BindOutcome, BindRefusal};

use super::save_port_tests::{Scene, ctrl_s, edit, encoded, scene, unbound_scene};
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::state::NoticeAction;
use crate::app::{Message, SaveProjectAsMsg};

/// The scene whose project folder's bind the store refused.
pub(super) fn refused_scene() -> Scene {
    let mut s = unbound_scene();
    let root = folder_key(s.dir.path()).expect("a key");
    let refused = BindCompletion::for_tests(
        BindHolder::Project(s.project),
        root,
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = s.app.handle_root_bound(s.project, Ok(refused));
    settle(&mut s.app, task);
    s
}

/// The card of a refused save says why the folder was not bound and offers
/// Save Project As for that project.
#[test]
fn an_unbound_projects_card_says_why_and_offers_the_copy() {
    let mut s = refused_scene();
    edit(&mut s.app, &s.sheet, 1);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let system = card.system.as_ref().expect("the reason").to_string();
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(system.contains(&why), "{system}");
    let offer = NoticeAction::SaveProjectAs { project: s.project };
    assert_eq!(card.action, Some(offer));
}

/// With another project bound, the unbound project's sheet is still refused
/// as unbound, with its way out, and never reaches the store.
#[test]
fn an_unbound_project_beside_a_bound_one_keeps_its_way_out() {
    let mut s = refused_scene();
    let other = tempfile::tempdir().expect("a temp folder");
    crate::app::agent::journal::tests_support::another_bound_project(
        &mut s.app,
        &other.path().join("Other.snxprj"),
    );
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(s.writes(), 0, "never handed to the store");
    assert_eq!(s.on_disk(), before);
    let card = s.app.document_view.error_notice.as_ref().expect("a card");
    let offer = NoticeAction::SaveProjectAs { project: s.project };
    assert_eq!(card.action, Some(offer));
}

/// An agent's `save_document` in an unbound project folder answers the
/// typed refusal with its reason and writes nothing.
#[test]
fn an_agents_save_in_an_unbound_project_is_refused_with_the_reason() {
    let mut s = refused_scene();
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let sheet = s.sheet.clone();
    let agent = crate::app::agent::Origin::agent(None);
    let refused = s
        .app
        .with_origin(agent, |app| app.begin_document_path_save(&sheet))
        .expect_err("refused");

    let refusal = super::UnboundSave::find(&refused).expect("the typed refusal");
    assert_eq!(refusal.reason, Some(BindRefusal::NoStableIdentity));
    assert_eq!(s.on_disk(), before);
    assert!(s.is_dirty(), "the edits are kept");
}

/// The way out, end to end: Save Project As from the unbound project writes
/// the unsaved edit into the picked folder and opens the copy, which is
/// bound and saves; the original keeps its file and its unsaved edit.
#[test]
fn save_project_as_works_from_an_unbound_project_with_unsaved_edits() {
    let mut s = refused_scene();
    edit(&mut s.app, &s.sheet, 1);
    let before = s.on_disk();
    let edited = encoded(&s.app, &s.sheet);
    let local = tempfile::tempdir().expect("a local folder");
    let requested = SaveProjectAsMsg::Requested {
        project: Some(s.project),
    };
    let at = SaveProjectAsMsg::LocationEdited(local.path().display().to_string());
    for msg in [requested, at, SaveProjectAsMsg::SubmitRequested] {
        let task = s.app.update(Message::from(msg));
        settle(&mut s.app, task);
    }

    let copy = local.path().join("ProjectA copy");
    let written = std::fs::read(copy.join("a.snxsch")).expect("the copied sheet");
    assert_eq!(written, edited, "the unsaved edit is in the copy");
    assert_eq!(s.writes(), 2, "the sheet and the project, by the store");
    assert_eq!(s.on_disk(), before, "the original file is untouched");
    assert!(s.is_dirty(), "the original stays unsaved");
    let projects = &s.app.document_state.projects;
    let opened = (projects.iter().find(|p| p.dir() == copy)).expect("the copy is open");
    let root = s.app.document_state.admission.project_root(opened.id);
    assert_eq!(root, folder_key(&copy).as_ref(), "the copy is bound");
}

/// A bound project's save is not refused: the reason of an earlier refused
/// bind goes when its folder is bound.
#[test]
fn a_bound_projects_save_is_not_refused() {
    let mut s = scene();
    edit(&mut s.app, &s.sheet, 1);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);
    assert_eq!(s.writes(), 1);
    assert!(s.app.document_view.error_notice.is_none());
}
