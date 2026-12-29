//! #2216 — a placed polygon pour through `Signex::update`: a click inside it
//! picks it and opens the area panel with its priority, island rules and
//! copper; each panel edit is one undo step; Repour Selected and Repour All;
//! Unfill (#2506).

use pcb_geom::{ItemRef, PickKind};

use super::form_tests::{form, panel};
use super::pour_cut_tests::draw_pour;
use super::tests::{app_with_board, board_of, click, escape, run, undo};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex, land_board_work};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::pcb_primitive_properties::{
    PcbPrimitiveFacts, PourMsg, PrimitiveField, PrimitiveTarget, ZoneFacts, ZoneKind,
};
use crate::panels::{PanelMsg, PcbBoardMsg, PcbPrimitiveMsg};

/// The pour of `draw_pour` is cut by the net-3 track along y = 0, grown by
/// the board's 0.2 mm clearance: two pieces of 8 x 3.55 mm at most. The
/// clearance ring covers the track's round ends a few µm wide of the true
/// arc, so each piece is a little shorter than 3.55 mm.
fn is_both_pieces(area: f64) -> bool {
    (2.0 * 8.0 * 3.54..=2.0 * 8.0 * 3.55).contains(&area)
}

fn area_panel(app: &Signex) -> ZoneFacts {
    match form(app) {
        PcbPrimitiveFacts::Zone(f) => f,
        other => panic!("the area panel, not {other:?}"),
    }
}

/// Draws the pour and picks it with a click inside it, off the track; its
/// fill landed.
fn picked_pour(app: &mut Signex) -> PrimitiveTarget {
    draw_pour(app);
    land_board_work(app);
    click(app, 5.0, 3.0);
    land_board_work(app);
    area_panel(app).common.target
}

fn typed_and_entered(
    app: &mut Signex,
    target: &PrimitiveTarget,
    field: PrimitiveField,
    text: &str,
) {
    panel(
        app,
        PcbPrimitiveMsg::FieldTyped {
            target: target.clone(),
            field,
            text: text.into(),
        },
    );
    panel(
        app,
        PcbPrimitiveMsg::FieldSubmitted {
            target: target.clone(),
            field,
        },
    );
    land_board_work(app);
}

#[test]
fn a_click_inside_a_pour_picks_it_and_opens_the_area_panel() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = picked_pour(&mut app);
    let pour = board_of(&app, &path).zones[0].uuid;
    assert_eq!(
        target.items,
        vec![ItemRef::Zone {
            zone: pour,
            kind: PickKind::Polygons,
        }]
    );
    let f = area_panel(&app);
    assert_eq!(f.kind, Some(ZoneKind::Pour));
    assert!(f.is_pour);
    assert_eq!(
        (f.priority, f.min_island_area, f.remove_dead_islands),
        (Some(0), Some(0.0), Some(false))
    );
    let (area, pieces) = f.copper.expect("the fill is computed");
    assert_eq!(pieces, 2, "the track cuts it in two");
    assert!(is_both_pieces(area), "{area}");

    // The Polygons chip of the Selection Filter is live: turned off, a
    // click inside the pour picks nothing.
    escape(&mut app);
    let toggled = PcbBoardMsg::FilterKindToggled(PickKind::Polygons);
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbBoard(
        toggled,
    ))));
    assert!(!app.ui_state.pcb_pick_filter.is_on(PickKind::Polygons));
    click(&mut app, 5.0, 3.0);
    let picked: Vec<ItemRef> = app
        .interaction_state
        .pcb_selection
        .selection()
        .items()
        .collect();
    assert!(picked.is_empty(), "{picked:?}");
}

#[test]
fn the_area_panel_sets_a_pours_priority_and_island_rules_one_step_each() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = picked_pour(&mut app);

    typed_and_entered(&mut app, &target, PrimitiveField::Priority, "2");
    assert_eq!(board_of(&app, &path).zones[0].priority, 2);
    typed_and_entered(&mut app, &target, PrimitiveField::Priority, "1.5");
    assert_eq!(
        board_of(&app, &path).zones[0].priority,
        2,
        "a priority is a whole number"
    );

    panel(
        &mut app,
        PcbPrimitiveMsg::DeadIslandsToggled {
            target: target.clone(),
            on: true,
        },
    );
    assert!(board_of(&app, &path).zones[0].remove_dead_islands);
    assert_eq!(area_panel(&app).remove_dead_islands, Some(true));

    // Both pieces are below 30 mm²: the fill drops them.
    typed_and_entered(&mut app, &target, PrimitiveField::MinIslandArea, "30");
    assert_eq!(board_of(&app, &path).zones[0].min_island_area, 30.0);
    let (_, pieces) = area_panel(&app).copper.expect("the fill is computed");
    assert_eq!(pieces, 0, "every island is below the minimum");

    undo(&mut app);
    assert_eq!(board_of(&app, &path).zones[0].min_island_area, 0.0);
    undo(&mut app);
    assert!(!board_of(&app, &path).zones[0].remove_dead_islands);
    undo(&mut app);
    assert_eq!(board_of(&app, &path).zones[0].priority, 0);
}

#[test]
fn the_area_panel_sets_a_pours_neck_width_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = picked_pour(&mut app);
    let at_start = steps(&app, &path);

    typed_and_entered(&mut app, &target, PrimitiveField::NeckWidth, "0.2");
    assert_eq!(board_of(&app, &path).zones[0].neck_width, 0.2);
    assert_eq!(area_panel(&app).neck_width, Some(0.2));
    assert_eq!(steps(&app, &path), at_start + 1, "one undo step");

    typed_and_entered(&mut app, &target, PrimitiveField::NeckWidth, "-1");
    assert_eq!(
        board_of(&app, &path).zones[0].neck_width,
        0.2,
        "a width is never negative"
    );

    undo(&mut app);
    assert_eq!(board_of(&app, &path).zones[0].neck_width, 0.0);
}

#[test]
fn repour_selected_needs_a_selected_pour_and_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    draw_pour(&mut app);
    let before = serde_json::to_string(board_of(&app, &path)).unwrap();
    let refused = "Repour Selected: select a polygon pour first";
    let reported = "areas of copper";
    let refused_before = crate::diagnostics::logged_count(refused);
    run(&mut app, "repour_selected");
    assert!(crate::diagnostics::logged_count(refused) > refused_before);

    click(&mut app, 5.0, 3.0);
    let reported_before = crate::diagnostics::logged_count(reported);
    run(&mut app, "repour_selected");
    land_board_work(&mut app);
    assert!(crate::diagnostics::logged_count(reported) > reported_before);
    let fills = app
        .current_pour_fills(&path)
        .expect("the fills of the board in view");
    assert_eq!(fills.of(0).expect("filled").pieces.len(), 2);

    escape(&mut app);
    let reported_before = crate::diagnostics::logged_count(reported);
    run(&mut app, "repour_all");
    land_board_work(&mut app);
    assert!(crate::diagnostics::logged_count(reported) > reported_before);
    assert_eq!(
        serde_json::to_string(board_of(&app, &path)).unwrap(),
        before,
        "a repour changes nothing in the document"
    );
}

#[test]
fn repour_all_named_a_board_answers_with_each_pours_fill() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    draw_pour(&mut app);
    let pour = board_of(&app, &path).zones[0].uuid;

    let command = AppCommandId::new("repour_all").unwrap();
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    let (outcome, _) = app.run_headless_command_in_test(&command, args);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    let pours = answer["pours"].as_array().expect("pours");
    assert_eq!(pours.len(), 1);
    assert_eq!(pours[0]["zone"], pour.to_string());
    assert_eq!(pours[0]["filled"], true);
    assert_eq!(pours[0]["pieces"], 2);
    assert_eq!(pours[0]["islands_removed"], 0);
    let area = pours[0]["area_mm2"].as_f64().expect("area");
    assert!(is_both_pieces(area), "{area}");

    // The CLI's parse refuses the missing operand first; the handler
    // refuses too when reached without one.
    assert!(CommandArgs::parse_operands(&command, &[]).is_err());
    let (outcome, _) = app.run_headless_command_in_test(&command, CommandArgs::none());
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "no board named: {outcome:?}"
    );
}

/// The undo steps the board at `path` holds.
fn steps(app: &Signex, path: &std::path::Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("the board's engine")
        .undo_len()
}

/// #2506: Unfill Selected clears the picked pour's copper and keeps its
/// outline as one undo step, and the area panel says why it has none; a
/// Repour of a filled pour adds no step, a Repour of the unfilled one fills
/// it again as one step; the Copper card's Unfill does what the command
/// does.
#[test]
fn unfill_selected_is_one_step_and_repour_fills_the_pour_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    draw_pour(&mut app);
    let refused = "Unfill Selected: select a polygon pour first";
    let refused_before = crate::diagnostics::logged_count(refused);
    run(&mut app, "unfill_selected");
    assert!(crate::diagnostics::logged_count(refused) > refused_before);
    assert!(!board_of(&app, &path).zones[0].unfilled);

    click(&mut app, 5.0, 3.0);
    let target = area_panel(&app).common.target;
    let outline = board_of(&app, &path).zones[0].outline.clone();
    let at_start = steps(&app, &path);
    run(&mut app, "repour_selected");
    assert_eq!(
        steps(&app, &path),
        at_start,
        "a filled pour is only refreshed"
    );

    run(&mut app, "unfill_selected");
    land_board_work(&mut app);
    let zone = &board_of(&app, &path).zones[0];
    assert!(zone.is_unfilled_pour() && !zone.is_shelved_pour());
    assert_eq!(zone.outline, outline, "the outline stays");
    assert_eq!(steps(&app, &path), at_start + 1, "one undo step");
    let facts = area_panel(&app);
    assert_eq!(facts.unfilled, Some(pcb_geom::Unfilled::UntilRepour));
    assert_eq!(facts.copper, None, "no copper");

    panel(
        &mut app,
        PcbPrimitiveMsg::Pour(PourMsg::RepourPressed {
            target: target.clone(),
        }),
    );
    land_board_work(&mut app);
    assert!(!board_of(&app, &path).zones[0].unfilled, "Repour fills it");
    assert_eq!(steps(&app, &path), at_start + 2, "one undo step");
    let (_, pieces) = area_panel(&app).copper.expect("the fill is computed");
    assert_eq!(pieces, 2);

    undo(&mut app);
    assert!(
        board_of(&app, &path).zones[0].is_unfilled_pour(),
        "undo of the repour"
    );
    undo(&mut app);
    assert!(
        !board_of(&app, &path).zones[0].unfilled,
        "undo of the unfill"
    );

    panel(
        &mut app,
        PcbPrimitiveMsg::Pour(PourMsg::UnfillPressed { target }),
    );
    assert!(
        board_of(&app, &path).zones[0].is_unfilled_pour(),
        "the card's Unfill"
    );
}

/// #2580: the area panel's Thermal Relief switch and Spoke / Gap fields are
/// live, one undo step each; switching on shows the defaults the fill uses,
/// and a gap that is no length above 0 is refused.
#[test]
fn the_area_panel_switches_thermal_relief_and_sets_spoke_and_gap_one_step_each() {
    use signex_types::pcb::{PCB_THERMAL_BRIDGE_MM, PCB_THERMAL_GAP_MM};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = picked_pour(&mut app);
    assert_eq!(area_panel(&app).thermal.map(|t| t.0), Some(false));

    panel(
        &mut app,
        PcbPrimitiveMsg::ThermalReliefToggled {
            target: target.clone(),
            on: true,
        },
    );
    assert_eq!(
        area_panel(&app).thermal,
        Some((true, PCB_THERMAL_BRIDGE_MM, PCB_THERMAL_GAP_MM))
    );

    typed_and_entered(&mut app, &target, PrimitiveField::ThermalAirGap, "0.3");
    typed_and_entered(&mut app, &target, PrimitiveField::ThermalSpokeWidth, "0.4");
    let zone = &board_of(&app, &path).zones[0];
    assert_eq!((zone.thermal_gap, zone.thermal_width), (0.3, 0.4));
    typed_and_entered(&mut app, &target, PrimitiveField::ThermalAirGap, "0");
    assert_eq!(board_of(&app, &path).zones[0].thermal_gap, 0.3, "refused");

    undo(&mut app);
    assert_eq!(
        board_of(&app, &path).zones[0].thermal_width,
        PCB_THERMAL_BRIDGE_MM
    );
    undo(&mut app);
    assert_eq!(
        board_of(&app, &path).zones[0].thermal_gap,
        PCB_THERMAL_GAP_MM
    );
    undo(&mut app);
    assert!(!board_of(&app, &path).zones[0].thermal_relief);
}

/// #2959: `repour_all` answers with the pours' fills and also reports the undo
/// group of the repour step; undoing that group unfills the pour again.
#[test]
fn repour_all_reports_its_group_and_undo_takes_the_repour_back() {
    use crate::app::command::{AgentGatePassed, CommandRequest, RequestSurface};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    draw_pour(&mut app);
    click(&mut app, 5.0, 3.0);
    run(&mut app, "unfill_selected");
    assert!(board_of(&app, &path).zones[0].is_unfilled_pour());

    let command = AppCommandId::new("repour_all").unwrap();
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, _task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));

    assert!(
        matches!(
            outcome,
            crate::app::command::RequestOutcome::Answered { .. }
        ),
        "{outcome:?}"
    );
    let group = outcome.undo_group().expect("the repour lands in a group");
    assert!(
        !board_of(&app, &path).zones[0].unfilled,
        "the pour is filled"
    );
    assert!(app.step_board_undo_group(group, true));
    assert!(
        board_of(&app, &path).zones[0].is_unfilled_pour(),
        "one undo of the group took the repour back"
    );
}
