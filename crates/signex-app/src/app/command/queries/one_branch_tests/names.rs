//! Rename and Save As of a sheet re-point the sheets that place it, found in
//! one state of the project (#4445). They wait for it before the first file
//! changes, and are refused by the name of the document when it does not come.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{ChildSheet, SchematicSheet};
use uuid::Uuid;

use super::{OPEN, Scene, refused, write_sheet};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::{add_project, open_with};
use crate::app::{FileMsg, Message, RenameDialogState, RenameMsg, TabKind};
use crate::keymap::AppCommandId;

/// A sheet open in a tab behind the one in view. Only the other branch has a
/// sheet symbol of `OPEN` on it.
const PARENT: &str = "parent.snxsch";
const NEW: &str = "moved.snxsch";
const COMMAND: &str = "save_document_as";

fn parent(children: &[&str]) -> SchematicSheet {
    let placed = children.iter().map(|child| {
        serde_json::from_value::<ChildSheet>(serde_json::json!({
            "uuid": Uuid::from_u128(0x4445_c001),
            "name": "Stage",
            "filename": child,
            "position": {"x": 0.0, "y": 0.0},
            "size": [20.0, 10.0]
        }))
        .expect("a child sheet")
    });
    SchematicSheet {
        uuid: Uuid::from_u128(0xb4445),
        paper_size: "A4".into(),
        child_sheets: placed.collect(),
        ..SchematicSheet::default()
    }
}

fn stage() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(0xa4445),
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    }
}

/// `OPEN` in view and `PARENT` in a tab behind it, both saved.
fn scene() -> Scene {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), PARENT, parent(&[]));
    write_sheet(dir.path(), OPEN, stage());
    let mut scene = Scene::of(dir, &[PARENT, OPEN], stage());
    let path = scene.folder.join(PARENT);
    let docs = &mut scene.app.document_state;
    open_with(docs, &path, parent(&[]));
    let mut tab = crate::test_adapter::boardless_tab(PARENT, &path, TabKind::Schematic);
    tab.project_id = Some(docs.projects[0].id);
    docs.tabs.push(tab);
    docs.active_project = Some(docs.projects[0].id);
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    let project = &docs.projects[0];
    let bytes = signex_types::project::encode_project(&project.data).expect("encode");
    std::fs::write(&project.path, bytes).expect("write the project");
    crate::test_adapter::saves_to_disk(&mut scene.app);
    scene
}

/// The other branch places `OPEN` on the parent; its reload has not run.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, PARENT, parent(&[OPEN]));
    scene.land_switch(&[PARENT])
}

/// The user renames `OPEN` to `name` in the Rename dialog.
fn rename(scene: &mut Scene, name: &str) -> Task<Message> {
    scene.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: Some(scene.app.document_state.projects[0].id),
        target_path: scene.folder.join(OPEN),
        tree_path: vec![0],
        buffer: name.to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    scene.app.update(Message::Rename(RenameMsg::Submit))
}

/// What the Rename dialog says; it is still open.
fn rename_error(scene: &Scene) -> String {
    let dialog = scene.app.ui_state.rename_dialog.as_ref();
    let dialog = dialog.expect("the dialog stays open");
    dialog.error.clone().expect("the dialog says why")
}

/// The user picked `NEW` in the Save As dialog of `OPEN`.
fn save_as(scene: &mut Scene) -> Task<Message> {
    let picked = FileMsg::SaveAs {
        from_path: scene.folder.join(OPEN),
        to_path: scene.folder.join(NEW),
    };
    scene.app.update(Message::File(picked))
}

fn send_save_as(scene: &mut Scene, to: &Path) -> (CommandOutcome, Task<Message>) {
    send_save_as_with(scene, to, "overwrite=false")
}

fn send_save_as_with(
    scene: &mut Scene,
    to: &Path,
    overwrite: &str,
) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(COMMAND).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(OPEN).display());
    let path = format!("path={}", to.display());
    let args = CommandArgs::parse_operands(&command, &[&document, &path, overwrite]);
    let args = args.expect("operands parse");
    scene.app.run_operands(&command, &args)
}

/// Write another sheet as `NEW`; its bytes.
fn write_target(scene: &Scene, children: &[&str]) -> Vec<u8> {
    write_sheet(&scene.folder, NEW, parent(children));
    target(scene)
}

fn target(scene: &Scene) -> Vec<u8> {
    std::fs::read(scene.folder.join(NEW)).expect("the target")
}

/// The sheets the parent places, in memory and in its file.
fn placed(scene: &Scene) -> [Vec<String>; 2] {
    let path = scene.folder.join(PARENT);
    let names = |sheet: &SchematicSheet| -> Vec<String> {
        let children = sheet.child_sheets.iter();
        children.map(|child| child.filename.clone()).collect()
    };
    let text = std::fs::read_to_string(&path).expect("read the parent");
    let saved = SnxSchematic::parse(&text).expect("a sheet").sheet;
    let open = scene.app.document_state.engines[&path].document();
    [names(open), names(&saved)]
}

fn follows() -> [Vec<String>; 2] {
    [vec![NEW.to_string()], vec![NEW.to_string()]]
}

fn exists(scene: &Scene, name: &str) -> bool {
    scene.folder.join(name).exists()
}

#[test]
fn a_rename_waits_for_the_reload_and_the_parent_of_the_new_branch_follows() {
    let mut scene = scene();
    let reloads = switch(&mut scene);

    let work = rename(&mut scene, NEW);

    assert!(scene.is_waiting(), "it did not wait");
    assert!(exists(&scene, OPEN), "it moved the file");
    scene.settle(reloads);
    scene.settle(work);
    assert!(exists(&scene, NEW) && !exists(&scene, OPEN));
    assert_eq!(placed(&scene), follows());
}

#[test]
fn a_rename_with_no_time_left_moves_nothing_and_names_the_document() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let work = rename(&mut scene, NEW);
    scene.settle(work);

    let error = rename_error(&scene);
    assert!(error.contains("Nothing was changed"), "{error}");
    assert!(error.contains(PARENT), "{error}");
    assert!(exists(&scene, OPEN) && !exists(&scene, NEW));
}

/// Its answer would be about a name the person took back.
#[test]
fn a_rename_that_waits_does_not_run_once_the_name_was_edited_or_the_dialog_closed() {
    for meant in [
        RenameMsg::BufferChanged("other.snxsch".to_string()),
        RenameMsg::Close,
    ] {
        let mut scene = scene();
        let reloads = switch(&mut scene);
        let work = rename(&mut scene, NEW);
        let _ = scene.app.update(Message::Rename(meant));

        scene.settle(reloads);
        scene.settle(work);

        assert!(exists(&scene, OPEN) && !exists(&scene, NEW));
    }
}

/// A project that stayed open as it was before its files changed.
fn add_project_behind_its_files(scene: &mut Scene, pages: &[&str]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    add_project(&mut scene.app, &folder.path().to_string_lossy(), pages);
    let docs = &mut scene.app.document_state;
    let added = docs.projects.last().expect("the project").id;
    docs.projects_behind_disk.insert(added);
    folder
}

/// A sheet of another project may place the file, and the rename is refused
/// while one does.
#[test]
fn a_rename_is_refused_while_another_project_with_sheets_is_behind_its_files() {
    let mut scene = scene();
    let _folder = add_project_behind_its_files(&mut scene, &["elsewhere.snxsch"]);

    let work = rename(&mut scene, NEW);
    scene.settle(work);

    let error = rename_error(&scene);
    assert!(error.contains("Other.snxprj"), "{error}");
    assert!(exists(&scene, OPEN) && !exists(&scene, NEW));
}

#[test]
fn a_rename_does_not_wait_for_a_project_without_sheets() {
    let mut scene = scene();
    let _folder = add_project_behind_its_files(&mut scene, &[]);

    let work = rename(&mut scene, NEW);
    scene.settle(work);

    assert!(exists(&scene, NEW) && !exists(&scene, OPEN));
}

#[test]
fn a_save_as_waits_for_the_reload_and_the_parent_of_the_new_branch_follows() {
    let mut scene = scene();
    let reloads = switch(&mut scene);

    let work = save_as(&mut scene);

    assert!(scene.is_waiting(), "it did not wait");
    assert!(!exists(&scene, NEW), "it wrote the file");
    scene.settle(reloads);
    scene.settle(work);
    assert!(exists(&scene, NEW));
    assert_eq!(placed(&scene), follows());
}

#[test]
fn a_save_as_with_no_time_left_writes_nothing_and_names_the_document() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let mark = crate::diagnostics::newest_entry_id();
    let _reloads = switch(&mut scene);

    let work = save_as(&mut scene);
    scene.settle(work);

    assert!(scene.has_said_nothing_was_changed(mark, PARENT));
    assert!(!exists(&scene, NEW), "it wrote the file");
    let view = scene.app.document_state.active_path.clone();
    assert_eq!(view, Some(scene.folder.join(OPEN)));
}

/// The person agreed to the file they picked as it was then. Another branch
/// may have a sheet of that name.
#[test]
fn a_save_as_that_waits_is_refused_once_another_switch_changed_the_files() {
    let mut scene = scene();
    let reloads = switch(&mut scene);
    let work = save_as(&mut scene);
    scene.begin_switch();
    write_sheet(&scene.folder, NEW, parent(&[]));
    let kept = std::fs::read(scene.folder.join(NEW)).expect("the other sheet");
    let more = scene.land_switch(&[NEW]);

    scene.settle(reloads);
    scene.settle(more);
    scene.settle(work);

    let now = std::fs::read(scene.folder.join(NEW)).expect("the other sheet");
    assert!(now == kept, "it replaced the sheet of the other branch");
}

#[test]
fn a_save_as_by_command_waits_and_the_parent_follows() {
    let mut scene = scene();
    let reloads = switch(&mut scene);
    let to = scene.folder.join(NEW);

    let asked = send_save_as(&mut scene, &to);

    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    assert!(!exists(&scene, NEW), "it wrote the file");
    let outcome = scene.outcome(asked, reloads);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(placed(&scene), follows());
}

#[test]
fn a_save_as_by_command_with_no_time_left_is_refused_and_writes_nothing() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);
    let to = scene.folder.join(NEW);

    let asked = send_save_as(&mut scene, &to);
    let outcome = scene.outcome(asked, Task::none());

    let text = refused(COMMAND, outcome);
    assert!(text.contains("Nothing was changed"), "{text}");
    assert!(text.contains(PARENT), "{text}");
    assert!(!exists(&scene, NEW), "it wrote the file");
}

/// Its caller agreed to replace the file there was then. The switch it waits
/// for writes another one.
#[test]
fn an_overwriting_save_as_by_command_is_refused_when_the_switch_changed_its_target() {
    let mut scene = scene();
    write_target(&scene, &[]);
    scene.begin_switch();
    let to = scene.folder.join(NEW);
    let asked = send_save_as_with(&mut scene, &to, "overwrite=true");
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);

    let kept = write_target(&scene, &["other.snxsch"]);
    let left = scene.land_switch(&[NEW]);
    let outcome = scene.outcome(asked, left);

    let text = refused(COMMAND, outcome);
    assert!(text.contains("Nothing was changed"), "{text}");
    assert!(text.contains(NEW), "{text}");
    assert!(target(&scene) == kept, "it replaced the other sheet");
    let view = scene.app.document_state.active_path.clone();
    assert_eq!(view, Some(scene.folder.join(OPEN)));
}

/// It waits for the reload of one switch, and the next one writes the target.
#[test]
fn an_overwriting_save_as_by_command_is_refused_when_a_second_switch_changed_its_target() {
    let mut scene = scene();
    write_target(&scene, &[]);
    let reloads = switch(&mut scene);
    let to = scene.folder.join(NEW);
    let asked = send_save_as_with(&mut scene, &to, "overwrite=true");
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);

    scene.begin_switch();
    let kept = write_target(&scene, &["other.snxsch"]);
    let more = scene.land_switch(&[NEW]);
    scene.settle(reloads);
    let outcome = scene.outcome(asked, more);

    let text = refused(COMMAND, outcome);
    assert!(text.contains(NEW), "{text}");
    assert!(target(&scene) == kept, "it replaced the other sheet");
}

#[test]
fn an_overwriting_save_as_by_command_runs_after_a_switch_when_there_is_no_target() {
    let mut scene = scene();
    scene.begin_switch();
    let to = scene.folder.join(NEW);
    let asked = send_save_as_with(&mut scene, &to, "overwrite=true");
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);

    write_sheet(&scene.folder, PARENT, parent(&[OPEN]));
    let reloads = scene.land_switch(&[PARENT]);
    let outcome = scene.outcome(asked, reloads);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(exists(&scene, NEW));
    assert_eq!(placed(&scene), follows());
}

/// It waits for a reload only, or for a switch that put every file back.
#[test]
fn an_overwriting_save_as_by_command_that_waited_on_one_branch_replaces_its_target() {
    for switch_fails in [false, true] {
        let mut scene = scene();
        let before = write_target(&scene, &[]);
        let reloads = if switch_fails {
            scene.begin_switch();
            Task::none()
        } else {
            switch(&mut scene)
        };
        let to = scene.folder.join(NEW);
        let asked = send_save_as_with(&mut scene, &to, "overwrite=true");
        assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);

        let left = if switch_fails {
            scene.refuse_switch()
        } else {
            reloads
        };
        // The command is answered before its write runs, which `left` holds.
        scene.settle(left);
        let outcome = scene.outcome(asked, Task::none());

        assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
        assert!(target(&scene) != before, "it did not replace the target");
    }
}

/// The file is looked for after the wait, not when the command was sent.
#[test]
fn a_save_as_by_command_without_overwrite_is_refused_when_the_switch_brought_its_target() {
    let mut scene = scene();
    scene.begin_switch();
    let to = scene.folder.join(NEW);
    let asked = send_save_as(&mut scene, &to);
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);

    let kept = write_target(&scene, &[]);
    let left = scene.land_switch(&[NEW]);
    let outcome = scene.outcome(asked, left);

    let text = refused(COMMAND, outcome);
    assert!(text.contains("overwrite=true"), "{text}");
    assert!(target(&scene) == kept, "it replaced the other sheet");
}

/// A copy in another folder re-points no sheet, so it needs none.
#[test]
fn a_save_as_into_another_folder_does_not_wait() {
    let mut scene = scene();
    let _reloads = switch(&mut scene);
    let folder: PathBuf = scene.folder.join("copies");
    std::fs::create_dir(&folder).expect("a folder");

    let asked = send_save_as(&mut scene, &folder.join(NEW));

    assert!(!scene.is_waiting(), "it waited");
    assert!(matches!(asked.0, CommandOutcome::Ran), "{:?}", asked.0);
}

/// With no time to wait, one that waited would be refused.
#[test]
fn with_no_switch_neither_a_rename_nor_a_save_as_waits() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let work = rename(&mut scene, NEW);
    assert!(!scene.is_waiting());
    scene.settle(work);
    assert!(exists(&scene, NEW));

    let mut scene = self::scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let work = save_as(&mut scene);
    assert!(!scene.is_waiting());
    scene.settle(work);
    assert!(exists(&scene, NEW));
}
