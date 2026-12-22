//! #4078 part (b): a pick marker and a command's group. A run's net-class
//! steps fold into one step of its group, which keeps the newest step's id;
//! a marker that names an older, folded step is dead and never moves
//! another step, and the group moves as one from the Net Classes panel.

use super::*;

/// A command client's run picked a net class on the sheet and then added a
/// class: two steps of the project's net-class history, folded by its group
/// into one step with the newer id. The sheet's marker names the older id,
/// so it is dead: Ctrl+Z on the sheet passes it and moves nothing (never
/// the group's step), and the panel's Undo takes the whole group back.
/// Fails on b793564e2: a run that stepped only a project history gets no
/// group there.
#[test]
fn a_marker_of_an_older_folded_step_never_moves_another_step() {
    let (mut app, _symbol) = app_with_sheet();
    let mark = signex_engine::step_mark();
    pick(&mut app, "GND", Some("Power"));
    panel(&mut app, NetClassMsg::Add);
    assert_eq!(class_count(&app), 2);
    let group = app.document_state.group_steps_after(mark);
    let group = group.expect("the run's project steps get a group");
    let project = app.document_state.projects[0].id;
    let history = &app.document_state.net_class_history[&project];
    assert_eq!(history.next_undo_group(), Some(group));
    assert_eq!(history.group_step_ids(group).len(), 1, "folded into one");
    let record = &app.document_state.undo_groups[&group];
    let picks = &record.pick_sheets;
    assert!(picks.is_empty(), "the marker names no step of it");

    let moved = app.undo_active_sheet();
    assert!(!moved, "the marker is dead: nothing moves");
    assert_eq!(nets(&app), ["GND"], "the pick stays");
    assert_eq!(class_count(&app), 2, "the added class stays");

    panel(&mut app, NetClassMsg::Undo);
    let nets = nets(&app);
    assert!(nets.is_empty(), "the group's Undo takes the pick back");
    assert_eq!(class_count(&app), 1, "and the added class");
    let history = &app.document_state.net_class_history[&project];
    assert_eq!(history.next_redo_group(), Some(group), "one step to redo");
}
