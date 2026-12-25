//! #3803, what a footprint's project changes besides the gate: the one owner
//! `DocumentState::project_of` gives is the project `list_documents` names,
//! the project whose consent tickets its edits make stale (ADR-0008 D7, D10)
//! and the project its requests' journal lines go to.

use std::path::Path;

use serde_json::json;
use signex_commands::admission::RuleId;
use signex_types::project::LibraryEntryKind;

use super::admission_journal::fixture;
use super::footprint_gate::{
    library_footprint, move_pad_one, other_project, pad_one, pads_footprint, pads_footprint_at,
};
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::agent::ApprovalAnswer;
use crate::app::agent::journal::tests_support::sink_read;
use crate::app::agent::journal::{AccessEntry, Journal, Report};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::footprint_fixture_tests::send;
use crate::app::project_entry_disk::remove_entries;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::keymap::permission::AgentPermissionMode as Mode;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage};
use crate::library::server_gate_tests::mount_local_library;

/// The `refused` lines of the access journal in the project folder `dir`.
fn refused_lines(dir: &Path) -> Vec<AccessEntry> {
    let file = dir.join(".signex").join(Journal::Access.file_name());
    let report: Option<Report<AccessEntry>> = file.exists().then(|| sink_read(&file).unwrap());
    (report.map(|r| r.entries).unwrap_or_default().into_iter())
        .filter(|entry| entry.event == "refused")
        .collect()
}

/// The person moves pad 1 of the footprint at `path` by (0, 1) mm with the
/// editor's Move Selection By dialog.
fn person_moves_pad_one(app: &mut Signex, path: &Path) {
    let editor = app.document_state.footprint_editors.get_mut(path);
    let editor = editor.expect("the footprint is open");
    editor.gui.state.selected_pad = Some(0);
    for msg in [
        FootprintEditorMsg::MoveByOpen,
        FootprintEditorMsg::MoveBySetX("0".into()),
        FootprintEditorMsg::MoveBySetY("1".into()),
        FootprintEditorMsg::MoveByConfirm,
    ] {
        send(app, path, msg);
    }
}

#[test]
fn list_documents_names_the_project_of_a_project_local_footprint() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);

    let reply = f.ask("list_documents", json!({}));

    let documents = reply["data"]["documents"].as_array().cloned();
    let documents = documents.unwrap_or_else(|| panic!("a listing: {reply}"));
    let named = path.display().to_string();
    let listed = documents.into_iter().find(|doc| doc["path"] == named);
    let listed = listed.unwrap_or_else(|| panic!("the footprint is listed: {reply}"));
    assert_eq!(listed["project"]["name"], "P", "{listed}");
}

/// D7, D10: a project-local footprint is one of its project's documents, so
/// the person's edit to it while an agent's request waits makes the
/// request's ticket stale.
#[test]
fn an_edit_to_a_project_local_footprint_makes_its_projects_ticket_stale() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);
    f.app.agent.permission.project_modes.clear();
    let sheet = f.dir.path().join("b.snxsch").display().to_string();
    let args = json!({"document": sheet, "at": [5, 0], "color": "#336699"});
    let (reply, mut answer) = AgentReply::channel();
    let input = Input::Line(line(&f.app, "color_net", args));
    let call = AgentCall {
        pid: Some(4334),
        input,
        reply,
    };
    let _task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    let ticket = *(f.app.agent.permission.pending.keys().next()).expect("a request waits");
    person_moves_pad_one(&mut f.app, &path);
    assert_eq!(pad_one(&f.app, &path), (0.0, 1.0), "the person's edit");

    let answered = AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    };
    let _task = f.app.update(Message::Agent(answered));

    let reply = answer.try_recv().expect("sent").expect("answered");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(RuleId::ConsentStale.name()), "{reply}");
}

/// A request on a project-local footprint that the project's mode refuses
/// is an access event of that project only, not of every open project.
#[test]
fn a_refused_request_on_a_projects_footprint_is_journaled_to_that_project_only() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);
    let elsewhere = tempfile::tempdir().expect("temp dir");
    other_project(&mut f, elsewhere.path(), Vec::new());
    let project = f.dir.path().join("P.snxprj");
    (f.app.agent.permission.project_modes).insert(project, Mode::Plan);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(!refused_lines(f.dir.path()).is_empty(), "P's line");
    let other = refused_lines(elsewhere.path());
    assert!(other.is_empty(), "{other:?}");
}

/// Hakan on #3831: a footprint in an open library no open project lists as
/// project-local belongs to no project, though the project's folder holds
/// it. The socket's listing leaves it out, as every document of no project.
#[test]
fn a_footprint_of_an_open_library_no_project_lists_has_no_project() {
    let mut f = fixture();
    mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let path = pads_footprint(&mut f);

    let reply = f.ask("list_documents", json!({}));

    let documents = reply["data"]["documents"].as_array().cloned();
    let documents = documents.unwrap_or_else(|| panic!("a listing: {reply}"));
    let named = path.display().to_string();
    assert!(!documents.iter().any(|doc| doc["path"] == named), "{reply}");
    assert!(f.app.document_state.project_of(&path).is_none());
}

/// A headless run (the CLI) passes through no `update`, so it reads the open
/// libraries as they are when it starts: the library opened after the last
/// update still takes the footprint out of the project.
#[test]
fn the_cli_lists_a_footprint_of_an_open_library_no_project_lists_with_no_project() {
    let mut f = fixture();
    let path = pads_footprint(&mut f);
    mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let list = AppCommandId::new("list_documents").expect("a valid id");
    let app = &mut f.app;

    let (outcome, _) = app.run_headless_command_in_test(&list, CommandArgs::none());

    let CommandOutcome::Answered(listed) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    let named = path.display().to_string();
    let documents = listed["documents"].as_array().cloned().unwrap_or_default();
    let entry = documents.iter().find(|doc| doc["path"] == named);
    let entry = entry.unwrap_or_else(|| panic!("the footprint is listed: {listed}"));
    assert!(entry["project"].is_null(), "{entry}");
}

/// A message that closes a library leaves the open libraries handed over
/// when its update returns: after Close Library, the footprint the closed
/// library held is loose in P's folder, so P's. This pins that the copy is
/// fresh after `update`, not that it is refreshed before the end-of-update
/// revision tracker; that order is not pinned (#3831).
#[test]
fn closing_a_library_gives_its_footprint_the_owner_of_its_folder_in_that_update() {
    let mut f = fixture();
    let root = mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let path = pads_footprint(&mut f);
    // The fixture mounted it outside any update: hand it over as one would.
    f.app.sync_open_library_files();
    assert!(f.app.document_state.project_of(&path).is_none());

    let close = LibraryMessage::CloseLibrary(root.clone());
    // The close is synchronous: no write runs, so its task carries nothing.
    let _closed = f.app.update(Message::Library(close));

    assert!(f.app.library.library_at(&root).is_none(), "closed");
    let owner = f.app.document_state.project_of(&path);
    assert_eq!(owner.map(|p| p.data.name.as_str()), Some("P"));
}

/// Its refused request names no project, so its access line goes to every
/// open project, as any request's that names no project.
#[test]
fn a_refused_request_on_a_footprint_of_no_project_is_journaled_as_naming_none() {
    let mut f = fixture();
    mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let path = pads_footprint(&mut f);
    let elsewhere = tempfile::tempdir().expect("temp dir");
    other_project(&mut f, elsewhere.path(), Vec::new());

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(!refused_lines(f.dir.path()).is_empty(), "P's line");
    assert!(!refused_lines(elsewhere.path()).is_empty(), "Q's line");
}

/// With one open project's folder inside another's, a loose footprint in the
/// inner folder is the inner project's.
#[test]
fn a_loose_footprint_in_a_nested_project_folder_is_the_inner_projects() {
    let mut f = fixture();
    let inner_dir = f.dir.path().join("sub");
    let inner = other_project(&mut f, &inner_dir, Vec::new());
    (f.app.agent.permission.project_modes).insert(inner_dir.join("Q.snxprj"), Mode::FullAuto);
    let path = pads_footprint_at(&mut f, inner_dir.join("f.snxfpt"));

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "answered", "{reply}");
    let owner = f.app.document_state.project_of(&path).map(|p| p.id);
    assert_eq!(owner, Some(inner));
}

/// Whether the document at `path` counts in the revisions of the project
/// whose file is `project`.
fn counts_in(app: &Signex, project: &Path, path: &Path) -> bool {
    let revisions = app.document_state.footprint_revisions(Some(project));
    revisions.iter().any(|(doc, _)| doc == path)
}

/// Review of #3831: a footprint that loses its project while that project
/// stays open (Q opens in P's folder) leaves P's revisions on its next
/// change, as if Q had been open first. Only a closed project keeps it.
#[test]
fn a_footprint_that_loses_its_open_project_leaves_that_projects_revisions() {
    let mut f = fixture();
    let path = pads_footprint(&mut f);
    let p = f.app.document_state.projects[0].path.clone();
    person_moves_pad_one(&mut f.app, &path);
    assert!(counts_in(&f.app, &p, &path), "P's while P alone owns it");
    let dir = f.dir.path().to_path_buf();
    other_project(&mut f, &dir, Vec::new());

    person_moves_pad_one(&mut f.app, &path);

    assert!(f.app.document_state.project_of(&path).is_none());
    assert!(!counts_in(&f.app, &p, &path), "still in P's revisions");
}

/// Review of #3831: the rule above is for footprints only. A sheet its open
/// project stops listing (Remove from Project, its tab still open) stays in
/// that project's revisions, as on trunk, so each later edit of it still
/// makes the project's tickets stale.
#[test]
fn a_sheet_its_open_project_stops_listing_stays_in_that_projects_revisions() {
    let mut f = fixture();
    let dir = f.dir.path().to_path_buf();
    let sheet = dir.join("b.snxsch");
    let p = f.app.document_state.projects[0].path.clone();
    f.app.document_state.mark_document_dirty(&sheet);
    assert!(counts_in(&f.app, &p, &sheet), "P's while P lists it");
    let project = &mut f.app.document_state.projects[0];
    let fold = project.case_fold;
    let removed = remove_entries(&mut project.data, &dir, &sheet, fold);
    assert!(removed, "P lists it no more");
    assert!(f.app.document_state.project_of(&sheet).is_none());

    f.app.document_state.mark_document_dirty(&sheet);

    let kept = counts_in(&f.app, &p, &sheet);
    assert!(kept, "left P's revisions, P still open");
}
