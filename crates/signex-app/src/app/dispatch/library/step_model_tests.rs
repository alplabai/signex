//! The footprint tab's STEP model flow through `update` (#3132), without a
//! window: the dialog and the read are Tasks, their answers are sent here.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_library::{Footprint, FootprintFile, MAX_MODEL_BYTES, StepFileRefusal};
use uuid::Uuid;

use crate::app::path_ops::PathOpKind;
use crate::app::state::scope::CaseFold;
use crate::app::{FootprintDocument, InputMsg, Message, Signex, TabInfo, TabKind};
use crate::diagnostics::logged_count;
use crate::library::editor::footprint::step_attach::{
    StepModelBytes, StepModelMsg, step_model_msg,
};

fn tab_path() -> PathBuf {
    std::env::temp_dir().join("step-model-3132.snxfpt")
}

fn app_with_footprint_tab() -> Signex {
    app_with_footprint_tab_at(tab_path())
}

fn app_with_footprint_tab_at(path: PathBuf) -> Signex {
    let (mut app, _boot) = Signex::new();
    let file = FootprintFile::from_footprint(Footprint::empty("R0603"));
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "R0603".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app
}

fn editor(app: &Signex) -> &FootprintDocument {
    app.document_state
        .footprint_editors
        .get(&tab_path())
        .expect("the tab's editor")
}

fn send(app: &mut Signex, msg: StepModelMsg) -> Task<Message> {
    app.update(Message::Library(step_model_msg(&tab_path(), msg)))
}

/// The read of `file` answered with `read`, for the footprint being edited.
fn land(app: &mut Signex, file: &str, read: Result<StepModelBytes, StepFileRefusal>) {
    let footprint = editor(app).primitive().uuid;
    drop(send(
        app,
        StepModelMsg::FileRead {
            footprint,
            file: std::env::temp_dir().join(file),
            read,
        },
    ));
}

fn bytes(data: &[u8]) -> Result<StepModelBytes, StepFileRefusal> {
    Ok(StepModelBytes(Arc::from(data)))
}

#[test]
fn attach_requested_opens_the_dialog_from_the_button_and_the_menu_command() {
    let mut app = app_with_footprint_tab();
    assert!(send(&mut app, StepModelMsg::AttachRequested).units() > 0);
    let from_menu = app.update(Message::Input(InputMsg::FootprintStepAttachRequested));
    assert!(from_menu.units() > 0, "the Tools row opens the same dialog");
    assert!(!editor(&app).is_dirty(), "nothing changes before a pick");
}

#[test]
fn a_cancelled_dialog_does_nothing_and_a_pick_is_read_off_the_ui_thread() {
    let mut app = app_with_footprint_tab();
    let footprint = editor(&app).primitive().uuid;
    drop(send(
        &mut app,
        StepModelMsg::FilePicked {
            footprint,
            file: None,
        },
    ));
    assert!(!editor(&app).is_dirty(), "a cancel changes nothing");
    let picked = send(
        &mut app,
        StepModelMsg::FilePicked {
            footprint,
            file: Some(std::env::temp_dir().join("body.step")),
        },
    );
    assert!(picked.units() > 0, "the read is a Task");
    assert!(!editor(&app).is_dirty());
}

#[test]
fn a_read_file_is_embedded_as_one_undo_step() {
    let mut app = app_with_footprint_tab();
    land(&mut app, "R0603-3132.step", bytes(b"ISO-10303-21;"));

    let editor_now = editor(&app);
    let att = editor_now
        .primitive()
        .step_attachment
        .clone()
        .expect("attached");
    assert_eq!(att.filename, "R0603-3132.step");
    assert!(
        editor_now
            .draft
            .file
            .models
            .get(&att.content_hash)
            .is_some()
    );
    assert!(editor_now.is_dirty());

    let editor_mut = app
        .document_state
        .footprint_editors
        .get_mut(&tab_path())
        .unwrap();
    assert!(editor_mut.undo());
    assert!(editor_mut.primitive().step_attachment.is_none());
    // Kept through undo (#3107), not written once nothing attaches it.
    let saved = editor_mut.draft.file.to_toml_string().unwrap();
    assert!(!saved.contains("[[models]]"), "{saved}");
}

/// A refused file attaches nothing and says why in Messages, naming it.
#[test]
fn each_refusal_says_why_and_attaches_nothing() {
    let cases = [
        (
            "notes-3132-a.txt",
            StepFileRefusal::NotStep,
            "it is not a STEP file",
        ),
        (
            "huge-3132-b.step",
            StepFileRefusal::TooLarge {
                size: MAX_MODEL_BYTES + 1,
            },
            "byte limit for a model",
        ),
        (
            "locked-3132-c.step",
            StepFileRefusal::Unreadable("access denied".into()),
            "access denied",
        ),
    ];
    for (file, refusal, why) in cases {
        let mut app = app_with_footprint_tab();
        let before = logged_count(file);
        land(&mut app, file, Err(refusal));
        assert_eq!(logged_count(file), before + 1, "{file} is named");
        let said = crate::diagnostics::recent_entries()
            .into_iter()
            .rev()
            .find(|e| e.message.contains(file))
            .expect("the refusal line");
        assert!(said.message.contains(why), "{}", said.message);
        assert!(
            said.message.contains("was not attached"),
            "{}",
            said.message
        );
        let editor = editor(&app);
        assert!(editor.primitive().step_attachment.is_none());
        assert!(editor.draft.file.models.is_empty());
        assert!(!editor.is_dirty());
    }
}

#[test]
fn a_read_for_a_footprint_or_tab_no_longer_open_attaches_nothing_and_says_so() {
    let mut app = app_with_footprint_tab();
    let file = "gone-3132-d.step";
    let before = logged_count(file);
    drop(send(
        &mut app,
        StepModelMsg::FileRead {
            footprint: Uuid::nil(),
            file: std::env::temp_dir().join(file),
            read: bytes(b"ISO-10303-21;"),
        },
    ));
    assert_eq!(logged_count(file), before + 1);
    assert!(editor(&app).draft.file.models.is_empty());
    assert!(!editor(&app).is_dirty());

    let footprint = editor(&app).primitive().uuid;
    app.document_state.footprint_editors.clear();
    let file = "closed-3132-e.step";
    let before = logged_count(file);
    drop(send(
        &mut app,
        StepModelMsg::FileRead {
            footprint,
            file: std::env::temp_dir().join(file),
            read: bytes(b"ISO-10303-21;"),
        },
    ));
    assert_eq!(
        logged_count(file),
        before + 1,
        "the closed tab's read says so"
    );
}

/// A read that answers while the footprint's library is being deleted
/// attaches nothing, and Messages names the library (#3268: this replaced
/// the Component Preview's unreachable STEP attach refusal).
#[test]
fn a_read_answered_during_a_library_delete_attaches_nothing_and_says_so() {
    let _ = crate::diagnostics::init_logging();
    // Its own library: a refusal is logged once per run of identical lines.
    let library = std::env::temp_dir().join("step_delete_3268.snxlib");
    let path = library.join("footprints").join("r.snxfpt");
    let mut app = app_with_footprint_tab_at(path.clone());
    app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![library],
        CaseFold::PRESERVE,
    );
    let footprint = app.document_state.footprint_editors[&path].primitive().uuid;
    let since = crate::diagnostics::newest_entry_id();

    drop(app.update(Message::Library(step_model_msg(
        &path,
        StepModelMsg::FileRead {
            footprint,
            file: std::env::temp_dir().join("during-delete-3268.step"),
            read: bytes(b"ISO-10303-21;"),
        },
    ))));

    let editor = &app.document_state.footprint_editors[&path];
    assert!(editor.primitive().step_attachment.is_none());
    assert!(editor.draft.file.models.is_empty());
    assert!(!editor.is_dirty());
    assert!(
        crate::diagnostics::recent_entries().iter().any(|e| {
            Some(e.id) > since
                && e.message.contains("step_delete_3268.snxlib")
                && e.message.contains("is being deleted")
        }),
        "Messages names the library being deleted"
    );
}

#[test]
fn remove_drops_the_attachment_as_one_undo_step() {
    let mut app = app_with_footprint_tab();
    land(&mut app, "R0603-3132-f.step", bytes(b"ISO-10303-21;"));
    drop(send(&mut app, StepModelMsg::RemoveRequested));
    assert!(editor(&app).primitive().step_attachment.is_none());
    let editor_mut = app
        .document_state
        .footprint_editors
        .get_mut(&tab_path())
        .unwrap();
    assert!(editor_mut.undo());
    assert!(editor_mut.primitive().step_attachment.is_some());
}
