//! #3835: a footprint saved through a library that the project holding the
//! file does not list as project-local. The project `ProjectA` lives in
//! `p/`; `p/vendor/` holds `vendor.snxlib` and `footprints/x.snxfpt`, open
//! in a tab. An agent's save is refused and the file stays as it was, with
//! the reason in Messages; a person's save writes it and Messages carries a
//! warning. A library the project lists saves with neither.

use std::path::{Path, PathBuf};

use signex_types::project::{LibraryEntry, LibraryEntryKind};

use crate::app::agent::Origin;
use crate::app::footprint_fixture_tests::{on_disk, open_in, pinned_empty_file, save, send};
use crate::app::path_ops::settle_task;
use crate::app::{FileMsg, Message, Signex};
use crate::library::messages::FootprintEditorMsg;

/// What the refusal and the warning say about the library.
const NOT_LISTED: &str = "ProjectA does not list vendor.snxlib as a project-local library";
const WARNED: &str = "which ProjectA does not list as a project-local library";

/// The project in `tmp/p`, with `<library>/footprints/x.snxfpt` under
/// `<library>/<library>.snxlib` open. The project lists the library as
/// project-local only when `listed`. Messages is shared by the tests running
/// at once, so each test names its library apart.
fn project_with_footprint_in(tmp: &Path, library: &str, listed: bool) -> (Signex, PathBuf) {
    let _ = crate::diagnostics::init_logging();
    let dir = tmp.join("p");
    let manifest = format!("{library}/{library}.snxlib");
    std::fs::create_dir_all(dir.join(library).join("footprints")).expect("folders");
    std::fs::write(dir.join(&manifest), b"library manifest").expect("manifest");
    let path = dir.join(library).join("footprints/x.snxfpt");
    let text = pinned_empty_file().to_toml_string().expect("encode");
    std::fs::write(&path, text).expect("write");
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    if listed {
        app.document_state.projects[0]
            .data
            .libraries
            .push(LibraryEntry {
                path: manifest.into(),
                kind: LibraryEntryKind::ProjectLocal,
                library_id: None,
                unknown: Default::default(),
            });
    }
    open_in(&mut app, &path);
    (app, path)
}

/// An edit for the save to write: one pad.
fn add_pad(app: &mut Signex, path: &Path, x_mm: f64) {
    send(app, path, FootprintEditorMsg::AddPad { x_mm, y_mm: 0.0 });
}

/// File ▸ Save on the active tab, as an agent runs it, settled until the
/// write lands.
fn save_as_agent(app: &mut Signex) {
    let task = app.with_origin(Origin::agent(Some(3835)), |app| {
        app.update(Message::File(FileMsg::Save))
    });
    settle_task(app, task);
}

/// The Messages lines since `mark`.
fn said_since(mark: Option<u64>) -> Vec<String> {
    let said = crate::diagnostics::entries_since(mark).entries;
    said.into_iter().map(|entry| entry.message).collect()
}

fn pad_count(path: &Path) -> usize {
    on_disk(path).footprints[0].pads.len()
}

#[test]
fn an_agents_save_through_a_library_the_project_does_not_list_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_footprint_in(tmp.path(), "vendor", false);
    add_pad(&mut app, &path, 1.0);
    let before = std::fs::read(&path).expect("read");
    let mark = crate::diagnostics::newest_entry_id();

    save_as_agent(&mut app);

    let after = std::fs::read(&path).expect("read");
    assert_eq!(after, before, "nothing written");
    let said = said_since(mark);
    assert!(
        said.iter()
            .any(|line| line.contains("refused") && line.contains(NOT_LISTED)),
        "{said:?}"
    );
    assert!(app.document_state.is_document_dirty(&path), "still unsaved");
}

#[test]
fn a_persons_save_through_a_library_the_project_does_not_list_writes_and_warns() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_footprint_in(tmp.path(), "vendor", false);
    add_pad(&mut app, &path, 1.0);
    let mark = crate::diagnostics::newest_entry_id();

    save(&mut app);

    assert_eq!(pad_count(&path), 1, "written");
    let said = said_since(mark);
    assert!(
        said.iter()
            .any(|line| line.contains("vendor.snxlib") && line.contains(WARNED)),
        "{said:?}"
    );
    assert!(!app.document_state.is_document_dirty(&path));
}

/// Guard: through a library the project lists as project-local, the
/// person's save and the agent's both write, with no warning and no refusal.
#[test]
fn a_save_through_a_project_local_library_the_project_lists_writes_without_a_word() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_footprint_in(tmp.path(), "listed", true);
    let mark = crate::diagnostics::newest_entry_id();

    add_pad(&mut app, &path, 1.0);
    save(&mut app);
    assert_eq!(pad_count(&path), 1, "the person's save wrote");
    add_pad(&mut app, &path, 2.0);
    save_as_agent(&mut app);

    assert_eq!(pad_count(&path), 2, "the agent's save wrote");
    let said = said_since(mark);
    assert!(
        !said
            .iter()
            .any(|line| line.contains("listed.snxlib") && line.contains("project-local")),
        "{said:?}"
    );
    assert!(!app.document_state.is_document_dirty(&path));
}
