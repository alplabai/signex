//! #2587: the via plating thickness in the Finish sub-tab, and the finished
//! hole of the Via types table following the stack's plating, else the
//! project's fab profile's, else 0.025 mm.

use super::*;

/// The finished hole of the board's first via type, and its drill.
fn first_type(app: &Signex) -> (f64, f64) {
    let row = facts(app).via_types.first().cloned().expect("a via type");
    (row.drill_mm, row.finished_mm)
}

fn plating_of(app: &Signex, path: &Path) -> Option<f64> {
    board_of(app, path)
        .stackup
        .as_ref()
        .and_then(|s| s.finish.as_ref())
        .and_then(|f| f.plating_mm)
}

#[test]
fn a_typed_via_plating_is_one_step_and_moves_the_finished_hole() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    let shown = facts(&app).finish;
    assert!(!shown.plating_from_profile, "no project tier");
    assert_eq!(shown.plating_fallback_mm, 0.025);
    let (drill, finished) = first_type(&app);
    assert!((finished - (drill - 0.05)).abs() < 1e-9, "the default");

    finish(
        &mut app,
        FinishMsg::PlatingTyped {
            board: path.clone(),
            text: "0.035".into(),
        },
    );
    assert_eq!(facts(&app).finish.plating_draft.as_deref(), Some("0.035"));
    assert_eq!(plating_of(&app, &path), None, "typing applies nothing");
    finish(
        &mut app,
        FinishMsg::PlatingSubmitted {
            board: path.clone(),
        },
    );
    assert_eq!(plating_of(&app, &path), Some(0.035));
    assert_eq!(facts(&app).finish.plating_draft, None);
    let (drill, finished) = first_type(&app);
    assert!((finished - (drill - 0.07)).abs() < 1e-9, "the stack's");

    undo(&mut app);
    assert_eq!(plating_of(&app, &path), None, "one undo step");
}

#[test]
fn an_empty_plating_clears_the_boards_own_and_a_bad_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    let submit = |app: &mut Signex, text: &str| {
        finish(
            app,
            FinishMsg::PlatingTyped {
                board: path.clone(),
                text: text.into(),
            },
        );
        finish(
            app,
            FinishMsg::PlatingSubmitted {
                board: path.clone(),
            },
        );
    };
    submit(&mut app, "0.02");
    assert_eq!(plating_of(&app, &path), Some(0.02));
    submit(&mut app, "-0.01");
    assert_eq!(plating_of(&app, &path), Some(0.02), "not positive");
    submit(&mut app, "thin");
    assert_eq!(plating_of(&app, &path), Some(0.02), "not a number");
    submit(&mut app, "  ");
    assert_eq!(plating_of(&app, &path), None, "empty follows the profile");
}

/// Changing the project's fab profile changes the finished hole of a board
/// whose stack sets no plating; a plating the stack sets wins.
#[test]
fn the_fab_profile_sets_the_plating_unless_the_stack_does() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    let project = app.document_state.projects[0].id;
    let at = app.document_state.active_tab;
    app.document_state.tabs[at].project_id = Some(project);
    app.document_state.projects[0].data.project_defaults.profile = Some("hdi".into());

    let shown = app.layer_stack_facts().expect("the manager's facts");
    assert!(shown.finish.plating_from_profile);
    assert_eq!(shown.finish.plating_fallback_mm, 0.018);
    let row = &shown.via_types[0];
    assert!((row.finished_mm - (row.drill_mm - 0.036)).abs() < 1e-9);

    app.document_state.projects[0].data.project_defaults.profile = Some("standard".into());
    let shown = app.layer_stack_facts().expect("the manager's facts");
    let row = &shown.via_types[0];
    assert!((row.finished_mm - (row.drill_mm - 0.05)).abs() < 1e-9);

    finish(
        &mut app,
        FinishMsg::PlatingTyped {
            board: path.clone(),
            text: "0.03".into(),
        },
    );
    finish(&mut app, FinishMsg::PlatingSubmitted { board: path });
    app.document_state.projects[0].data.project_defaults.profile = Some("hdi".into());
    let shown = app.layer_stack_facts().expect("the manager's facts");
    let row = &shown.via_types[0];
    assert!((row.finished_mm - (row.drill_mm - 0.06)).abs() < 1e-9);
}
