//! A sheet of no open project (write-ledger.md, B7 and shared piece S3): its
//! folder is bound while a person has it open, its saves go through the
//! document store, and a folder that cannot be bound refuses them with Save
//! As on the card (#4025).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_io::{BindOutcome, BindRefusal, StoreKey};

use super::save_port_tests::{Scene, ctrl_s, edit, encoded, open_sheet, scene, with_tab};
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::folder_key;
use crate::app::state::NoticeAction;
use crate::app::{Message, Signex};

/// The scene with a second sheet, in a folder of no project, in the tab in
/// view.
struct Loose {
    scene: Scene,
    folder: tempfile::TempDir,
    sheet: PathBuf,
}

fn loose_scene() -> Loose {
    let mut scene = scene();
    let folder = tempfile::tempdir().expect("a temp folder");
    let sheet = folder.path().join("loose.snxsch");
    open_sheet(&mut scene.app, &sheet);
    with_tab(&mut scene.app, &sheet);
    Loose {
        scene,
        folder,
        sheet,
    }
}

fn bound_loose(app: &Signex) -> Vec<StoreKey> {
    let admission = &app.document_state.admission;
    (admission.loose_folders())
        .filter(|folder| !admission.is_loose_bind_running(folder))
        .filter(|folder| admission.loose_refusal(folder).is_none())
        .cloned()
        .collect()
}

/// An update that does nothing itself: what follows the open documents runs.
fn tick(app: &mut Signex) {
    let task = app.update(Message::noop());
    settle(app, task);
}

/// Ctrl+S, the bind it asks for answered by a store that refuses `folder`.
pub(super) fn refused_save(app: &mut Signex, folder: &Path) {
    let _unrun: Task<Message> = ctrl_s(app);
    let folder = folder_key(folder).expect("a key");
    let refused = BindCompletion::for_tests(
        BindHolder::Loose,
        folder.clone(),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let task = app.handle_loose_folder_bound(folder, Ok(refused));
    settle(app, task);
}

/// Ctrl+S on a loose sheet binds its folder, waits for the bind, and writes
/// through the store.
#[test]
fn a_loose_sheets_save_binds_its_folder_and_writes_through_the_store() {
    let mut l = loose_scene();
    edit(&mut l.scene.app, &l.sheet, 1);
    let edited = encoded(&l.scene.app, &l.sheet);
    let task = ctrl_s(&mut l.scene.app);
    assert_eq!(l.scene.writes(), 0, "it waits for the bind");
    settle(&mut l.scene.app, task);

    assert_eq!(l.scene.writes(), 1, "the store wrote it");
    assert_eq!(std::fs::read(&l.sheet).expect("the sheet"), edited);
    assert!(!l.scene.app.document_state.is_document_dirty(&l.sheet));
    let folder = folder_key(l.folder.path()).expect("a key");
    assert_eq!(bound_loose(&l.scene.app), [folder]);
}

/// The folder's bind is released once its last open sheet closes, and not
/// before.
#[test]
fn a_loose_folder_is_released_with_its_last_sheet() {
    let mut l = loose_scene();
    let second = l.folder.path().join("second.snxsch");
    open_sheet(&mut l.scene.app, &second);
    with_tab(&mut l.scene.app, &second);
    tick(&mut l.scene.app);
    assert_eq!(bound_loose(&l.scene.app).len(), 1, "one bind per folder");

    let close = |app: &mut Signex, path: &Path| {
        app.document_state.tabs.retain(|tab| tab.path != path);
        app.document_state.active_tab = 0;
        app.document_state.engines.remove(path);
        tick(app);
    };
    close(&mut l.scene.app, &second);
    assert_eq!(bound_loose(&l.scene.app).len(), 1, "one sheet still open");
    close(&mut l.scene.app, &l.sheet);
    assert_eq!(
        l.scene.app.document_state.admission.loose_folders().count(),
        0
    );
}

/// A folder the store refuses: nothing is written, the edits are kept, and
/// the card says why and offers Save As for that sheet.
#[test]
fn a_refused_loose_folder_refuses_the_save_and_offers_save_as() {
    let mut l = loose_scene();
    edit(&mut l.scene.app, &l.sheet, 1);
    let before = std::fs::read(&l.sheet).expect("the sheet");
    refused_save(&mut l.scene.app, l.folder.path());

    assert_eq!(l.scene.writes(), 0);
    assert_eq!(std::fs::read(&l.sheet).expect("the sheet"), before);
    assert!(l.scene.app.document_state.is_document_dirty(&l.sheet));
    let notice = l.scene.app.document_view.error_notice.as_ref();
    let card = notice.expect("a card");
    let system = card.system.as_ref().expect("the reason").to_string();
    let why = BindRefusal::NoStableIdentity.to_string();
    assert!(system.contains(&why), "{system}");
    let offer = NoticeAction::SaveAs {
        path: l.sheet.clone(),
    };
    assert_eq!(card.action, Some(offer));
}

/// A refused folder is not asked for again by itself; once the person gave
/// access, their next Ctrl+S asks and lands.
#[test]
fn a_save_after_a_refused_folder_became_writable_lands() {
    let mut l = loose_scene();
    edit(&mut l.scene.app, &l.sheet, 1);
    refused_save(&mut l.scene.app, l.folder.path());
    let folder = folder_key(l.folder.path()).expect("a key");
    tick(&mut l.scene.app);
    let admission = &l.scene.app.document_state.admission;
    assert!(admission.is_loose_refused(&folder), "not asked at a tick");
    l.scene.app.document_view.error_notice = None;

    let edited = encoded(&l.scene.app, &l.sheet);
    let task = ctrl_s(&mut l.scene.app);
    settle(&mut l.scene.app, task);
    assert_eq!(l.scene.writes(), 1, "the store wrote it");
    assert_eq!(std::fs::read(&l.sheet).expect("the sheet"), edited);
    assert!(!l.scene.app.document_state.is_document_dirty(&l.sheet));
    assert_eq!(l.scene.app.document_view.error_notice, None);
}

/// A bind that could not even be issued ends the save that waits for it: its
/// card says so, and it does not wait for an answer that never comes.
#[test]
fn a_save_whose_bind_is_not_issued_is_refused_at_once() {
    let mut l = loose_scene();
    edit(&mut l.scene.app, &l.sheet, 1);
    let not_a_member = signex_io::ActorId::opaque("not-a-member").expect("an id");
    l.scene.app.configured_person = not_a_member;
    let task = ctrl_s(&mut l.scene.app);
    settle(&mut l.scene.app, task);

    assert_eq!(l.scene.writes(), 0);
    let state = &l.scene.app.document_state;
    assert!(!state.document_saves.waits_for_bind(&l.sheet));
    assert!(state.is_document_dirty(&l.sheet));
    assert!(l.scene.app.document_view.error_notice.is_some(), "said");
}

/// An agent's save of a loose sheet is refused, writes nothing and binds
/// nothing, also while the person's bind of that folder stands.
#[test]
fn an_agents_save_of_a_loose_sheet_is_refused() {
    let mut l = loose_scene();
    tick(&mut l.scene.app);
    edit(&mut l.scene.app, &l.sheet, 1);
    let before = std::fs::read(&l.sheet).expect("the sheet");
    let (agent, sheet) = (crate::app::agent::Origin::agent(None), l.sheet.clone());
    let refused = (l.scene.app)
        .with_origin(agent, |app| app.begin_document_path_save(&sheet))
        .expect_err("refused");

    assert!(refused.to_string().contains("no open project"), "{refused}");
    assert_eq!(l.scene.writes(), 0);
    assert_eq!(std::fs::read(&l.sheet).expect("the sheet"), before);
}

/// A loose sheet an agent opened behind the person's tab binds nothing until
/// the person shows it.
#[test]
fn a_loose_sheet_behind_the_persons_tab_is_not_bound() {
    let mut l = loose_scene();
    let project_sheet = l.scene.sheet.clone();
    with_tab(&mut l.scene.app, &project_sheet);
    tick(&mut l.scene.app);
    assert_eq!(
        l.scene.app.document_state.admission.loose_folders().count(),
        0
    );

    l.scene.app.document_state.active_tab = 0;
    tick(&mut l.scene.app);
    assert_eq!(bound_loose(&l.scene.app).len(), 1);
}
