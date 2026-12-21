//! #4035: a `save_document` of a footprint over the socket is answered once
//! the write settled. A save the project-local check refuses (#3835) answers
//! `refused` with the reason, not `ran`; a save that wrote answers `ran`.
//! No reply goes out before the write lands.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_library::FootprintFile;
use signex_types::project::LibraryEntryKind;

use super::admission_journal::{Fixture, fixture};
use super::footprint_gate::{library_entry, pads_footprint};
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::Message;
use crate::library::NewLibraryDefaults;

/// `lib/lib.snxlib` on disk in the fixture's folder, listed by `P` as
/// project-local when `listed`, and its footprint open with an unsaved edit
/// over the same bytes on disk.
fn library_footprint_on_disk(f: &mut Fixture, listed: bool) -> PathBuf {
    let dir = f.dir.path().to_path_buf();
    std::fs::create_dir_all(dir.join("lib").join("footprints")).expect("library folder");
    crate::library::commands::create_library_file(
        &dir.join("lib").join("lib.snxlib"),
        &NewLibraryDefaults::default(),
    )
    .expect("library");
    if listed {
        let entry = library_entry(&dir, LibraryEntryKind::ProjectLocal);
        f.app.document_state.projects[0].data.libraries.push(entry);
    }
    let path = pads_footprint(f);
    let editor = (f.app.document_state.footprint_editors.get_mut(&path)).expect("editor");
    let bytes = editor.draft.file.to_toml_string().expect("encode");
    std::fs::write(&path, bytes).expect("footprint on disk");
    // The editor was opened over those bytes: they are what it loaded, so
    // the save's merge finds no other writer's change on disk.
    editor.draft.baseline = editor.draft.file.clone();
    editor.draft.file.footprints[0].description = "edited".into();
    editor.mark_dirty();
    f.app.document_state.mark_document_dirty(&path);
    path
}

fn description_on_disk(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("footprint on disk");
    let file = FootprintFile::from_bytes(&bytes).expect("decode");
    file.footprints[0].description.clone()
}

/// Send `save_document` for `path` over the socket: no reply before its
/// write lands; then drive the write and read the reply.
fn save_over_the_socket(f: &mut Fixture, path: &Path) -> Value {
    let args = json!({"document": path.display().to_string()});
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4035),
        input: Input::Line(line(&f.app, "save_document", args)),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    assert_eq!(
        answer.try_recv().expect("the reply is kept"),
        None,
        "no reply before the write lands"
    );
    f.driver.settle(&mut f.app, task).expect("the write lands");
    let reply = answer
        .try_recv()
        .expect("the reply was sent")
        .expect("answered once the write settled");
    serde_json::from_str(&reply).expect("JSON")
}

#[test]
fn a_save_the_project_local_check_refuses_answers_refused_with_the_reason() {
    let mut f = fixture();
    let path = library_footprint_on_disk(&mut f, false);

    let reply = save_over_the_socket(&mut f, &path);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("not listed as project-local"), "{reply}");
    assert!(reason.contains("lib.snxlib"), "{reply}");
    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(f.app.document_state.footprint_editors[&path].is_dirty());
}

#[test]
fn a_save_that_wrote_answers_ran_once_written() {
    let mut f = fixture();
    let path = library_footprint_on_disk(&mut f, true);

    let reply = save_over_the_socket(&mut f, &path);

    assert_eq!(reply["status"], "ran", "{reply}");
    assert_eq!(description_on_disk(&path), "edited");
    assert!(!f.app.document_state.footprint_editors[&path].is_dirty());
}
