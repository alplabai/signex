//! #3803: the socket's document gate admits a footprint of an open project,
//! one in a library that project alone lists as project-local or a loose
//! `.snxfpt` its folder holds. A shared or global library, one listed by
//! more than one open project, or an open library its project does not list
//! is refused with its reason and a Messages line. The project's lease and
//! fence cover a project-local library's writes (ADR-0008 D11).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_library::FootprintFile;
use signex_types::document_id::DocumentId;
use signex_types::project::{LibraryEntry, LibraryEntryKind};

use super::admission_journal::{Fixture, fixture};
use super::owed_sketch::{messages_hold, point_on_disk, restore_ceiling};
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::footprint_fixture_tests::{editor, one_point_footprint, open_in, point_at, save};
use crate::app::{FootprintContent, FootprintDocument, Message, Signex};
use crate::keymap::permission::AgentPermissionMode;
use crate::library::server_gate_tests::mount_local_library;
use crate::task_driver::TaskDriver;

/// The library `lib/lib.snxlib` in `dir`, as project `P` lists it.
fn library_entry(dir: &Path, kind: LibraryEntryKind) -> LibraryEntry {
    let path = match kind {
        LibraryEntryKind::ProjectLocal => PathBuf::from("lib/lib.snxlib"),
        LibraryEntryKind::Shared | LibraryEntryKind::Global => dir.join("lib/lib.snxlib"),
    };
    LibraryEntry {
        path,
        kind,
        library_id: None,
        unknown: Default::default(),
    }
}

/// Project `P` lists its library as `kind`, and its footprint is open
/// ([`pads_footprint`]).
fn library_footprint(f: &mut Fixture, kind: LibraryEntryKind) -> PathBuf {
    let entry = library_entry(f.dir.path(), kind);
    f.app.document_state.projects[0].data.libraries.push(entry);
    pads_footprint(f)
}

/// The footprint `lib/footprints/f.snxfpt`, with pads 1 and 2 at (0, 0) and
/// (4, 0), open in a tab behind the person's sheet. The agent may edit
/// unasked.
fn pads_footprint(f: &mut Fixture) -> PathBuf {
    let dir = f.dir.path();
    let path = dir.join("lib/footprints/f.snxfpt");
    let file = FootprintFile::from_footprint(signex_library::Footprint::empty("F"));
    let mut editor = FootprintDocument::new(path.clone(), file);
    for (x, y) in [(0.0, 0.0), (4.0, 0.0)] {
        editor.gui.state.add_pad_at(&mut editor.draft.content, x, y);
    }
    editor.with_parts(|_, content, primitive| {
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.set_dirty(false);
    editor.draft.history.undo_steps_mut().clear();
    let docs = &mut f.app.document_state;
    docs.footprint_editors.insert(path.clone(), editor);
    docs.tabs.push(crate::app::TabInfo {
        title: "f".into(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::FootprintEditor(path.clone()),
    });
    full_auto(&mut f.app, dir);
    path
}

fn full_auto(app: &mut Signex, dir: &Path) {
    let project = dir.join("P.snxprj");
    (app.agent.permission.project_modes).insert(project, AgentPermissionMode::FullAuto);
}

/// Pad 1 by (1, 0) mm on the footprint at `path`, over the socket.
fn move_pad_one(f: &mut Fixture, path: &Path) -> Value {
    let args = json!({"document": path.display().to_string(), "pad_numbers": "1", "by": "1,0"});
    f.ask("footprint_move_pads", args)
}

fn pad_one(app: &Signex, path: &Path) -> (f64, f64) {
    editor(app, path).draft.content.pads[0].position_mm
}

#[test]
fn a_socket_agent_moves_pads_on_a_footprint_of_a_project_local_library() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(pad_one(&f.app, &path), (1.0, 0.0));
    let decisions = f.decisions();
    assert!(
        (decisions.iter())
            .any(|(command, verdict, _)| command == "footprint_move_pads" && verdict == "allow"),
        "{decisions:?}"
    );
}

#[test]
fn a_footprint_of_a_shared_library_is_refused_with_its_reason() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::Shared);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    let library = f.dir.path().join("lib").join("lib.snxlib");
    assert!(reason.contains("shared or global library"), "{reply}");
    assert!(reason.contains(&library.display().to_string()), "{reply}");
    assert_eq!(pad_one(&f.app, &path), (0.0, 0.0));
    assert!(
        messages_hold(mark, &["footprint_move_pads", "shared or global library"]),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
}

#[test]
fn a_footprint_of_a_library_two_open_projects_list_is_refused_with_its_reason() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);
    let docs = &mut f.app.document_state;
    let mut other = docs.projects[0].clone();
    other.id = docs.mint_project_id();
    other.path = f.dir.path().join("Q.snxprj");
    other.data.name = "Q".into();
    other.data.document_id = Some(DocumentId::new());
    other.data.sheets.clear();
    other.data.schematic_root = None;
    docs.projects.push(other);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("more than one open project"), "{reply}");
    assert_eq!(pad_one(&f.app, &path), (0.0, 0.0));
    let said = ["footprint_move_pads", "more than one open project"];
    assert!(messages_hold(mark, &said));
}

/// A library open in the app that no open project lists, in the project's
/// folder: the footprint's save would write and commit through it, so the
/// footprint is not loose and is refused.
#[test]
fn a_footprint_of_an_open_library_its_project_does_not_list_is_refused() {
    let mut f = fixture();
    mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let path = pads_footprint(&mut f);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("no open project lists"), "{reply}");
    assert_eq!(pad_one(&f.app, &path), (0.0, 0.0));
}

/// Control: the same open library, listed project-local by the project.
#[test]
fn a_footprint_of_an_open_library_its_project_lists_as_its_own_is_admitted() {
    let mut f = fixture();
    mount_local_library(&mut f.app.library, f.dir.path(), "lib");
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(pad_one(&f.app, &path), (1.0, 0.0));
}

/// Not in this slice: a sheet in the project's folder that the project does
/// not list stays out of the agent's reach, as before.
#[test]
fn an_unlisted_sheet_in_the_projects_folder_is_still_refused() {
    let mut f = fixture();
    let loose = f.dir.path().join("loose.snxsch");
    super::fixture::add_sheet_with(&mut f.app, &loose, super::sheet(102));
    full_auto(&mut f.app, f.dir.path());

    let document = loose.display().to_string();
    let reply = f.ask("read_document", json!({ "document": document }));

    assert_eq!(reply["status"], "refused", "{reply}");
}

/// SS-0b exit check (1) over the socket: an agent's sketch move on a loose
/// footprint in the project's folder applies at once and owes its solve;
/// the ceiling goes before the solve lands, so the move is taken back, the
/// holder is told with the rule id, and a save writes nothing of it.
#[test]
fn a_socket_agents_footprint_edit_is_taken_back_when_the_ceiling_drops() {
    let mut f = fixture();
    let (footprint, point) = one_point_footprint("F");
    let path = f.dir.path().join("f.snxfpt");
    let text = FootprintFile::from_footprint(footprint).to_toml_string();
    std::fs::write(&path, text.expect("encode")).expect("write");
    open_in(&mut f.app, &path);
    full_auto(&mut f.app, f.dir.path());
    let args = json!({"document": path.display().to_string(),
        "entity": point.0.to_string(), "by": "1,0"});
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4331),
        input: Input::Line(line(&f.app, "footprint_sketch_move", args)),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    let applied = point_at(editor(&f.app, &path), point);
    assert_eq!(applied, (1.0, 0.0), "applied");
    f.app.document_state.admission.forget_membership();
    let mark = crate::diagnostics::newest_entry_id();

    TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the solve lands");

    let reply: Value =
        serde_json::from_str(&answer.try_recv().unwrap().expect("answered")).expect("JSON");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(
        point_at(editor(&f.app, &path), point),
        (0.0, 0.0),
        "taken back"
    );
    assert!(
        messages_hold(mark, &["footprint_sketch_move", "no-ceiling"]),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
    restore_ceiling(&mut f.app);
    save(&mut f.app);
    assert_eq!(point_on_disk(&path, point), (0.0, 0.0), "never saved");
}
