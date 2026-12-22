//! #3803: the socket's document gate admits a footprint of an open project,
//! one in a library that project alone lists as project-local or a loose
//! `.snxfpt` its folder alone holds. A shared or global library, an open
//! library no open project lists, a library more than one open project
//! lists, or a folder several open projects share is refused with its reason
//! and a Messages line. The project's lease and fence cover a project-local
//! library's writes (ADR-0008 D11).

use std::path::{Path, PathBuf};

use iced::futures::channel::oneshot;
use serde_json::{Value, json};
use signex_library::FootprintFile;
use signex_sketch::id::SketchEntityId;
use signex_types::document_id::DocumentId;
use signex_types::project::{LibraryEntry, LibraryEntryKind};

use super::admission_journal::{Fixture, decision, fixture};
use super::owed_sketch::{ceiling_trusts_at_most, messages_hold, point_on_disk, restore_ceiling};
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::footprint_fixture_tests::{editor, one_point_footprint, open_in, point_at, save};
use crate::app::state::ProjectId;
use crate::app::{FootprintContent, FootprintDocument, Message, Signex};
use crate::keymap::permission::AgentPermissionMode;
use crate::library::server_gate_tests::mount_local_library;
use crate::task_driver::TaskDriver;

/// The library `lib/lib.snxlib` in `dir`, as project `P` lists it.
pub(super) fn library_entry(dir: &Path, kind: LibraryEntryKind) -> LibraryEntry {
    let path = match kind {
        LibraryEntryKind::ProjectLocal => PathBuf::from("lib/lib.snxlib"),
        // One separator throughout, as the test builds the path it expects.
        LibraryEntryKind::Shared | LibraryEntryKind::Global => dir.join("lib").join("lib.snxlib"),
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
pub(super) fn library_footprint(f: &mut Fixture, kind: LibraryEntryKind) -> PathBuf {
    let entry = library_entry(f.dir.path(), kind);
    f.app.document_state.projects[0].data.libraries.push(entry);
    pads_footprint(f)
}

/// Another open project, `Q.snxprj` in `dir`, listing `libraries`.
pub(super) fn other_project(
    f: &mut Fixture,
    dir: &Path,
    libraries: Vec<LibraryEntry>,
) -> ProjectId {
    let docs = &mut f.app.document_state;
    let mut other = docs.projects[0].clone();
    other.id = docs.mint_project_id();
    other.path = dir.join("Q.snxprj");
    other.data.name = "Q".into();
    other.data.dir = dir.to_string_lossy().into_owned();
    other.data.document_id = Some(DocumentId::new());
    other.data.sheets.clear();
    other.data.schematic_root = None;
    other.data.libraries = libraries;
    let id = other.id;
    docs.projects.push(other);
    // Opened as the window opens a project: its folder bound, where the
    // journals are on.
    if f.app.agent.journals_on {
        crate::app::agent::journal::tests_support::journals_on(&mut f.app);
    }
    id
}

/// The footprint `lib/footprints/f.snxfpt` ([`pads_footprint_at`]).
pub(super) fn pads_footprint(f: &mut Fixture) -> PathBuf {
    let path = f.dir.path().join("lib/footprints/f.snxfpt");
    pads_footprint_at(f, path)
}

/// The footprint at `path`, with pads 1 and 2 at (0, 0) and (4, 0), open in
/// a tab behind the person's sheet. The agent may edit `P`'s unasked.
pub(super) fn pads_footprint_at(f: &mut Fixture, path: PathBuf) -> PathBuf {
    let dir = f.dir.path();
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
pub(super) fn move_pad_one(f: &mut Fixture, path: &Path) -> Value {
    let args = json!({"document": path.display().to_string(), "pad_numbers": "1", "by": "1,0"});
    f.ask("footprint_move_pads", args)
}

pub(super) fn pad_one(app: &Signex, path: &Path) -> (f64, f64) {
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
    let dir = f.dir.path().to_path_buf();
    let local = library_entry(&dir, LibraryEntryKind::ProjectLocal);
    other_project(&mut f, &dir, vec![local]);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("more than one open project"), "{reply}");
    assert_eq!(pad_one(&f.app, &path), (0.0, 0.0));
    let said = ["footprint_move_pads", "more than one open project"];
    assert!(messages_hold(mark, &said));
}

/// Review of #3831: Messages keeps a line's first 160 bytes, so the reason
/// comes before a footprint name that long.
#[test]
fn a_long_footprint_name_keeps_the_reason_in_messages() {
    let mut f = fixture();
    let dir = f.dir.path().to_path_buf();
    let local = library_entry(&dir, LibraryEntryKind::ProjectLocal);
    let p = &mut f.app.document_state.projects[0];
    p.data.libraries.push(local.clone());
    other_project(&mut f, &dir, vec![local]);
    let name = "TerminalBlock_Phoenix_MKDS-1,5-12-5.08_1x12_P5.08mm_Horizontal";
    let path = pads_footprint_at(&mut f, dir.join(format!("lib/footprints/{name}.snxfpt")));
    let mark = crate::diagnostics::newest_entry_id();

    let reply = move_pad_one(&mut f, &path);

    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("more than one open project"), "{reply}");
    assert!(reason.contains(name), "{reply}");
    let said = ["footprint_move_pads", "more than one open project"];
    assert!(
        messages_hold(mark, &said),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
}

/// Review of #3831: a library one open project lists as project-local and
/// another as shared is refused as shared, the first rule it breaks.
#[test]
fn a_library_listed_local_by_one_project_and_shared_by_another_is_refused_as_shared() {
    let mut f = fixture();
    let path = library_footprint(&mut f, LibraryEntryKind::ProjectLocal);
    let dir = f.dir.path().to_path_buf();
    let shared = library_entry(&dir, LibraryEntryKind::Shared);
    other_project(&mut f, &dir, vec![shared]);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("shared or global library"), "{reply}");
}

/// Review of #3831: two libraries share the footprint's folder and only the
/// second is shared; the refusal names that one.
#[test]
fn a_shared_refusal_names_the_shared_library_of_the_folder() {
    let mut f = fixture();
    let dir = f.dir.path().to_path_buf();
    let libraries = &mut f.app.document_state.projects[0].data.libraries;
    libraries.push(LibraryEntry {
        path: PathBuf::from("lib/a.snxlib"),
        ..library_entry(&dir, LibraryEntryKind::ProjectLocal)
    });
    libraries.push(LibraryEntry {
        path: dir.join("lib/b.snxlib"),
        ..library_entry(&dir, LibraryEntryKind::Shared)
    });
    let path = pads_footprint(&mut f);

    let reply = move_pad_one(&mut f, &path);

    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("b.snxlib"), "{reply}");
    assert!(!reason.contains("a.snxlib"), "{reply}");
}

/// Two libraries share the footprint's folder: the project lists one as its
/// own, the other is open and no open project lists it. The footprint is in
/// both, so it belongs to no project (Hakan on #3831).
#[test]
fn a_footprint_also_held_by_an_open_library_no_project_lists_is_refused() {
    let mut f = fixture();
    let dir = f.dir.path().to_path_buf();
    let p = &mut f.app.document_state.projects[0];
    p.data.libraries.push(LibraryEntry {
        path: PathBuf::from("lib/a.snxlib"),
        ..library_entry(&dir, LibraryEntryKind::ProjectLocal)
    });
    mount_local_library(&mut f.app.library, &dir, "lib");
    let path = pads_footprint(&mut f);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    let why = "an open library no open project lists";
    assert!(reason.starts_with(why), "{reply}");
    assert!(reason.contains("lib.snxlib"), "{reply}");
    assert!(f.app.document_state.project_of(&path).is_none());
}

/// Hakan on #3831: two open projects share the folder that holds a loose
/// footprint; neither owns it alone, so it is refused and has no project.
#[test]
fn a_loose_footprint_in_a_folder_two_open_projects_share_is_refused() {
    let mut f = fixture();
    let path = pads_footprint(&mut f);
    let dir = f.dir.path().to_path_buf();
    other_project(&mut f, &dir, Vec::new());

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    let why = "the folder of more than one open project";
    assert!(reason.contains(why), "{reply}");
    assert_eq!(pad_one(&f.app, &path), (0.0, 0.0));
    assert!(f.app.document_state.project_of(&path).is_none());
}

/// Review of #3831: a `.snxprj` written on Windows lists `C:\Libs\…`, which
/// names no folder on macOS or Linux; it holds no footprint, so the loose
/// footprint in the project's folder is still the project's.
#[test]
fn a_shared_entry_that_is_not_absolute_here_holds_no_footprint() {
    let mut f = fixture();
    let windows = LibraryEntry {
        path: PathBuf::from("C:\\Libs\\common.snxlib"),
        ..library_entry(f.dir.path(), LibraryEntryKind::Shared)
    };
    let p = &mut f.app.document_state.projects[0];
    p.data.libraries.push(windows);
    let path = pads_footprint(&mut f);

    let reply = move_pad_one(&mut f, &path);

    assert_eq!(reply["status"], "answered", "{reply}");
    let owner = f.app.document_state.project_of(&path);
    assert_eq!(owner.map(|p| p.data.name.as_str()), Some("P"));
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

/// An agent's sketch move over the socket, as process `pid` in Full auto, on
/// a loose footprint in the project's folder: it applies at once and owes
/// its solve. The footprint, its point, the task the request left and where
/// the reply arrives.
fn socket_sketch_move(f: &mut Fixture, pid: u32) -> SocketMove {
    let (footprint, point) = one_point_footprint("F");
    let path = f.dir.path().join("f.snxfpt");
    let text = FootprintFile::from_footprint(footprint).to_toml_string();
    std::fs::write(&path, text.expect("encode")).expect("write");
    open_in(&mut f.app, &path);
    full_auto(&mut f.app, f.dir.path());
    let args = json!({"document": path.display().to_string(),
        "entity": point.0.to_string(), "by": "1,0"});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(line(&f.app, "footprint_sketch_move", args)),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    let applied = point_at(editor(&f.app, &path), point);
    assert_eq!(applied, (1.0, 0.0), "applied");
    (path, point, task, answer)
}

type SocketMove = (
    PathBuf,
    SketchEntityId,
    iced::Task<Message>,
    oneshot::Receiver<String>,
);

/// SS-0b exit check (1) over the socket: an agent's sketch move on a loose
/// footprint in the project's folder applies at once and owes its solve;
/// the ceiling goes before the solve lands, so the move is taken back, the
/// holder is told with the rule id, and a save writes nothing of it.
#[test]
fn a_socket_agents_footprint_edit_is_taken_back_when_the_ceiling_drops() {
    let mut f = fixture();
    let (path, point, task, mut answer) = socket_sketch_move(&mut f, 4331);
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

/// #3731, until park-and-ask lands: the ceiling drops to Manual before the
/// move's solve lands, so its re-admission asks. Owed work whose change is
/// made is not let in by an Ask: it is denied with `owed-work` and taken
/// back, the holder is told, and a save writes nothing of it.
#[test]
fn a_socket_agents_footprint_edit_is_taken_back_when_the_ceiling_drops_to_manual() {
    let mut f = fixture();
    restore_ceiling(&mut f.app);
    let (path, point, task, mut answer) = socket_sketch_move(&mut f, 4332);
    ceiling_trusts_at_most(&mut f.app, AgentPermissionMode::Manual);
    let mark = crate::diagnostics::newest_entry_id();

    TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the solve lands");

    let reply: Value =
        serde_json::from_str(&answer.try_recv().unwrap().expect("answered")).expect("JSON");
    assert_eq!(reply["status"], "refused", "{reply}");
    let back = point_at(editor(&f.app, &path), point);
    assert_eq!(back, (0.0, 0.0), "taken back");
    assert!(
        messages_hold(mark, &["footprint_sketch_move", "owed-work"]),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
    let denied = decision("footprint_sketch_move", "deny", "owed-work");
    assert!(f.decisions().contains(&denied), "{:?}", f.decisions());
    restore_ceiling(&mut f.app);
    save(&mut f.app);
    assert_eq!(point_on_disk(&path, point), (0.0, 0.0), "never saved");
}
