//! A block diagram made from the sheets is made from one state of the project
//! (#4445): the commands, the window's run and the tab's Re-sync wait while
//! the project changes and read again when it changed since, before the file
//! is written or the open diagram is changed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use signex_types::block_diagram::read_block_diagram;
use signex_types::schematic::{ChildSheet, SchematicSheet};
use uuid::Uuid;

use super::{CLOSED, OPEN, PROJECT, Scene, answered, brought_by, refused, write_sheet};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};
use crate::app::block_diagram_sync::BlockDiagramSyncMsg;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, ProjectMsg};
use crate::diagnostics::newest_entry_id;
use crate::keymap::AppCommandId;

const GENERATE: &str = "generate_block_diagram";
const REGENERATE: &str = "regenerate_block_diagram";

/// The sheet the open root places on the branch left, and on the other one.
const PLACED_BEFORE: &str = CLOSED;
const PLACED_AFTER: &str = "other.snxsch";

/// The blocks of either branch: each has the name of its sheet.
const BLOCK_BEFORE: &str = "closed";
const BLOCK_AFTER: &str = "other";

fn empty_sheet(id: u128) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    }
}

/// The root sheet, which places `child`.
fn root(child: &str) -> SchematicSheet {
    let placed: ChildSheet = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x4445_b000 + child.len() as u128),
        "name": child.trim_end_matches(".snxsch"),
        "filename": child,
        "position": {"x": 0.0, "y": 0.0},
        "size": [20.0, 10.0]
    }))
    .expect("a child sheet");
    SchematicSheet {
        child_sheets: vec![placed],
        ..empty_sheet(0xa4445)
    }
}

/// The project with its root open. Both child sheets are on disk on either
/// branch.
fn diagram_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, root(PLACED_BEFORE));
    write_sheet(dir.path(), PLACED_BEFORE, empty_sheet(0xb4445));
    write_sheet(dir.path(), PLACED_AFTER, empty_sheet(0xc4445));
    let mut scene = Scene::of(dir, &[OPEN], root(PLACED_BEFORE));
    let docs = &mut scene.app.document_state;
    docs.active_project = Some(docs.projects[0].id);
    bound_project(&mut scene.app, &scene.folder);
    scene
}

/// [`diagram_scene`] with an empty diagram open in a tab.
fn tab_scene() -> (Scene, PathBuf) {
    let mut scene = diagram_scene();
    let project = scene.app.document_state.projects[0].id;
    let made = scene.app.new_block_diagram_in(project, None);
    let path = made.unwrap_or_else(|_| panic!("no diagram was made"));
    (scene, path)
}

/// The switch landed; the task holds the reload of the open root.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    land_root_switch(scene)
}

fn land_root_switch(scene: &mut Scene) -> Task<Message> {
    write_sheet(&scene.folder, OPEN, root(PLACED_AFTER));
    scene.land_switch(&[OPEN])
}

fn leave_root_behind(scene: &mut Scene, reloads: Task<Message>) {
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);
}

fn file(scene: &Scene) -> PathBuf {
    scene.folder.join("ProjectA.snxblk")
}

/// The blocks in the file; none while there is no file.
fn written(scene: &Scene) -> Vec<String> {
    let file = file(scene);
    if !file.exists() {
        return Vec::new();
    }
    let diagram = read_block_diagram(&file).expect("a diagram").diagram;
    diagram.blocks.into_iter().map(|block| block.name).collect()
}

/// The blocks of the diagram open at `path`.
fn drawn(scene: &Scene, path: &Path) -> Vec<String> {
    let editor = &scene.app.document_state.block_diagrams.editors[path];
    let blocks = &editor.diagram.blocks;
    blocks.iter().map(|block| block.name.clone()).collect()
}

/// Run the command `id`. Regenerate writes over a diagram of this branch.
fn send(scene: &mut Scene, id: &str) -> (CommandOutcome, Task<Message>) {
    send_with(scene, id, (id == REGENERATE).then_some("apply=true"))
}

fn send_with(scene: &mut Scene, id: &str, more: Option<&str>) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(PROJECT).display());
    let mut operands = vec![document.as_str()];
    operands.extend(more);
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    scene.app.run_operands(&command, &args)
}

/// The project as the command `id` finds it: Regenerate needs a diagram.
fn scene_for(id: &str) -> Scene {
    let mut scene = diagram_scene();
    if id == REGENERATE {
        let asked = send(&mut scene, GENERATE);
        let outcome = scene.outcome(asked, Task::none());
        answered(GENERATE, outcome);
        assert_eq!(written(&scene), [BLOCK_BEFORE]);
    }
    scene
}

fn assert_of_the_new_branch(scene: &Scene, id: &str) {
    let blocks = written(scene);
    assert!(blocks.iter().any(|b| b == BLOCK_AFTER), "{id}: {blocks:?}");
    assert!(scene.app.agent.readings.is_empty(), "{id}");
    assert!(scene.app.document_state.project_writes.is_empty(), "{id}");
}

fn assert_refused(scene: &Scene, outcome: CommandOutcome, words: &[&str]) {
    let text = refused(GENERATE, outcome);
    for word in words {
        assert!(text.contains(word), "it does not say {word:?}: {text}");
    }
    assert!(written(scene).is_empty(), "{:?}", written(scene));
    assert!(scene.app.document_state.project_writes.is_empty());
}

#[test]
fn a_diagram_asked_for_before_the_reload_waits_and_is_of_the_new_branch() {
    for id in [GENERATE, REGENERATE] {
        let mut scene = scene_for(id);
        let before = written(&scene);
        let reloads = switch(&mut scene);

        let asked = send(&mut scene, id);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_eq!(written(&scene), before, "`{id}` wrote while it waited");
        let outcome = scene.outcome(asked, reloads);

        answered(id, outcome);
        assert_of_the_new_branch(&scene, id);
    }
}

#[test]
fn a_diagram_whose_project_changed_before_it_is_written_is_read_again() {
    for id in [GENERATE, REGENERATE] {
        let mut scene = scene_for(id);
        let before = written(&scene);
        let (asked, work) = send(&mut scene, id);
        let read = brought_by(work);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert!(scene.is_waiting(), "`{id}` went on with what it had read");
        assert_eq!(written(&scene), before, "{id}");
        let outcome = scene.outcome((asked, left), reloads);
        answered(id, outcome);
        assert_of_the_new_branch(&scene, id);
    }
}

/// The checkout holds what the command read, so its caller gets an outcome.
#[test]
fn a_diagram_whose_read_lands_during_a_checkout_is_read_again() {
    for id in [GENERATE, REGENERATE] {
        let mut scene = scene_for(id);
        let (asked, work) = send(&mut scene, id);
        scene.begin_switch();

        let left = scene.step(work);
        let landed = land_root_switch(&mut scene);
        let outcome = scene.outcome((asked, left), landed);

        answered(id, outcome);
        assert_of_the_new_branch(&scene, id);
    }
}

#[test]
fn a_diagram_beside_a_sheet_left_behind_is_refused_by_its_name() {
    let mut scene = diagram_scene();
    let reloads = switch(&mut scene);
    leave_root_behind(&mut scene, reloads);

    let asked = send(&mut scene, GENERATE);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was written", "before the branch switch", OPEN];
    assert_refused(&scene, outcome, &words);
}

#[test]
fn a_diagram_with_no_time_left_is_refused_by_the_name_of_the_document() {
    let mut scene = diagram_scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let asked = send(&mut scene, GENERATE);
    let outcome = scene.outcome(asked, Task::none());

    assert_refused(&scene, outcome, &["is still being read again", OPEN]);
}

/// With no time to wait, a command that waited would be refused.
#[test]
fn with_no_switch_a_diagram_does_not_wait() {
    let mut scene = diagram_scene();
    scene.app.agent.read_wait = Duration::ZERO;

    let asked = send(&mut scene, GENERATE);
    assert!(!scene.is_waiting());
    let outcome = scene.outcome(asked, Task::none());

    answered(GENERATE, outcome);
    assert_eq!(written(&scene), [BLOCK_BEFORE]);
}

/// Its caller agreed to replace the file there was then. The switch it waits
/// for may bring another one.
#[test]
fn an_overwriting_generate_is_refused_when_the_branch_changed_while_it_waited() {
    let mut scene = scene_for(REGENERATE);
    let kept = std::fs::read(file(&scene)).expect("the file");
    scene.begin_switch();

    let asked = send_with(&mut scene, GENERATE, Some("overwrite=true"));

    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let reloads = land_root_switch(&mut scene);
    let outcome = scene.outcome(asked, reloads);
    let text = refused(GENERATE, outcome);
    assert!(text.contains("the branch changed"), "{text}");
    assert!(!text.contains("overwrite=true"), "{text}");
    let now = std::fs::read(file(&scene)).expect("the file");
    assert!(now == kept, "it replaced the file");
    assert!(scene.app.document_state.project_writes.is_empty());
}

/// The switch landed before it was sent, so it waits for the reload only.
#[test]
fn an_overwriting_generate_that_waited_on_one_branch_replaces_its_file() {
    let mut scene = scene_for(REGENERATE);
    let reloads = switch(&mut scene);

    let asked = send_with(&mut scene, GENERATE, Some("overwrite=true"));

    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let outcome = scene.outcome(asked, reloads);
    answered(GENERATE, outcome);
    assert_eq!(written(&scene), [BLOCK_AFTER]);
}

/// The window's Generate for the project in view.
fn generate_in_window(scene: &mut Scene) -> Task<Message> {
    let asked = BlockDiagramSyncMsg::Requested {
        regenerate: false,
        apply: false,
    };
    let asked = Message::Project(ProjectMsg::BlockDiagramSync(asked));
    scene.app.update(asked)
}

#[test]
fn a_generate_of_the_window_waits_and_writes_the_new_branch() {
    let mut scene = diagram_scene();
    let reloads = switch(&mut scene);

    let run = generate_in_window(&mut scene);
    assert!(scene.is_waiting(), "it did not wait");
    scene.settle(reloads);
    scene.settle(run);

    assert_eq!(written(&scene), [BLOCK_AFTER]);
}

#[test]
fn a_generate_of_the_window_whose_project_changed_reads_again_before_it_writes() {
    let mut scene = diagram_scene();
    let run = generate_in_window(&mut scene);
    let read = brought_by(run);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(written(&scene).is_empty(), "{:?}", written(&scene));
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(written(&scene), [BLOCK_AFTER]);
    assert!(scene.app.document_state.project_writes.is_empty());
}

/// The file was written in one state, so a switch after that starts nothing.
#[test]
fn a_generate_of_the_window_that_wrote_its_file_does_not_run_again() {
    let mut scene = diagram_scene();
    let run = generate_in_window(&mut scene);
    let write = scene.step(run);
    let ended = brought_by(write);
    let reloads = switch(&mut scene);

    let left = scene.report(ended);

    assert!(!scene.is_waiting(), "it reads again");
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(written(&scene), [BLOCK_BEFORE]);
}

fn press_resync(scene: &mut Scene, path: &Path) -> Task<Message> {
    scene.app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event: TabEvent::ResyncPressed,
    }))
}

fn is_resyncing(scene: &Scene, path: &Path) -> bool {
    let tab = scene.app.open_diagram_view(path).expect("the tab is open");
    tab.sync.resyncing
}

#[test]
fn a_resync_waits_for_the_reload_and_merges_the_new_branch() {
    let (mut scene, path) = tab_scene();
    let reloads = switch(&mut scene);

    let run = press_resync(&mut scene, &path);
    assert!(scene.is_waiting(), "it did not wait");
    assert!(is_resyncing(&scene, &path), "the tab does not show it");
    scene.settle(reloads);
    scene.settle(run);

    assert_eq!(drawn(&scene, &path), [BLOCK_AFTER]);
    assert!(!is_resyncing(&scene, &path));
}

/// Without its tab the run would write the file.
#[test]
fn a_resync_whose_tab_closed_while_it_waited_writes_nothing() {
    let (mut scene, path) = tab_scene();
    std::fs::write(&path, "theirs").expect("a file there");
    let reloads = switch(&mut scene);
    let run = press_resync(&mut scene, &path);

    scene.app.document_state.drop_block_diagram(&path);
    scene.settle(reloads);
    scene.settle(run);

    assert_eq!(std::fs::read(&path).expect("kept"), b"theirs");
    assert!(!scene.is_waiting());
}

#[test]
fn a_resync_whose_project_changed_while_it_read_reads_again() {
    let (mut scene, path) = tab_scene();
    let run = press_resync(&mut scene, &path);
    let read = brought_by(run);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(
        drawn(&scene, &path).is_empty(),
        "{:?}",
        drawn(&scene, &path)
    );
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(drawn(&scene, &path), [BLOCK_AFTER]);
    assert!(!is_resyncing(&scene, &path));
}

/// Dropped by the checkout, it would leave the tab at "re-syncing".
#[test]
fn a_resync_whose_read_lands_during_a_checkout_ends_after_it() {
    let (mut scene, path) = tab_scene();
    let run = press_resync(&mut scene, &path);
    scene.begin_switch();

    let left = scene.step(run);
    let landed = land_root_switch(&mut scene);
    scene.settle(landed);
    scene.settle(left);

    assert_eq!(drawn(&scene, &path), [BLOCK_AFTER]);
    assert!(!is_resyncing(&scene, &path));
}

/// The sync check ran: the tab lists the block of the branch left.
fn listed_scene() -> (Scene, PathBuf) {
    let (mut scene, path) = tab_scene();
    let check = scene.app.check_block_diagram_sync(&path);
    scene.settle(check);
    assert_eq!(listed(&scene, &path), [BLOCK_BEFORE]);
    (scene, path)
}

/// The blocks the listed changes of the tab add.
fn listed(scene: &Scene, path: &Path) -> Vec<String> {
    let tab = scene.app.open_diagram_view(path).expect("the tab is open");
    if tab.sync.changes.is_empty() {
        return Vec::new();
    }
    let derived = tab.sync.derived.as_ref().expect("what the check read");
    derived.blocks.iter().map(|b| b.name.clone()).collect()
}

/// The Re-sync merged nothing and does not run again behind the person.
fn assert_resync_refused(scene: &Scene, path: &Path, mark: Option<u64>) {
    assert!(!scene.is_waiting(), "it waits to merge other changes");
    let blocks = drawn(scene, path);
    assert!(blocks.is_empty(), "{blocks:?}");
    assert!(!is_resyncing(scene, path));
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
}

/// With no time to wait, a Re-sync that waited would be refused.
#[test]
fn a_resync_of_listed_changes_with_no_switch_merges_them() {
    let (mut scene, path) = listed_scene();
    scene.app.agent.read_wait = Duration::ZERO;

    let run = press_resync(&mut scene, &path);
    scene.settle(run);

    assert_eq!(drawn(&scene, &path), [BLOCK_BEFORE]);
}

#[test]
fn a_resync_of_changes_listed_before_a_switch_is_refused_and_lists_the_new_ones() {
    let (mut scene, path) = listed_scene();
    let shown = scene.app.diagram_view_mut(&path).sync.clone();
    let reloads = switch(&mut scene);
    scene.settle(reloads);
    // The tab still shows the list, whether or not a check ran since.
    scene.app.diagram_view_mut(&path).sync = shown;
    let mark = newest_entry_id();

    let run = press_resync(&mut scene, &path);

    assert_resync_refused(&scene, &path, mark);
    scene.settle(run);
    assert_eq!(listed(&scene, &path), [BLOCK_AFTER]);
    // The person sees the new list and presses again.
    let run = press_resync(&mut scene, &path);
    scene.settle(run);
    assert_eq!(drawn(&scene, &path), [BLOCK_AFTER]);
}

#[test]
fn a_resync_of_listed_changes_does_not_wait_for_a_reload() {
    let (mut scene, path) = listed_scene();
    let _reloads = switch(&mut scene);
    let mark = newest_entry_id();

    let _check = press_resync(&mut scene, &path);

    assert_resync_refused(&scene, &path, mark);
}

#[test]
fn a_resync_of_listed_changes_whose_project_changed_while_it_read_is_refused() {
    let (mut scene, path) = listed_scene();
    let run = press_resync(&mut scene, &path);
    let read = brought_by(run);
    let _reloads = switch(&mut scene);
    let mark = newest_entry_id();

    let _check = scene.report(read);

    assert_resync_refused(&scene, &path, mark);
}

#[test]
fn a_resync_beside_a_sheet_left_behind_changes_nothing_and_says_why() {
    let (mut scene, path) = tab_scene();
    let reloads = switch(&mut scene);
    leave_root_behind(&mut scene, reloads);
    let mark = newest_entry_id();

    let run = press_resync(&mut scene, &path);
    scene.settle(run);

    assert!(
        drawn(&scene, &path).is_empty(),
        "{:?}",
        drawn(&scene, &path)
    );
    assert!(!is_resyncing(&scene, &path));
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
}
