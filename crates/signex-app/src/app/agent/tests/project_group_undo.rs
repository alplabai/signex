//! #4078: the person's Undo and Redo of a group take back its net classes
//! and design rules only with every sheet and board of the group. A sheet
//! whose step fails or a board that does not move leaves the project parts
//! as they are, with one Messages line naming that document; the project
//! file is not marked changed and is not listed as taken back. Each test
//! fails without the all-or-nothing condition in `step_board_undo_group`:
//! there, the project parts move whatever the documents did.

use std::path::Path;

use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_engine::{Command, NetClassCommand, UndoGroupId};
use signex_types::net_class::NetClass;
use signex_types::pcb::Point;

use super::project_group_revert::{app_with_project, doc, has_class};
use super::{app_in, call_settled, end_the_wire};
use crate::app::Signex;
use crate::app::undo_groups::{fail_next_sheet_run, stop_next_board_run_after_one};

/// The project's net classes, design rules and router tool, as one value.
fn project_state(app: &Signex) -> String {
    let data = &app.document_state.projects[0].data;
    let router = data.router_tool_diameter();
    format!("{:?}", (&data.net_classes, &data.rules, router))
}

/// The groups of the next undo (`undo`, else redo) of the project's
/// net-class and rules histories.
fn project_tops(app: &Signex, undo: bool) -> (Option<UndoGroupId>, Option<UndoGroupId>) {
    let docs = &app.document_state;
    let id = docs.projects[0].id;
    let classes = &docs.net_class_history[&id];
    let rules = &docs.rules_history[&id];
    if undo {
        (classes.next_undo_group(), rules.next_undo_group())
    } else {
        (classes.next_redo_group(), rules.next_redo_group())
    }
}

/// The paper size of the sheet at `sheet`.
fn paper(app: &Signex, sheet: &Path) -> String {
    app.document_state.engines[sheet]
        .document()
        .paper_size
        .clone()
}

/// The Messages lines `step` writes.
fn messages(app: &mut Signex, step: impl FnOnce(&mut Signex)) -> Vec<String> {
    let caught = crate::diagnostics::Capture::begin();
    step(app);
    caught.finish().into_iter().map(|e| e.message).collect()
}

/// A command's group on `a` and `b` (A3 paper on each) and in the
/// project's net-class and rules histories (class HS, a 2.5 mm router
/// tool), with `b` walked first; the sheets and the project saved. The
/// group.
fn sheets_and_project_steps(app: &mut Signex, dir: &Path) -> UndoGroupId {
    let (a, b) = (dir.join("a.snxsch"), dir.join("b.snxsch"));
    let id = app.document_state.projects[0].id;
    let mark = signex_engine::step_mark();
    for sheet in [&a, &b] {
        let engine = app.document_state.engines.get_mut(sheet).expect("open");
        let paper = Command::SetPaperSize {
            paper_size: "A3".into(),
        };
        engine.execute(paper).expect("the sheet takes the step");
    }
    let docs = &mut app.document_state;
    let history = docs.net_class_history.entry(id).or_default();
    let added = NetClassCommand::Add {
        class: NetClass::named("HS"),
    };
    let classes = &mut docs.projects[0].data.net_classes;
    history.apply(classes, added).expect("a class step");
    let mut state = app.rule_state_of(id).expect("the rules");
    state.router_tool_diameter = Some(2.5);
    let stepped = app.replace_rule_state_of(id, state, true);
    stepped.expect("a rules step");
    let group = (app.document_state.group_steps_after(mark)).expect("the run's group");
    let record = (app.document_state.undo_groups.get_mut(&group)).expect("a record");
    assert_eq!(record.live.len(), 2, "both sheets hold the group");
    record.live = vec![b.clone(), a.clone()];
    let members = (record.classes.clone(), record.rules.clone());
    assert_eq!(members, (vec![id], vec![id]), "with the project parts");
    for path in [&a, &b, &dir.join("P.snxprj")] {
        app.document_state.mark_document_clean(path);
    }
    assert!(has_class(app, "HS"));
    group
}

/// A sheet whose step fails on the person's Undo keeps the group's net
/// classes and design rules where they are: the class and rules steps stay
/// next to undo, one Messages line names the sheet, the project is not
/// marked changed and the group's record does not list the project file.
/// The sheet that went back stays so, as before. Nothing is stuck: once it
/// comes again, the next Undo takes the whole group back.
#[test]
fn a_sheet_that_cannot_go_back_keeps_the_groups_net_classes_and_rules() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let before_run = project_state(&app);
    let group = sheets_and_project_steps(&mut app, dir.path());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let prj = dir.path().join("P.snxprj");
    let after_run = project_state(&app);

    fail_next_sheet_run();
    let lines = messages(&mut app, |app| {
        assert!(app.step_board_undo_group(group, true), "the Undo ran");
    });
    assert!(has_class(&app, "HS"), "the net class stays");
    assert_eq!(project_state(&app), after_run, "classes and rules stay");
    assert_eq!(project_tops(&app, true), (Some(group), Some(group)));
    let docs = &app.document_state;
    assert!(!docs.is_document_dirty(&prj), "the project is not changed");
    let left = "The net classes and design rules of the command were left as they are because b.snxsch could not go back.";
    assert!(lines.iter().any(|l| l == left), "{lines:?}");
    // Redo, then Undo, still reaches the group: no "by hand" words.
    assert!(!lines.iter().any(|l| l.contains("by hand")), "{lines:?}");
    let named = |l: &String| l.starts_with("Undone") && l.contains("net classes");
    assert!(!lines.iter().any(named), "{lines:?}");
    assert_eq!(
        (paper(&app, &a), paper(&app, &b)),
        ("A4".into(), "A3".into())
    );
    let record = &app.document_state.undo_groups[&group];
    assert_eq!(record.undone, vec![a.clone()], "without the project file");

    assert!(app.step_board_undo_group(group, false), "a came again");
    assert!(app.step_board_undo_group(group, true), "the whole group");
    assert!(!has_class(&app, "HS"));
    assert_eq!(
        project_state(&app),
        before_run,
        "classes and rules went back"
    );
    assert_eq!(
        (paper(&app, &a), paper(&app, &b)),
        ("A4".into(), "A4".into())
    );
}

/// A board whose rollback fails on the person's Undo of an Update PCB
/// group keeps the group's net classes and design rules where they are,
/// and the project is not marked changed. The failed rollback forgets only
/// the board's save point: the board keeps its step and the group, so the
/// one Messages line names the board without the "by hand" words, and a
/// second Undo takes the whole group back, the board and the project's
/// net classes and rules as they were before the command.
#[test]
fn a_board_whose_rollback_failed_keeps_the_groups_net_classes_and_rules_and_a_second_undo_takes_the_group_back()
 {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_project(dir.path(), true);
    let board = dir.path().join("demo.snxpcb");
    let board_before = app.document_state.pcb_board(&board).cloned();
    let board_before = board_before.expect("the board is open");
    let project_before = project_state(&app);
    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reply = call_settled(&mut app, "update_pcb_from_schematic", args);
    let group = reply["data"]["group"].as_u64().expect("a group");
    let group = UndoGroupId::new(group);
    assert!(has_class(&app, "HS"), "the class was written: {reply}");
    let prj = dir.path().join("demo.snxprj");
    app.document_state.mark_document_clean(&prj);
    assert!(!app.document_state.is_document_dirty(&prj));
    let after_run = project_state(&app);
    assert_ne!(after_run, project_before, "the run changed the project");
    let engine = app.document_state.board_engine_mut(&board);
    engine.expect("the board is open").fail_next_rollback();

    let lines = messages(&mut app, |app| {
        assert!(app.step_board_undo_group(group, true), "the Undo ran");
    });
    assert!(has_class(&app, "HS"), "the net class stays");
    assert_eq!(project_state(&app), after_run, "classes and rules stay");
    assert_eq!(project_tops(&app, true), (Some(group), Some(group)));
    assert!(!app.document_state.is_document_dirty(&prj), "not changed");
    let wide = app.document_state.undo_groups[&group].wide();
    let left = format!(
        "The net classes and design rules of the {wide} were left as they are because demo.snxpcb could not go back."
    );
    assert!(lines.contains(&left), "{left:?} in {lines:?}");
    let by_hand = |l: &String| l.contains("can now only be changed by hand");
    assert!(!lines.iter().any(by_hand), "{lines:?}");
    let engine = app.document_state.board_engine(&board).expect("open");
    assert!(engine.holds_group(group), "the board keeps the group");

    assert!(
        app.step_board_undo_group(group, true),
        "a second Undo takes the group back"
    );
    assert!(!has_class(&app, "HS"), "the net class went back");
    assert_eq!(project_state(&app), project_before, "classes and rules");
    let board_now = app.document_state.pcb_board(&board).expect("open");
    assert!(*board_now == board_before, "the board is as before the run");
    assert_eq!(project_tops(&app, false), (Some(group), Some(group)));
}

/// A board whose steps of an Update PCB group fell past its history limit
/// no longer holds the group: the person's Undo of the group is refused
/// with the out-of-reach line naming the board, nothing moves, and the
/// group's net classes and design rules stay where they are.
#[test]
fn a_board_whose_steps_fell_past_the_history_limit_refuses_the_group_undo_and_keeps_the_classes_and_rules()
 {
    use signex_i18n::RenderTranslatable as _;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_project(dir.path(), true);
    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reply = call_settled(&mut app, "update_pcb_from_schematic", args);
    let group = reply["data"]["group"].as_u64().expect("a group");
    let group = UndoGroupId::new(group);
    assert!(has_class(&app, "HS"), "the class was written: {reply}");
    let board = dir.path().join("demo.snxpcb");
    let engine = app.document_state.board_engine_mut(&board);
    let engine = engine.expect("the board is open");
    let footprint = engine.board().footprints[0].uuid;
    let lock = BoardCommand::SetFootprintLocked {
        footprint,
        locked: true,
    };
    engine.execute(lock).expect("the board takes a later step");
    engine.set_undo_depth(1);
    assert!(
        !engine.has_undo_group(group),
        "the group fell past the limit"
    );
    let after_run = project_state(&app);

    let lines = messages(&mut app, |app| {
        assert!(
            !app.step_board_undo_group(group, true),
            "the Undo is refused"
        );
    });
    let recorded = &app.document_state.undo_groups[&group];
    let refused = recorded
        .out_of_reach(true, std::slice::from_ref(&board))
        .render_en_us();
    assert!(refused.contains("demo.snxpcb"), "{refused}");
    let catalog = "was saved and closed, or no longer holds this step, so no sheet was changed.";
    assert!(refused.ends_with(catalog), "{refused}");
    let named = lines.iter().filter(|l| **l == refused).count();
    assert_eq!(named, 1, "{refused:?} in {lines:?}");
    assert!(!lines.iter().any(|l| l.contains("by hand")), "{lines:?}");
    assert!(has_class(&app, "HS"), "the net class stays");
    assert_eq!(project_state(&app), after_run, "classes and rules stay");
}

/// #4146: a group with two steps on one board whose Undo takes back the
/// first and stops before the second (a refused step) keeps the group's
/// net classes and design rules where they are: the board still holds part
/// of the group. One Messages line names the board, without the "by hand"
/// words (its history still holds the group), and the project is not
/// marked changed.
#[test]
fn a_board_that_goes_back_part_way_keeps_the_groups_net_classes_and_rules() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_project(dir.path(), true);
    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reply = call_settled(&mut app, "update_pcb_from_schematic", args);
    let group = reply["data"]["group"].as_u64().expect("a group");
    let group = UndoGroupId::new(group);
    let board = dir.path().join("demo.snxpcb");
    let engine = app.document_state.board_engine_mut(&board);
    let engine = engine.expect("the board is open");
    let outline = BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 10.0, y: 0.0 },
            Point { x: 10.0, y: 10.0 },
        ],
    };
    let revision = engine.revision();
    let second = engine.execute_grouped(vec![outline], "a second step", revision, group);
    second.expect("the board takes the second step");
    assert!(engine.undo_group_top_len(group) >= 2, "two board steps");
    let prj = dir.path().join("demo.snxprj");
    app.document_state.mark_document_clean(&prj);
    let after_run = project_state(&app);

    stop_next_board_run_after_one();
    let lines = messages(&mut app, |app| {
        assert!(app.step_board_undo_group(group, true), "the Undo ran");
    });
    let engine = app.document_state.board_engine(&board).expect("open");
    assert!(engine.has_undo_group(group), "the board keeps a step");
    assert!(has_class(&app, "HS"), "the net class stays");
    assert_eq!(project_state(&app), after_run, "classes and rules stay");
    assert_eq!(project_tops(&app, true), (Some(group), Some(group)));
    assert!(!app.document_state.is_document_dirty(&prj), "not changed");
    let left = |l: &String| {
        l.starts_with("The net classes and design rules of the ")
            && l.ends_with(" were left as they are because demo.snxpcb could not go back.")
    };
    assert!(lines.iter().any(left), "{lines:?}");
}

/// A sheet whose step fails on the person's Redo keeps the group's net
/// classes and design rules taken back: their steps stay next to redo, one
/// Messages line names the sheet and the project is not marked changed.
#[test]
fn a_sheet_that_cannot_come_again_keeps_the_groups_net_classes_and_rules_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let group = sheets_and_project_steps(&mut app, dir.path());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let prj = dir.path().join("P.snxprj");
    assert!(
        app.step_board_undo_group(group, true),
        "the group went back"
    );
    assert!(!has_class(&app, "HS"));
    app.document_state.mark_document_clean(&prj);
    let undone = project_state(&app);

    fail_next_sheet_run();
    let lines = messages(&mut app, |app| {
        assert!(app.step_board_undo_group(group, false), "the Redo ran");
    });
    assert!(!has_class(&app, "HS"), "the net class stays back");
    assert_eq!(project_state(&app), undone, "classes and rules stay back");
    assert_eq!(project_tops(&app, false), (Some(group), Some(group)));
    assert!(!app.document_state.is_document_dirty(&prj), "not changed");
    let left = "The net classes and design rules of the command were left as they are because b.snxsch could not come again.";
    assert!(lines.iter().any(|l| l == left), "{lines:?}");
    assert_eq!(
        (paper(&app, &a), paper(&app, &b)),
        ("A3".into(), "A4".into())
    );
}
