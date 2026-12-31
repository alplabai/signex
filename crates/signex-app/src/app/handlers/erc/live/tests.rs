//! Live ERC (#1288): an edit starts a wait, the wait starts a quiet check,
//! and the check brings the findings on what the edit touched, and only
//! those, to the canvas and the ERC panel. Run ERC still checks everything.

use std::path::PathBuf;

use iced::advanced::subscription::{Hasher, into_recipes};
use signex_types::schematic::{Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::{LiveErc, LiveErcMsg};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{EditMsg, ErcMsg, Message, Signex, TabInfo, TabKind};

fn wire(a: Point, b: Point) -> Wire {
    Wire {
        uuid: Uuid::now_v7(),
        start: a,
        end: b,
        ..Default::default()
    }
}

/// One open sheet holding a lone wire whose two ends dangle, never checked.
fn app_with_a_dangling_wire() -> (Signex, PathBuf, Wire) {
    let dir = PathBuf::from("/w/live");
    let path = dir.join("top.snxsch");
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let old = wire(Point::new(0.0, 50.0), Point::new(10.0, 50.0));
    let mut sheet = SchematicSheet::default();
    sheet.wires.push(old.clone());
    open_with(&mut app.document_state, &path, sheet);
    app.document_state.tabs.push(TabInfo {
        title: "top".to_owned(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    app.ui_state.live_erc.enabled = true;
    // The first update after the open takes the sheet as it is.
    app.sync_live_erc();
    (app, path, old)
}

/// Place `new` on the active sheet as a person's edit, through `update`'s
/// tail as the app runs it.
fn draw(app: &mut Signex, new: &Wire) {
    app.apply_engine_command(
        signex_engine::Command::PlaceWireSegment { wire: new.clone() },
        true,
        true,
    );
    app.sync_live_erc();
}

fn on(new: &Wire, v: &signex_erc::Violation) -> bool {
    v.primary.is_some_and(|p| p.uuid == new.uuid)
        || [new.start, new.end]
            .iter()
            .any(|end| signex_net::pt_key(end) == signex_net::pt_key(&v.location))
}

fn subscription_ids(app: &Signex) -> Vec<u64> {
    timer_ids(app.live_erc_subscription())
}

fn timer_ids(subscription: iced::Subscription<Message>) -> Vec<u64> {
    into_recipes(subscription)
        .iter()
        .map(|recipe| {
            let mut hasher = Hasher::default();
            recipe.hash(&mut hasher);
            std::hash::Hasher::finish(&hasher)
        })
        .collect()
}

/// #3493 (Caner 2026-12-03): live ERC is opt-in, off at launch unless the
/// user turned it on.
#[test]
fn live_erc_is_off_at_launch_unless_the_preference_is_on() {
    let (app, _task) = Signex::new();
    assert_eq!(
        app.ui_state.live_erc.enabled,
        crate::fonts::read_live_erc_pref_from(None),
        "a machine with no saved choice gets the default"
    );
    assert!(!crate::fonts::read_live_erc_pref_from(None));
    assert!(app.ui_state.live_erc.runs_here);
}

/// #3493: on a fresh sheet nobody ran ERC on, placing a part and a wire
/// whose ends dangle puts no marker on the canvas, whatever wait would have
/// ended; turned on by the user, the next edit brings its findings.
#[test]
fn markers_follow_an_edit_only_once_the_user_turned_live_erc_on() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    // The fixture turns live ERC on; a launch with no saved choice has it off.
    app.ui_state
        .live_erc
        .set_enabled(crate::fonts::read_live_erc_pref_from(None));
    let part = signex_types::schematic::Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R1".into(),
        position: Point::new(50.0, 50.0),
        ..Default::default()
    };
    app.apply_engine_command(
        signex_engine::Command::PlaceSymbol { symbol: part },
        true,
        true,
    );
    let new = wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0));
    draw(&mut app, &new);

    assert!(subscription_ids(&app).is_empty(), "no check is owed");
    for token in 0..4 {
        let _ = app.update(Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(
            token,
        ))));
    }
    assert!(app.interaction_state.active_canvas().erc_markers.is_empty());
    assert!(
        !app.document_state
            .erc
            .violations_by_path
            .contains_key(&path)
    );

    // Opted in, the next edit is checked and its findings are drawn.
    let _write = app.set_live_erc(true);
    let later = wire(Point::new(200.0, 0.0), Point::new(210.0, 0.0));
    draw(&mut app, &later);
    assert_eq!(subscription_ids(&app).len(), 1, "a check is owed");
    assert!(app.run_live_erc_blocking());
    assert!(!app.interaction_state.active_canvas().erc_markers.is_empty());
}

#[test]
fn an_edit_starts_the_wait_and_a_later_edit_restarts_it() {
    let (mut app, _path, _old) = app_with_a_dangling_wire();
    assert!(
        subscription_ids(&app).is_empty(),
        "nothing owed before an edit"
    );

    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    let first = subscription_ids(&app);
    assert_eq!(first.len(), 1, "one timer while a check is owed");

    draw(
        &mut app,
        &wire(Point::new(200.0, 0.0), Point::new(210.0, 0.0)),
    );
    let second = subscription_ids(&app);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second, "a new edit restarts the timer");
}

#[test]
fn no_wait_starts_with_live_erc_off_or_without_a_window() {
    let offs: [fn(&mut LiveErc); 2] = [
        |live| live.set_enabled(false),
        |live| live.runs_here = false,
    ];
    for off in offs {
        let (mut app, _path, _old) = app_with_a_dangling_wire();
        off(&mut app.ui_state.live_erc);
        draw(
            &mut app,
            &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
        );
        assert!(subscription_ids(&app).is_empty());
        assert!(app.ui_state.live_erc.pending().is_none());
    }
}

/// #4202: the wait's timer runs at the core's debounce, 400 ms by default:
/// it is the 400 ms timer of that wait and not a 401 ms one, so the period
/// is part of the timer.
#[test]
fn the_wait_runs_at_the_cores_400_ms_debounce() {
    use std::time::Duration;

    let (mut app, _path, _old) = app_with_a_dangling_wire();
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    let token = app.ui_state.live_erc.pending().expect("the edit's wait");
    let timer = subscription_ids(&app);
    let at = |ms: u64| timer_ids(super::run::live_erc_timer(token, Duration::from_millis(ms)));
    assert_eq!(timer, at(400));
    assert_ne!(timer, at(401), "the period is part of the timer");

    app.document_state.settings.live_erc_debounce = Duration::from_millis(401);
    assert_eq!(subscription_ids(&app), at(401), "it follows the setting");
}

/// #4225, the issue's two live rows on the state machine itself, live ERC
/// on: a live check started before Clear is refused at its completion, and
/// a wait owed before Clear is refused when its timer ends. (The manual
/// run's row is `core::checks::erc` `clearing_refuses_the_run_in_flight`.)
#[test]
fn clear_refuses_a_live_check_and_a_wait_from_before_it() {
    let mut live = LiveErc::new(true);
    assert!(live.observe(1), "an edit");
    let check = live.begin();
    live.clear();
    assert!(!live.finish(check), "the check out is refused");
    assert!(!live.is_running());

    let mut live = LiveErc::new(true);
    assert!(live.observe(1), "an edit");
    let token = live.pending().expect("the edit's wait");
    live.clear();
    assert!(!live.take_elapsed(token), "the old timer is refused");
    assert_eq!(live.pending(), None, "nothing owed");
}

/// #4363 (Hakan): where the edit was made is kept across a switch's restart
/// until a check of it lands with no newer edit waiting; Clear and turning
/// live ERC off drop it.
#[test]
fn the_edits_project_outlives_a_restart_until_its_check_lands() {
    let edit_in = |n: u32| super::EditedIn {
        project: Some(crate::app::state::ProjectId::test_id(n)),
        sheet: Some(PathBuf::from(format!("p{n}.snxsch"))),
    };
    let mut live = LiveErc::new(true);
    assert!(live.observe(1), "an edit");
    live.note_edited_in(edit_in(1));
    let check = live.begin();
    live.restart_owed();
    assert_eq!(live.edited_in(), [edit_in(1)], "a switch keeps it");
    assert!(!live.finish(check), "the check out was dropped");
    assert_eq!(live.edited_in(), [edit_in(1)]);

    let token = live.pending().expect("owed again");
    assert!(live.take_elapsed(token));
    let check = live.begin();
    assert!(live.observe(2), "a newer edit while the check is out");
    live.note_edited_in(edit_in(2));
    assert!(live.finish(check));
    assert_eq!(live.edited_in(), [edit_in(2)], "the newer edit's");
    let token = live.pending().expect("the newer edit's wait");
    assert!(live.take_elapsed(token));
    let check = live.begin();
    assert!(live.finish(check));
    assert!(live.edited_in().is_empty(), "checked");

    live.note_edited_in(edit_in(3));
    live.clear();
    assert!(live.edited_in().is_empty(), "Clear drops it");
    live.note_edited_in(edit_in(3));
    live.set_enabled(false);
    assert!(live.edited_in().is_empty(), "off drops it");
    live.note_edited_in(edit_in(3));
    assert!(live.edited_in().is_empty(), "and notes none while off");
}

/// #4370: edits of two projects before one check are both owed it, each
/// noted once; a check dropped by a switch owes them again, with an edit
/// made while it was out.
#[test]
fn edits_of_two_projects_before_one_check_are_both_noted() {
    let edit_in = |n: u32| super::EditedIn {
        project: Some(crate::app::state::ProjectId::test_id(n)),
        sheet: Some(PathBuf::from(format!("p{n}.snxsch"))),
    };
    let mut live = LiveErc::new(true);
    assert!(live.observe(1));
    live.note_edited_in(edit_in(1));
    assert!(live.observe(2));
    live.note_edited_in(edit_in(2));
    live.note_edited_in(edit_in(1));
    assert_eq!(live.edited_in(), [edit_in(1), edit_in(2)], "each once");

    let token = live.pending().expect("the wait");
    assert!(live.take_elapsed(token));
    let _check = live.begin();
    assert!(live.observe(3), "an edit while the check is out");
    live.note_edited_in(edit_in(3));
    live.restart_owed();
    assert_eq!(
        live.edited_in(),
        [edit_in(3), edit_in(1), edit_in(2)],
        "all owed again"
    );
}

/// #4363 review: a Run ERC that drops the check out with no wait owed
/// leaves no note, so a later template change's recheck reads each open
/// sheet's own project (#4370), not the edit's (closed) project. A restart
/// with nothing owed drops the note too; one with the check out keeps it.
#[test]
fn a_run_erc_over_the_check_out_leaves_no_note_for_a_later_recheck() {
    let edit_in = super::EditedIn {
        project: Some(crate::app::state::ProjectId::test_id(1)),
        sheet: Some(PathBuf::from("p.snxsch")),
    };
    let mut live = LiveErc::new(true);
    assert!(live.observe(1), "an edit of P");
    live.note_edited_in(edit_in.clone());
    let token = live.pending().expect("its wait");
    assert!(live.take_elapsed(token));
    let _check = live.begin();
    live.supersede();
    assert!(live.edited_in().is_empty(), "Run ERC: nothing is owed");
    live.restart_owed();
    assert_eq!(live.pending(), None, "P's close owes nothing");
    live.recheck_every_sheet();
    assert!(live.pending().is_some(), "the template change owes a check");
    assert!(live.edited_in().is_empty(), "of no noted project");

    assert!(live.observe(2), "an edit owed while a Run ERC starts");
    live.note_edited_in(edit_in.clone());
    live.supersede();
    assert_eq!(
        live.edited_in(),
        std::slice::from_ref(&edit_in),
        "its wait is still owed"
    );

    let mut live = LiveErc::new(true);
    live.note_edited_in(edit_in.clone());
    live.restart_owed();
    assert!(live.edited_in().is_empty(), "nothing owed: no note");
    assert!(live.observe(1));
    live.note_edited_in(edit_in.clone());
    let token = live.pending().expect("its wait");
    assert!(live.take_elapsed(token));
    let _check = live.begin();
    live.restart_owed();
    assert_eq!(live.edited_in(), [edit_in], "the check out: kept");
}

#[test]
fn a_live_check_marks_only_what_the_edit_touched() {
    let (mut app, path, old) = app_with_a_dangling_wire();
    let new = wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0));
    draw(&mut app, &new);
    assert!(app.run_live_erc_blocking());

    let cached = &app.document_state.erc.violations_by_path[&path];
    assert!(!cached.is_empty(), "the new wire's dangling ends are found");
    assert!(
        cached.iter().all(|v| on(&new, v)),
        "quiet: the old wire nobody touched raises nothing"
    );
    // The canvas markers and the ERC panel's rows (its counts) follow.
    let markers = &app.interaction_state.active_canvas().erc_markers;
    assert_eq!(markers.len(), cached.len());
    assert_eq!(app.build_erc_diagnostic_entries().len(), cached.len());
    assert!(
        !app.document_state.erc.running,
        "the panel never showed a run"
    );

    // Run ERC stays the full check.
    app.run_erc_blocking();
    let full = &app.document_state.erc.violations_by_path[&path];
    assert!(full.iter().any(|v| on(&old, v)), "{full:?}");
}

#[test]
fn an_undo_takes_the_findings_of_the_undone_edit_away() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    let new = wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0));
    draw(&mut app, &new);
    assert!(app.run_live_erc_blocking());
    assert!(!app.document_state.erc.violations_by_path[&path].is_empty());

    let waiting = app.ui_state.live_erc.pending();
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let after = app.ui_state.live_erc.pending();
    assert!(after.is_some() && after != waiting, "an undo is an edit");
    assert!(app.run_live_erc_blocking());
    assert!(app.document_state.erc.violations_by_path[&path].is_empty());
    assert!(app.interaction_state.active_canvas().erc_markers.is_empty());
}

#[test]
fn a_finding_already_shown_on_an_untouched_wire_stays() {
    let (mut app, path, old) = app_with_a_dangling_wire();
    app.run_erc_blocking();
    let before = app.document_state.erc.violations_by_path[&path].len();
    assert!(before > 0);
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    assert!(app.run_live_erc_blocking());
    let after = &app.document_state.erc.violations_by_path[&path];
    assert_eq!(after.iter().filter(|v| on(&old, v)).count(), before);
    assert!(after.len() > before, "the new wire's findings join them");
}

#[test]
fn a_run_erc_started_meanwhile_drops_the_live_check() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    let (generation, inputs) = app.begin_live_erc().expect("its project is open");
    let outcome = Ok(super::job::run_live_erc_job(inputs));
    let _ = app.begin_erc_run();
    assert!(!app.apply_live_erc_result(generation, &outcome));
    assert!(
        !app.document_state
            .erc
            .violations_by_path
            .contains_key(&path)
    );
}

#[test]
fn a_superseded_wait_starts_nothing_and_a_run_in_flight_waits_again() {
    let (mut app, _path, _old) = app_with_a_dangling_wire();
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    let token = app.ui_state.live_erc.pending().expect("a wait");

    let stale = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(token - 1)));
    let _ = app.update(stale);
    assert_eq!(
        app.ui_state.live_erc.pending(),
        Some(token),
        "still waiting"
    );
    assert!(!app.ui_state.live_erc.is_running());

    app.document_state.erc.running = true;
    let due = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(token)));
    let _ = app.update(due);
    let again = app.ui_state.live_erc.pending().expect("waits again");
    assert_ne!(again, token);
    assert!(!app.ui_state.live_erc.is_running());

    app.document_state.erc.running = false;
    let due = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(again)));
    let task = app.update(due);
    assert!(app.ui_state.live_erc.is_running(), "the check is out");
    assert!(task.units() > 0, "the check runs off the UI thread");
    assert!(app.ui_state.live_erc.pending().is_none());
}

#[test]
fn a_failed_worker_is_said_once_and_changes_nothing() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    let line = "Live ERC worker failed: probe";
    let before = crate::diagnostics::logged_count(line);
    let generation = app.ui_state.live_erc.begin();
    assert!(!app.apply_live_erc_result(generation, &Err(line.to_string())));
    assert_eq!(crate::diagnostics::logged_count(line), before + 1);
    assert!(
        !app.document_state
            .erc
            .violations_by_path
            .contains_key(&path)
    );
    assert!(!app.ui_state.live_erc.is_running());
}

#[test]
fn a_sheet_first_seen_in_its_editing_update_is_checked_whole() {
    let (mut app, path, old) = app_with_a_dangling_wire();
    app.ui_state.live_erc.baselines.clear();
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    assert!(matches!(
        app.ui_state.live_erc.baselines.get(&path),
        Some(None)
    ));
    assert!(app.run_live_erc_blocking());
    let cached = &app.document_state.erc.violations_by_path[&path];
    assert!(cached.iter().any(|v| on(&old, v)), "{cached:?}");
}

#[test]
fn a_closed_sheet_loses_its_baseline() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    assert!(app.ui_state.live_erc.baselines.contains_key(&path));
    app.document_state.engines.remove(&path);
    app.sync_live_erc();
    assert!(!app.ui_state.live_erc.baselines.contains_key(&path));
}

#[test]
fn the_toggle_message_flips_the_preference_and_saves_it() {
    let (mut app, _path, _old) = app_with_a_dangling_wire();
    draw(
        &mut app,
        &wire(Point::new(100.0, 0.0), Point::new(110.0, 0.0)),
    );
    let task = app.update(Message::Erc(ErcMsg::Live(LiveErcMsg::Toggled)));
    assert!(!app.ui_state.live_erc.enabled);
    assert!(task.units() > 0, "the preference write");
    assert!(
        app.ui_state.live_erc.pending().is_none(),
        "turning it off drops the wait"
    );
    let _ = app.update(Message::Erc(ErcMsg::Live(LiveErcMsg::Toggled)));
    assert!(app.ui_state.live_erc.enabled);
    assert!(
        !app.ui_state.live_erc.baselines.is_empty(),
        "turning it on takes the open sheets as they are"
    );
}

/// Land a frame template listing holding `ids` as project templates, as the
/// listing task's message lands it.
fn land_templates(app: &mut Signex, ids: &[&str]) {
    use crate::app::sheet_templates::{
        FrameListing, FrameRoot, SheetTemplatesMsg, TemplateOrigin, UserTemplate,
    };
    let templates = ids
        .iter()
        .map(|id| {
            let mut template = signex_output::template::Template::standard();
            template.id = signex_output::template::TemplateId::from(*id);
            UserTemplate {
                origin: TemplateOrigin::Project,
                file: PathBuf::from(format!("/w/live/templates/frames/{id}.snxsht")),
                template,
            }
        })
        .collect();
    let root = FrameRoot {
        origin: TemplateOrigin::Project,
        dir: PathBuf::from("/w/live"),
    };
    let generation = app.ui_state.sheet_templates.begin_listing(vec![root]);
    let listing = std::sync::Arc::new(FrameListing {
        templates,
        problems: Vec::new(),
    });
    let _ = app.dispatch_sheet_templates_message(SheetTemplatesMsg::Listed {
        generation,
        listing,
    });
}

/// #3665: a template file edited on disk moves the frame the layout rules
/// read with no sheet edit, so when its listing lands with another set,
/// every open sheet is checked whole by the next live check.
#[test]
fn a_changed_template_listing_re_checks_every_open_sheet() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    assert!(matches!(
        app.ui_state.live_erc.baselines.get(&path),
        Some(Some(_))
    ));
    assert!(app.ui_state.live_erc.pending().is_none());

    land_templates(&mut app, &["acme_a4"]);

    assert!(
        matches!(app.ui_state.live_erc.baselines.get(&path), Some(None)),
        "the sheet is checked whole"
    );
    assert!(app.ui_state.live_erc.pending().is_some(), "a check is owed");
}

#[test]
fn the_same_template_listing_again_re_checks_nothing() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    land_templates(&mut app, &["acme_a4"]);
    assert!(app.run_live_erc_blocking());
    let owed = app.ui_state.live_erc.pending().unwrap_or_default();
    let _ = app.ui_state.live_erc.take_elapsed(owed);

    land_templates(&mut app, &["acme_a4"]);

    assert!(matches!(
        app.ui_state.live_erc.baselines.get(&path),
        Some(Some(_))
    ));
    assert!(app.ui_state.live_erc.pending().is_none());
}

#[test]
fn a_finding_on_a_net_another_sheet_renamed_is_rechecked_there() {
    let other = std::path::Path::new("/w/live/other.snxsch");
    let outcome = super::LiveErcOutcome {
        by_path: Default::default(),
        scopes: Default::default(),
        changed_names: ["VCC".to_string()].into(),
        checked: [other.to_path_buf()].into(),
        read: Default::default(),
        page_frames: Default::default(),
    };
    let scope = outcome.scope_of(other);
    assert!(!scope.whole_sheet);
    assert!(scope.objects.is_empty() && scope.points.is_empty());
    assert!(scope.net_names.contains("VCC"));
    // #4370 review: a page of a project the check did not run on keeps
    // its findings, whatever names changed.
    let elsewhere = outcome.scope_of(std::path::Path::new("/w/elsewhere/q.snxsch"));
    assert!(elsewhere.is_empty(), "not a page the check reached");
}

/// The project's rules with `default` as the default net drawing policy.
fn rules_with_default_policy(
    app: &Signex,
    default: signex_types::project::NetPolicy,
) -> signex_types::project::ProjectRules {
    use signex_types::project::{LayoutRules, PolicyTarget};
    let mut rules = app.document_state.seeded_project_rules();
    let mut layout = LayoutRules::default();
    layout.set_net_policy(&PolicyTarget::Default, default);
    rules.layout = (!layout.is_empty()).then_some(layout);
    rules
}

/// #3666: the project's layout rules decide findings on every sheet with
/// no sheet edit, so changing them (a layout command, the ERC dialog's
/// Apply, an undo) has every open sheet checked whole by the next live
/// check, as a template change does (#3665).
#[test]
fn a_layout_rule_change_re_checks_every_open_sheet() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    let id = app.document_state.projects[0].id;
    let rules = rules_with_default_policy(&app, signex_types::project::NetPolicy::Direct);
    app.replace_rules_of(id, Some(rules), true)
        .expect("no extension holds the project");
    assert!(
        matches!(app.ui_state.live_erc.baselines.get(&path), Some(None)),
        "the sheet is checked whole"
    );
    assert!(app.ui_state.live_erc.pending().is_some(), "a check is owed");
}

/// #3666: a rule edit that leaves the layout rules as they were moves no
/// sheet to a whole check.
#[test]
fn a_rule_change_outside_the_layout_rules_re_checks_no_sheet_whole() {
    let (mut app, path, _old) = app_with_a_dangling_wire();
    let id = app.document_state.projects[0].id;
    let rules = rules_with_default_policy(&app, signex_types::project::NetPolicy::None);
    app.replace_rules_of(id, Some(rules), true)
        .expect("no extension holds the project");
    assert!(matches!(
        app.ui_state.live_erc.baselines.get(&path),
        Some(Some(_))
    ));
    assert!(app.ui_state.live_erc.pending().is_none());
}
