//! A copy that keeps or resets its designators needs one document of the
//! branch the files are of: the sheet it lands on (#4445). It waits while that
//! sheet is read again, and is refused while it stays as it was before the
//! switch. The other sheets of the project hold nothing back.

use std::time::Duration;

use iced::Task;
use signex_types::reuse::ReuseKind;

use super::super::{OPEN, Scene, refused, write_sheet};
use super::{BLOCK, click, edit, in_view, open_array, page, place_block, scene, send, switch};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{EditMsg, ImagesMsg, Message, PlacementExtrasMsg};
use crate::diagnostics::newest_entry_id;
use crate::keymap::AppCommandId;
use crate::panels::command_log::{CommandLogMsg, LogOutcome, LogRow};
use crate::paste_array::PasteArrayMsg;
use crate::paste_prefs::PasteDesignators;

/// The rules that need no other sheet, and what each makes of a copied R1.
const OWN_SHEET_ONLY: [(PasteDesignators, &str); 2] = [
    (PasteDesignators::Keep, "R1"),
    (PasteDesignators::Reset, "R?"),
];

fn scene_with(mode: PasteDesignators) -> Scene {
    let mut scene = scene();
    scene.app.document_state.settings.paste_designators = mode;
    scene
}

/// The other branch has R7 on the sheet in view; its reload has not run.
fn switch_in_view(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, page(0xa4445, "R7"));
    scene.land_switch(&[OPEN])
}

/// The sheet in view has unsaved edits, so the switch does not read it again.
fn switch_past_unsaved_edits(scene: &mut Scene) {
    let path = scene.folder.join(OPEN);
    scene.app.document_state.mark_document_dirty(&path);
    let _other_work = switch_in_view(scene);
}

/// The user picks the block file with the one part `reference`.
fn pick_block(scene: &mut Scene, reference: &str) -> Task<Message> {
    write_sheet(&scene.folder, BLOCK, page(0xd4445, reference));
    let picked = PlacementExtrasMsg::DesignBlockPicked(Some(scene.folder.join(BLOCK)));
    edit(scene, EditMsg::Extras(picked))
}

#[test]
fn a_duplicate_waits_for_the_sheet_it_lands_on() {
    for (mode, copied) in OWN_SHEET_ONLY {
        let mut scene = scene_with(mode);
        let reloads = switch_in_view(&mut scene);

        let copy = edit(&mut scene, EditMsg::Duplicate);

        assert!(scene.is_waiting(), "{mode:?} did not wait");
        assert_eq!(in_view(&scene), ["R1"], "{mode:?}");
        scene.settle(reloads);
        scene.settle(copy);
        assert_eq!(in_view(&scene), ["R7", copied], "{mode:?}");
    }
}

#[test]
fn a_duplicate_with_no_time_left_changes_nothing_and_names_its_sheet() {
    for (mode, _) in OWN_SHEET_ONLY {
        let mut scene = scene_with(mode);
        scene.app.agent.read_wait = Duration::ZERO;
        let mark = newest_entry_id();
        let _reloads = switch_in_view(&mut scene);

        let copy = edit(&mut scene, EditMsg::Duplicate);
        scene.settle(copy);

        assert_eq!(in_view(&scene), ["R1"], "{mode:?}");
        assert!(scene.has_said_nothing_was_changed(mark, OPEN), "{mode:?}");
    }
}

#[test]
fn a_duplicate_onto_a_sheet_of_the_branch_before_is_refused_at_once() {
    for (mode, _) in OWN_SHEET_ONLY {
        let mut scene = scene_with(mode);
        let mark = newest_entry_id();
        switch_past_unsaved_edits(&mut scene);

        let copy = edit(&mut scene, EditMsg::Duplicate);

        assert!(!scene.is_waiting(), "{mode:?}");
        scene.settle(copy);
        assert_eq!(in_view(&scene), ["R1"], "{mode:?}");
        assert!(scene.has_said_nothing_was_changed(mark, OPEN), "{mode:?}");
    }
}

/// The stamp was on the cursor before the switch.
#[test]
fn a_stamp_is_not_placed_while_its_sheet_is_read_again() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let armed = edit(&mut scene, EditMsg::RubberStampCopy);
    scene.settle(armed);
    let mark = newest_entry_id();
    let _reloads = switch_in_view(&mut scene);

    let _ = click(&mut scene);

    assert_eq!(in_view(&scene), ["R1"]);
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
}

/// The dialog chose Keep before the switch.
#[test]
fn a_paste_array_is_not_placed_while_its_sheet_is_read_again() {
    let mut scene = scene();
    open_array(&mut scene);
    let keep = PasteArrayMsg::DesignatorsChosen(PasteDesignators::Keep);
    let _ = edit(&mut scene, EditMsg::PasteArray(keep));
    let mark = newest_entry_id();
    let _reloads = switch_in_view(&mut scene);

    let _ = edit(&mut scene, EditMsg::PasteArray(PasteArrayMsg::ApplyPressed));

    assert_eq!(in_view(&scene), ["R1"]);
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
}

#[test]
fn a_design_block_on_the_cursor_waits_for_the_sheet_it_lands_on() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let reloads = switch_in_view(&mut scene);

    let read = pick_block(&mut scene, "R1");

    assert!(scene.is_waiting(), "it did not wait");
    scene.settle(reloads);
    scene.settle(read);
    let _ = click(&mut scene);
    assert_eq!(in_view(&scene), ["R7", "R1"]);
}

#[test]
fn a_design_block_placed_by_command_is_refused_while_its_sheet_is_behind() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let _reloads = switch_in_view(&mut scene);

    let asked = place_block(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let text = refused("place_design_block", outcome);
    assert!(text.contains("is still being read again"), "{text}");
    assert!(text.contains(OPEN), "{text}");
    assert_eq!(in_view(&scene), ["R1"]);
}

#[test]
fn a_design_block_goes_on_while_only_another_sheet_is_behind() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let _reloads = switch(&mut scene);

    let read = pick_block(&mut scene, "R9");
    assert!(!scene.is_waiting(), "it waited");
    scene.settle(read);
    let _ = click(&mut scene);
    assert_eq!(in_view(&scene), ["R1", "R9"], "on the cursor");

    let mut scene = scene_with(PasteDesignators::Keep);
    let _reloads = switch(&mut scene);
    let asked = place_block(&mut scene);
    let outcome = scene.outcome(asked, Task::none());
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(in_view(&scene), ["R1", "R1"], "by command");
}

/// Place the project's snippet `divider`, with the one part R9.
fn place_snippet(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    place_snippet_of(scene, "R9")
}

/// The same with the one part `reference`.
fn place_snippet_of(scene: &mut Scene, reference: &str) -> (CommandOutcome, Task<Message>) {
    let file = ReuseKind::Snippet.entry_path(&scene.folder, "divider");
    let folder = file.parent().expect("a folder").to_path_buf();
    let name = file.file_name().expect("a name").to_string_lossy();
    std::fs::create_dir_all(&folder).expect("the folder of the snippets");
    write_sheet(&folder, &name, page(0xd4445, reference));
    let operands = [
        "name=divider".to_string(),
        "at=80.01,80.01".to_string(),
        format!("document={}", scene.folder.join(OPEN).display()),
    ];
    send(scene, "place_snippet", &operands)
}

/// A command that places a part, sent in the scene.
type Placing = fn(&mut Scene) -> (CommandOutcome, Task<Message>);

/// R1 is on the sheet in view, R2 and R5 are on other sheets of the project.
#[test]
fn a_part_placed_by_command_is_numbered_by_the_rule_of_the_project() {
    let next_free = (PasteDesignators::NextFree, "R6");
    for (mode, placed) in [OWN_SHEET_ONLY[0], OWN_SHEET_ONLY[1], next_free] {
        let block: Placing = place_block;
        let snippet: Placing = |scene| place_snippet_of(scene, "R1");
        for place in [block, snippet] {
            let mut scene = scene_with(mode);
            let asked = place(&mut scene);
            let outcome = scene.outcome(asked, Task::none());
            let is_answered = matches!(outcome, CommandOutcome::Answered(_));
            assert!(is_answered, "{mode:?}: {outcome:?}");
            assert_eq!(in_view(&scene), ["R1", placed], "{mode:?}");
        }
    }
}

#[test]
fn a_snippet_placed_by_command_is_refused_only_while_its_own_sheet_is_behind() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let _reloads = switch_in_view(&mut scene);
    let asked = place_snippet(&mut scene);
    let outcome = scene.outcome(asked, Task::none());
    let text = refused("place_snippet", outcome);
    assert!(text.contains("is still being read again"), "{text}");
    assert!(text.contains(OPEN), "{text}");
    assert_eq!(in_view(&scene), ["R1"]);

    let mut scene = scene_with(PasteDesignators::Keep);
    let _reloads = switch(&mut scene);
    let asked = place_snippet(&mut scene);
    let outcome = scene.outcome(asked, Task::none());
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(in_view(&scene), ["R1", "R9"]);
}

/// Duplicate R1, undo it, and return the row of the command log.
fn logged_duplicate(scene: &mut Scene) -> u64 {
    let command = AppCommandId::new("duplicate").expect("a catalog id");
    let (_, work) = (scene.app).dispatch_command_reporting(&command, CommandArgs::none(), None);
    scene.settle(work);
    assert_eq!(in_view(scene), ["R1", "R1"], "the first copy");
    let seq = newest_row(scene).seq;
    assert!(scene.app.apply_engine_undo(false));
    seq
}

fn newest_row(scene: &Scene) -> LogRow {
    let mut rows = scene.app.ui_state.command_log.log.rows();
    rows.next_back().expect("a row").clone()
}

#[test]
fn a_replayed_duplicate_is_refused_only_while_its_own_sheet_is_behind() {
    let mut scene = scene_with(PasteDesignators::Keep);
    let seq = logged_duplicate(&mut scene);
    let _reloads = switch_in_view(&mut scene);
    let work = (scene.app).handle_command_log_message(CommandLogMsg::ReplayRequested(seq));
    scene.settle(work);
    assert_eq!(in_view(&scene), ["R1"]);
    let LogOutcome::Failed(why) = newest_row(&scene).outcome else {
        panic!("the replay was not refused");
    };
    assert!(why.contains("Nothing was changed"), "{why}");
    assert!(why.contains(OPEN), "{why}");

    let mut scene = scene_with(PasteDesignators::Keep);
    let seq = logged_duplicate(&mut scene);
    let _reloads = switch(&mut scene);
    let work = (scene.app).handle_command_log_message(CommandLogMsg::ReplayRequested(seq));
    scene.settle(work);
    assert_eq!(in_view(&scene), ["R1", "R1"]);
}

/// It has no designator. The click that is refused leaves it on the cursor.
#[test]
fn a_picture_on_the_cursor_lands_once_its_sheet_was_read_again() {
    let mut scene = scene();
    let picture = scene.folder.join("mark.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="4" height="2"/></svg>"#;
    std::fs::write(&picture, svg).expect("write the picture");
    let picked = ImagesMsg::FilePicked(Some(picture));
    let read = edit(&mut scene, EditMsg::Images(picked));
    scene.settle(read);
    assert!(scene.app.interaction_state.placement.is_some());
    let mark = newest_entry_id();
    let reloads = switch_in_view(&mut scene);

    let _ = click(&mut scene);
    assert_eq!(drawings(&scene), 0, "it landed on the sheet of before");
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
    assert!(scene.app.interaction_state.placement.is_some());

    scene.settle(reloads);
    assert_eq!(in_view(&scene), ["R7"], "the sheet was read again");
    let _ = click(&mut scene);
    assert_eq!(drawings(&scene), 1);
}

fn drawings(scene: &Scene) -> usize {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    engine.document().drawings.len()
}

/// Keep unless taken counts every sheet: R30 is free until the other branch
/// brings one on the sheet behind.
#[test]
fn keep_unless_taken_waits_for_the_other_sheets_and_sees_what_they_use() {
    let mut scene = scene_with(PasteDesignators::KeepIfFree);
    let read = pick_block(&mut scene, "R30");
    scene.settle(read);
    let _ = click(&mut scene);
    assert_eq!(in_view(&scene), ["R1", "R30"], "with no switch");

    let mut scene = scene_with(PasteDesignators::KeepIfFree);
    let reloads = switch(&mut scene);
    let read = pick_block(&mut scene, "R30");
    assert!(scene.is_waiting(), "it did not wait");
    scene.settle(reloads);
    scene.settle(read);
    let _ = click(&mut scene);
    assert_eq!(in_view(&scene), ["R1", "R31"], "after the switch");
}
