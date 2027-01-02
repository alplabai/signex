//! A copy that takes its designator from the numbers in use takes them from
//! one state of the project (#4445): Duplicate, a rubber stamp, Paste Array, a
//! design block, and a new sheet made from a template. One that keeps or
//! resets its designators needs only the sheet it lands on ([`own_sheet`]).

use std::path::PathBuf;
use std::time::Duration;

use iced::Task;
use signex_types::format::SnxSchematic;
use signex_types::reuse::ReuseKind;
use signex_types::schematic::{LibSymbol, SchematicSheet, SelectedItem, SelectedKind};

use super::numbering::{second_project, show};
use super::{CLOSED, OPEN, Scene, brought_by, refused, sheet, write_sheet};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::{
    EditMsg, Message, PasteIntent, PasteRequest, PlacementExtrasMsg, Signex, TabKind,
};
use crate::canvas::CanvasEvent;
use crate::diagnostics::newest_entry_id;
use crate::keymap::AppCommandId;
use crate::paste_array::PasteArrayMsg;
use crate::paste_prefs::PasteDesignators;

mod own_sheet;

/// A sheet open in a tab behind the one in view.
const BEHIND: &str = "behind.snxsch";
const BLOCK: &str = "block.snxsch";

/// A sheet with the one part `reference`, whose body it holds.
fn page(id: u128, reference: &str) -> SchematicSheet {
    let mut page = sheet(id, reference, ("Rail Load VIN", "1A"));
    let body: LibSymbol = serde_json::from_str(r#"{"id":"Device:U"}"#).expect("a body");
    page.lib_symbols.insert(body.id.clone(), body);
    page
}

fn behind(reference: &str) -> SchematicSheet {
    page(0xb4445, reference)
}

/// R1 on the sheet in view, R5 on an open sheet behind it, R2 in a file.
fn scene() -> Scene {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    let view = page(0xa4445, "R1");
    write_sheet(dir.path(), OPEN, view.clone());
    write_sheet(dir.path(), BEHIND, behind("R5"));
    write_sheet(dir.path(), CLOSED, page(0xc4445, "R2"));
    let mut scene = Scene::of(dir, &[OPEN, BEHIND, CLOSED], view);
    let path = scene.folder.join(BEHIND);
    let docs = &mut scene.app.document_state;
    open_with(docs, &path, behind("R5"));
    let mut tab = crate::test_adapter::boardless_tab(BEHIND, &path, TabKind::Schematic);
    tab.project_id = Some(docs.projects[0].id);
    docs.tabs.push(tab);
    docs.active_project = Some(docs.projects[0].id);
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    docs.settings.paste_designators = PasteDesignators::NextFree;
    select_part(&mut scene.app);
    scene
}

fn select_part(app: &mut Signex) {
    let engine = app.document_state.active_engine().expect("a sheet");
    let part = engine.document().symbols[0].uuid;
    let selected = vec![SelectedItem::new(part, SelectedKind::Symbol)];
    app.interaction_state.active_canvas_mut().selected = selected;
}

/// The other branch has R30 on the sheet behind; its reload has not run.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, BEHIND, behind("R30"));
    scene.land_switch(&[BEHIND])
}

fn edit(scene: &mut Scene, message: EditMsg) -> Task<Message> {
    scene.app.update(Message::Edit(message))
}

fn click(scene: &mut Scene) -> Task<Message> {
    scene.app.update(Message::CanvasEvent(CanvasEvent::Clicked {
        world_x: 80.0,
        world_y: 80.0,
    }))
}

/// The designators on the sheet in view.
fn in_view(scene: &Scene) -> Vec<String> {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    let symbols = engine.document().symbols.iter();
    symbols.map(|symbol| symbol.reference.clone()).collect()
}

#[test]
fn a_duplicate_waits_for_the_reload_and_takes_a_number_free_on_the_new_branch() {
    let mut scene = scene();
    let reloads = switch(&mut scene);

    let copy = edit(&mut scene, EditMsg::Duplicate);

    assert!(scene.is_waiting(), "it did not wait");
    assert_eq!(in_view(&scene), ["R1"]);
    scene.settle(reloads);
    scene.settle(copy);
    assert_eq!(in_view(&scene), ["R1", "R31"]);
}

/// The numbers were read, and the switch lands before they are used.
#[test]
fn a_duplicate_reads_the_numbers_again_after_a_switch() {
    let mut scene = scene();
    let copy = edit(&mut scene, EditMsg::Duplicate);
    let read = brought_by(copy);
    let reloads = switch(&mut scene);
    // The sheet that changed is closed again, so only the read knew of R5.
    scene.settle(reloads);
    (scene.app.document_state.engines).remove(&scene.folder.join(BEHIND));

    let again = scene.report(read);
    scene.settle(again);

    assert_eq!(in_view(&scene), ["R1", "R31"]);
}

#[test]
fn a_duplicate_with_no_time_left_is_refused_by_the_name_of_the_document() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let mark = newest_entry_id();
    let _reloads = switch(&mut scene);

    let copy = edit(&mut scene, EditMsg::Duplicate);
    scene.settle(copy);

    assert_eq!(in_view(&scene), ["R1"]);
    assert!(scene.has_said_nothing_was_changed(mark, BEHIND));
}

#[test]
fn a_duplicate_that_keeps_or_resets_its_designators_does_not_wait() {
    for (mode, copy) in [
        (PasteDesignators::Keep, "R1"),
        (PasteDesignators::Reset, "R?"),
    ] {
        let mut scene = scene();
        scene.app.document_state.settings.paste_designators = mode;
        let _reloads = switch(&mut scene);

        let _write = edit(&mut scene, EditMsg::Duplicate);

        assert!(!scene.is_waiting(), "{mode:?}");
        assert_eq!(in_view(&scene), ["R1", copy], "{mode:?}");
    }
}

/// The stamp was on the cursor when the branch changed. Its click places
/// nothing and reads the numbers again; the next one places it.
#[test]
fn a_stamp_armed_before_a_switch_places_nothing_by_the_old_numbers() {
    let mut scene = scene();
    let armed = edit(&mut scene, EditMsg::RubberStampCopy);
    scene.settle(armed);
    let reloads = switch(&mut scene);
    scene.settle(reloads);

    let again = click(&mut scene);
    assert_eq!(in_view(&scene), ["R1"], "it used the old numbers");
    scene.settle(again);
    let _ = click(&mut scene);

    assert_eq!(in_view(&scene), ["R1", "R31"]);
}

/// With no time to wait, a copy that waited would be refused.
#[test]
fn with_no_switch_no_copy_waits() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;

    let copy = edit(&mut scene, EditMsg::Duplicate);
    assert!(!scene.is_waiting());
    scene.settle(copy);

    assert_eq!(in_view(&scene), ["R1", "R6"]);
}

/// The Paste Array dialog, open for two copies, with its numbers read.
fn open_array(scene: &mut Scene) {
    let copied = edit(scene, EditMsg::Copy);
    scene.settle(copied);
    let asked = edit(scene, EditMsg::PasteArrayRequested);
    let read = brought_by(asked);
    for message in read {
        if matches!(message, Message::Edit(EditMsg::PasteCountersSeeded { .. })) {
            let _clipboard = scene.app.update(message);
        }
    }
    let request = PasteRequest {
        intent: PasteIntent::Array,
        epoch: scene.app.interaction_state.placement_epoch,
        path: scene.app.document_state.active_path.clone(),
        dialog: 0,
        from_agent: false,
    };
    let text = None;
    let _ = edit(scene, EditMsg::PasteTextRead { request, text });
    let count = PasteArrayMsg::CountChanged("2".to_string());
    let _ = edit(scene, EditMsg::PasteArray(count));
    assert!(scene.app.ui_state.paste_array.is_some(), "the dialog");
}

#[test]
fn a_paste_array_opened_before_a_switch_reads_the_numbers_again() {
    let mut scene = scene();
    open_array(&mut scene);
    let reloads = switch(&mut scene);
    scene.settle(reloads);

    let again = edit(&mut scene, EditMsg::PasteArray(PasteArrayMsg::ApplyPressed));
    assert_eq!(in_view(&scene), ["R1"], "it used the old numbers");
    scene.settle(again);
    let _ = edit(&mut scene, EditMsg::PasteArray(PasteArrayMsg::ApplyPressed));

    assert_eq!(in_view(&scene), ["R1", "R31", "R32"]);
}

/// The file of a design block with the one part R1.
fn block(scene: &Scene) -> PathBuf {
    write_sheet(&scene.folder, BLOCK, page(0xd4445, "R1"));
    scene.folder.join(BLOCK)
}

#[test]
fn a_design_block_on_the_cursor_waits_for_the_reload() {
    let mut scene = scene();
    let file = block(&scene);
    let reloads = switch(&mut scene);

    let picked = PlacementExtrasMsg::DesignBlockPicked(Some(file));
    let read = edit(&mut scene, EditMsg::Extras(picked));

    assert!(scene.is_waiting(), "it did not wait");
    scene.settle(reloads);
    scene.settle(read);
    let _ = click(&mut scene);
    assert_eq!(in_view(&scene), ["R1", "R31"]);
}

fn send(scene: &mut Scene, id: &str, operands: &[String]) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    scene.app.run_operands(&command, &args)
}

fn place_block(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    let file = block(scene);
    let operands = [
        format!("path={}", file.display()),
        "at=80.01,80.01".to_string(),
        format!("document={}", scene.folder.join(OPEN).display()),
    ];
    send(scene, "place_design_block", &operands)
}

/// R5 is on another sheet of the project.
#[test]
fn a_design_block_placed_by_command_counts_the_numbers_of_every_sheet() {
    let mut scene = scene();
    let asked = place_block(&mut scene);

    let outcome = scene.outcome(asked, Task::none());

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(in_view(&scene), ["R1", "R6"]);
}

/// It names a point, read on the branch before.
#[test]
fn a_design_block_placed_by_command_is_refused_before_the_reload() {
    let mut scene = scene();
    let _reloads = switch(&mut scene);

    let asked = place_block(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let text = refused("place_design_block", outcome);
    assert!(text.contains("is still being read again"), "{text}");
    assert_eq!(in_view(&scene), ["R1"]);
}

/// Ask for the sheet `New.snxsch` from a template with the one part R1. The
/// task lists the templates; the command runs once that landed.
fn sheet_from_template(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    let file = ReuseKind::SheetTemplate.entry_path(&scene.folder, "Stage");
    let folder = file.parent().expect("a folder").to_path_buf();
    let name = file.file_name().expect("a name").to_string_lossy();
    std::fs::create_dir_all(&folder).expect("the folder of the templates");
    write_sheet(&folder, &name, page(0xe4445, "R1"));
    let operands = ["name=New".to_string(), "template=Stage".to_string()];
    send(scene, "new_schematic_sheet", &operands)
}

#[test]
fn a_sheet_from_a_template_waits_for_the_reload() {
    let mut scene = scene();
    let reloads = switch(&mut scene);

    let (asked, listing) = sheet_from_template(&mut scene);
    let left = scene.step(listing);

    assert!(scene.is_waiting(), "it did not wait");
    let file = scene.folder.join("New.snxsch");
    assert!(!file.exists(), "it was made before the reload");
    let outcome = scene.outcome((asked, left), reloads);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let text = std::fs::read_to_string(file).expect("the sheet");
    let made = SnxSchematic::parse(&text).expect("a sheet").sheet;
    assert_eq!(made.symbols[0].reference, "R31");
}

/// Another project comes into view while the templates are listed, or after
/// that while the command waits for the reload.
#[test]
fn a_sheet_that_waited_is_made_in_the_project_it_was_asked_for() {
    for is_listing in [true, false] {
        let mut scene = scene();
        let other = tempfile::tempdir().expect("a folder");
        let second = second_project(&mut scene, other.path(), "other.snxsch".into());
        let second_id = second.id;
        scene.app.document_state.projects.push(second);
        let reloads = switch(&mut scene);
        let shown = other.path().join("other.snxsch");
        let sheet = page(0xf4445, "R7");

        let (asked, mut left) = sheet_from_template(&mut scene);
        if is_listing {
            show(&mut scene, &shown, sheet, Some(second_id));
            left = scene.step(left);
            assert!(scene.is_waiting(), "it did not wait, listing");
        } else {
            left = scene.step(left);
            assert!(scene.is_waiting(), "it did not wait");
            show(&mut scene, &shown, sheet, Some(second_id));
        }
        let outcome = scene.outcome((asked, left), reloads);

        let what = format!("listing: {is_listing}");
        assert!(
            matches!(outcome, CommandOutcome::Ran),
            "{what}: {outcome:?}"
        );
        let made = scene.folder.join("New.snxsch");
        assert!(made.exists(), "{what}: it is not there");
        assert!(
            !other.path().join("New.snxsch").exists(),
            "{what}: the other project has it"
        );
    }
}

/// Ask for a sheet from a template, then bring another project into view while
/// the templates are listed. The second value is the folder of that project.
fn asked_with_another_project_in_view(
    scene: &mut Scene,
) -> ((CommandOutcome, Task<Message>), tempfile::TempDir) {
    let other = tempfile::tempdir().expect("a folder");
    let second = second_project(scene, other.path(), "other.snxsch".into());
    let second_id = second.id;
    scene.app.document_state.projects.push(second);
    let asked = sheet_from_template(scene);
    let shown = other.path().join("other.snxsch");
    show(scene, &shown, page(0xf4445, "R7"), Some(second_id));
    (asked, other)
}

/// A branch switch that changed the file of a project opens it again under a
/// new id.
#[test]
fn a_sheet_is_made_in_its_project_opened_again_while_the_templates_were_listed() {
    let mut scene = scene();
    let (asked, other) = asked_with_another_project_in_view(&mut scene);
    let docs = &mut scene.app.document_state;
    let before = docs.projects[0].id;
    let reopened = docs.mint_project_id();
    docs.projects[0].id = reopened;
    for tab in &mut docs.tabs {
        if tab.project_id == Some(before) {
            tab.project_id = Some(reopened);
        }
    }

    let outcome = scene.outcome(asked, Task::none());

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(scene.folder.join("New.snxsch").exists(), "it is not there");
    let elsewhere = other.path().join("New.snxsch");
    assert!(!elsewhere.exists(), "the other project has it");
}

#[test]
fn a_sheet_for_a_project_closed_while_the_templates_were_listed_is_refused() {
    let mut scene = scene();
    let (asked, other) = asked_with_another_project_in_view(&mut scene);
    scene.app.document_state.projects.remove(0);

    let outcome = scene.outcome(asked, Task::none());

    let text = refused("new_schematic_sheet", outcome);
    assert!(text.contains("the project is no longer open"), "{text}");
    for folder in [scene.folder.as_path(), other.path()] {
        let made = folder.join("New.snxsch");
        assert!(!made.exists(), "{} was made", made.display());
    }
}

#[test]
fn a_sheet_from_a_template_with_no_time_left_is_not_made() {
    let mut scene = scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let asked = sheet_from_template(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let text = refused("new_schematic_sheet", outcome);
    assert!(text.contains("Nothing was changed"), "{text}");
    assert!(!scene.folder.join("New.snxsch").exists(), "it was made");
}
