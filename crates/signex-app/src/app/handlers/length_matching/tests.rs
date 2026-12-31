//! #2797 — Length Matching through `Signex::update` and the headless path:
//! Length Matching... opens one tab after the board's and focuses it again;
//! a group added, edited, given a net and deleted in the tab is one board
//! undo step each; the dock panel and the tab read the same rows; an agent
//! makes, reads and removes groups with the commands.

use std::path::{Path, PathBuf};

use pcb_geom::ClickMode;
use serde_json::json;
use signex_drc_dsl::table::catalog::Domain;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_length::LengthTopology;
use signex_types::project::{DrcRuleSet, ProjectRules};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex, TabKind};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::PanelMsg;
use crate::panels::length_matching::{LengthField, LengthMatchingMsg};
use crate::pcb_canvas::PcbCanvasMsg;

/// DQ0 28.40 mm, DQ6 28.91 mm, CLK 10 mm; DQ7 has no copper.
fn app() -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let track = |n: u128, y: f64, length: f64, net: u32| {
        json!({
            "uuid": Uuid::from_u128(n), "start": {"x": 0.0, "y": y},
            "end": {"x": length, "y": y}, "width": 0.2, "layer": "TopCopper", "net": net
        })
    };
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.2, "clearance": 0.2},
        "nets": [
            {"number": 1, "name": "DDR_DQ0"},
            {"number": 2, "name": "DDR_DQ6"},
            {"number": 3, "name": "DDR_DQ7"},
            {"number": 4, "name": "CLK"}
        ],
        "segments": [track(11, 0.0, 28.40, 1), track(12, 2.0, 28.91, 2), track(13, 4.0, 10.0, 4)]
    }))
    .unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path, dir)
}

fn board(app: &Signex, path: &Path) -> PcbBoard {
    app.document_state.pcb_board(path).expect("board").clone()
}

fn send(app: &mut Signex, msg: LengthMatchingMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::LengthMatching(
        msg,
    ))));
}

fn type_in(app: &mut Signex, field: LengthField, text: &str) {
    send(
        app,
        LengthMatchingMsg::FieldTyped {
            field,
            text: text.into(),
        },
    );
}

fn tabs_of_kind(app: &Signex) -> usize {
    app.document_state
        .tabs
        .iter()
        .filter(|t| t.kind.is_length_matching())
        .count()
}

/// Add the DDR group in the tab: name, target 28.5, tolerance 0.25.
fn add_ddr(app: &mut Signex) -> Uuid {
    type_in(app, LengthField::NewName, "DDR_DQ");
    type_in(app, LengthField::NewTarget, "28.5");
    type_in(app, LengthField::NewTolerance, "0.25");
    send(app, LengthMatchingMsg::GroupAdded);
    app.document_view
        .panel_ctx
        .length_matching_ui
        .current
        .expect("the new group is picked")
}

#[test]
fn length_matching_opens_one_tab_after_the_board_and_focuses_it_again() {
    let (mut app, _path, _dir) = app();
    let _ = app.update(Message::Menu(MenuMessage::command("length_matching")));
    assert_eq!(tabs_of_kind(&app), 1);
    let docs = &app.document_state;
    assert!(docs.tabs[docs.active_tab].kind.is_length_matching());
    assert!(matches!(
        docs.tabs[docs.active_tab - 1].kind,
        crate::app::TabKind::Pcb
    ));
    send(&mut app, LengthMatchingMsg::TabOpened);
    assert_eq!(tabs_of_kind(&app), 1, "a second open focuses it");
    let facts = app.document_view.panel_ctx.length_matching.as_ref();
    assert!(facts.is_some_and(|f| f.groups.is_empty()), "{facts:?}");
}

#[test]
fn a_group_added_in_the_tab_reports_its_members_and_undoes_in_one_step() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let before = board(&app, &path).options.clone();
    let group = add_ddr(&mut app);
    assert_eq!(board(&app, &path).options.length_groups.len(), 1);
    for net in ["DDR_DQ0", "DDR_DQ6", "DDR_DQ7"] {
        send(
            &mut app,
            LengthMatchingMsg::NetAdded {
                group,
                net: net.into(),
            },
        );
    }
    let facts = app
        .document_view
        .panel_ctx
        .length_matching
        .clone()
        .expect("facts");
    let row = &facts.groups[0];
    assert_eq!(row.rule, "MatchedLengths_DDR_DQ");
    let nets: Vec<&str> = row.members.iter().map(|m| m.net.as_str()).collect();
    assert_eq!(nets, ["DDR_DQ0", "DDR_DQ6", "DDR_DQ7"]);
    assert_eq!(row.out_of_band(), 1, "DDR_DQ6 is 0.41 mm over");
    assert!(
        app.document_view
            .panel_ctx
            .length_matching_ui
            .drafts
            .is_empty(),
        "the New group row is cleared"
    );
    // Four steps: the group and three nets. Undo all four.
    for _ in 0..4 {
        let _ = app.update(Message::Edit(EditMsg::Undo));
    }
    assert_eq!(board(&app, &path).options, before);
}

#[test]
fn the_picked_groups_fields_edit_it_and_delete_removes_it() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    type_in(&mut app, LengthField::Tolerance, "0.5");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Tolerance),
    );
    send(
        &mut app,
        LengthMatchingMsg::TopologyPicked {
            group,
            topology: LengthTopology::FlyBy,
        },
    );
    type_in(&mut app, LengthField::Name, "DDR_BYTE0");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Name),
    );
    let stored = board(&app, &path).options.length_groups[0].clone();
    assert_eq!(stored.tolerance_mm, 0.5);
    assert_eq!(stored.topology, LengthTopology::FlyBy);
    assert_eq!(stored.name, "DDR_BYTE0");
    assert_eq!(stored.uuid, group, "the same group throughout");

    // A typed text that is no number changes nothing.
    type_in(&mut app, LengthField::Target, "long");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Target),
    );
    assert_eq!(board(&app, &path).options.length_groups[0], stored);

    send(&mut app, LengthMatchingMsg::GroupDeleted(group));
    assert!(board(&app, &path).options.length_groups.is_empty());
    assert_eq!(board(&app, &path).nets.len(), 4, "the nets stay");
    assert_eq!(app.document_view.panel_ctx.length_matching_ui.current, None);
}

/// #4366: the rule box's Skew commits as one undo step, an empty field
/// clears it, and a negative one is refused with the board unchanged.
#[test]
fn the_skew_field_commits_and_undoes_in_one_step() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let _ = add_ddr(&mut app);
    let skew_of = |app: &Signex| board(app, &path).options.length_groups[0].skew_mm;
    let before = board(&app, &path).options.clone();
    type_in(&mut app, LengthField::Skew, "0.25");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Skew),
    );
    assert_eq!(skew_of(&app), Some(0.25));
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(board(&app, &path).options, before, "one undo step");

    type_in(&mut app, LengthField::Skew, "0.25");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Skew),
    );
    type_in(&mut app, LengthField::Skew, "");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Skew),
    );
    assert_eq!(skew_of(&app), None, "an empty field clears it");
}

#[test]
fn a_negative_skew_in_the_tab_is_refused_and_the_board_stays() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let _ = add_ddr(&mut app);
    let before = board(&app, &path).options.clone();
    for bad in ["-0.1", "NaN"] {
        type_in(&mut app, LengthField::Skew, bad);
        send(
            &mut app,
            LengthMatchingMsg::FieldSubmitted(LengthField::Skew),
        );
        assert_eq!(board(&app, &path).options, before, "{bad}");
    }
}

#[test]
fn the_dock_panel_folds_a_group_and_the_filter_hides_groups_in_band() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    send(
        &mut app,
        LengthMatchingMsg::NetAdded {
            group,
            net: "DDR_DQ0".into(),
        },
    );
    send(&mut app, LengthMatchingMsg::GroupToggled(group));
    let ui = &app.document_view.panel_ctx.length_matching_ui;
    assert!(ui.closed.contains(&group));
    assert!(ui.is_for(&path));
    send(
        &mut app,
        LengthMatchingMsg::FilterPicked(crate::panels::length_matching::LengthFilter::OutOfBand),
    );
    let facts = app
        .document_view
        .panel_ctx
        .length_matching
        .clone()
        .expect("facts");
    let filter = app.document_view.panel_ctx.length_matching_ui.filter;
    assert!(!filter.shows(&facts.groups[0]), "DDR_DQ0 is in band");
}

fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn an_agent_makes_reads_and_removes_a_group() {
    let (mut app, path, dir) = app();
    let document = format!("document={}", path.display());
    let made = answered(headless(
        &mut app,
        "set_length_group",
        &[
            &document,
            "name=DDR_DQ",
            "target=28.5",
            "tolerance=0.25mm",
            "topology=fly_by",
            "members=DDR_DQ0,DDR_DQ6,DDR_DQ7",
        ],
    ));
    let group = &made["groups"][0];
    assert_eq!(group["name"], "DDR_DQ");
    assert_eq!(group["rule"], "MatchedLengths_DDR_DQ");
    assert_eq!(group["topology"], "fly_by");
    assert_eq!(group["out_of_band"], 1, "{made}");
    assert_eq!(group["unrouted"], 1, "{made}");
    assert_eq!(group["members"][1]["status"], "over");
    assert_eq!(group["members"][2]["status"], "unrouted");

    let read = answered(headless(&mut app, "length_matching", &[&document]));
    assert_eq!(
        read,
        json!({ "document": path.display().to_string(), "groups": made["groups"] })
    );
    let project = format!("document={}", dir.path().join("ProjectA.snxprj").display());
    let refused = headless(&mut app, "length_matching", &[&project]);
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason) == "ProjectA is a project, not a board"),
        "{refused:?}"
    );

    let refused = headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "target=10"],
    );
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("target and a tolerance")),
        "{refused:?}"
    );
    let refused = headless(
        &mut app,
        "set_length_group",
        &[&document, "name=DDR_DQ", "members=NOPE"],
    );
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );

    let left = answered(headless(
        &mut app,
        "remove_length_group",
        &[&document, "name=DDR_DQ"],
    ));
    assert_eq!(left["removed"], "DDR_DQ");
    assert_eq!(left["groups"].as_array().map(Vec::len), Some(0));
    assert!(board(&app, &path).options.length_groups.is_empty());
}

/// #4366: `skew` sets, clears and keeps a group's skew, a negative one is
/// refused with the board file's wording, and the answer carries the skew
/// and the spread of the routed members (DQ0 28.40, DQ6 28.91; DQ7 none).
#[test]
fn an_agent_sets_clears_and_is_refused_a_skew() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let set = |app: &mut Signex, extra: &str| {
        headless(
            app,
            "set_length_group",
            &[
                &document,
                "name=DDR_DQ",
                "target=28.5",
                "tolerance=1",
                extra,
            ],
        )
    };
    let made = answered(headless(
        &mut app,
        "set_length_group",
        &[
            &document,
            "name=DDR_DQ",
            "target=28.5",
            "tolerance=1",
            "members=DDR_DQ0,DDR_DQ6,DDR_DQ7",
        ],
    ));
    assert!(made["groups"][0]["skew_mm"].is_null(), "{made}");
    let spread = made["groups"][0]["spread_mm"].as_f64().expect("a spread");
    assert!((spread - 0.51).abs() < 1e-9, "{made}");

    let skewed = answered(set(&mut app, "skew=0.25mm"));
    assert_eq!(skewed["groups"][0]["skew_mm"], 0.25, "{skewed}");
    assert_eq!(
        board(&app, &path).options.length_groups[0].skew_mm,
        Some(0.25)
    );

    let kept = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=DDR_DQ", "tolerance=0.5"],
    ));
    assert_eq!(kept["groups"][0]["skew_mm"], 0.25, "{kept}");

    for bad in ["skew=-0.1", "skew=NaN"] {
        let refused = set(&mut app, bad);
        assert!(
            matches!(&refused, CommandOutcome::Disabled { reason }
                if signex_i18n::RenderTranslatable::render_en_us(reason)
                    .contains(signex_types::pcb_length::SKEW_NEGATIVE)),
            "{bad}: {refused:?}"
        );
    }
    assert_eq!(
        board(&app, &path).options.length_groups[0].skew_mm,
        Some(0.25),
        "a refused edit changes nothing"
    );

    let cleared = answered(set(&mut app, "skew="));
    assert!(cleared["groups"][0]["skew_mm"].is_null(), "{cleared}");
    assert_eq!(board(&app, &path).options.length_groups[0].skew_mm, None);
}

/// #4365 item 1 (#4381 review): the New group row makes a group with a
/// skew and no target, held to its skew only; an empty Target drops a
/// group's band while it keeps a skew; `set_length_group` makes one with
/// `skew` alone, answers `null` for its target and tolerance, and refuses
/// to leave a group with neither a band nor a skew.
#[test]
fn a_skew_only_group_is_made_in_the_tab_and_by_the_command() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    type_in(&mut app, LengthField::NewName, "DDR_DQ");
    type_in(&mut app, LengthField::NewSkew, "0.25");
    send(&mut app, LengthMatchingMsg::GroupAdded);
    let group = board(&app, &path).options.length_groups[0].clone();
    assert!(!group.has_target(), "{group:?}");
    assert_eq!(group.skew_mm, Some(0.25));
    let facts = app.document_view.panel_ctx.length_matching.as_ref();
    let row = &facts.expect("facts").groups[0];
    assert!(!row.has_target(), "{row:?}");

    let document = format!("document={}", path.display());
    let made = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "skew=0.1", "members=CLK"],
    ));
    let clk = &made["groups"][0];
    assert!(clk["target_mm"].is_null(), "{made}");
    assert!(clk["tolerance_mm"].is_null(), "{made}");
    assert_eq!(clk["out_of_band"], 0, "{made}");
    assert!(clk["members"][0]["delta_mm"].is_null(), "{made}");

    let before = board(&app, &path).options;
    let refused = headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "skew="],
    );
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason }
            if signex_i18n::RenderTranslatable::render_en_us(reason)
                .contains("a target and a tolerance, or a skew")),
        "{refused:?}"
    );
    assert_eq!(board(&app, &path).options, before, "nothing changed");

    let banded = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "target=10", "tolerance=0.5"],
    ));
    assert_eq!(banded["groups"][0]["target_mm"], 10.0, "{banded}");
    let unbanded = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "target="],
    ));
    assert!(unbanded["groups"][0]["target_mm"].is_null(), "{unbanded}");

    // In the tab: a typed target bands the DDR group, an empty one drops it.
    let ddr = group.uuid;
    send(&mut app, LengthMatchingMsg::GroupPicked(ddr));
    type_in(&mut app, LengthField::Target, "28.5");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Target),
    );
    let stored = &board(&app, &path).options.length_groups[0];
    assert!(stored.has_target(), "{stored:?}");
    type_in(&mut app, LengthField::Target, "");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Target),
    );
    let stored = &board(&app, &path).options.length_groups[0];
    assert!(!stored.has_target(), "{stored:?}");
    assert_eq!(stored.skew_mm, Some(0.25));
}

// #3462: drag between groups, Show on board, the Delete group confirm.

/// A second group, CLK at 10 ± 0.5 mm; the DDR group stays.
fn add_clk(app: &mut Signex) -> Uuid {
    type_in(app, LengthField::NewName, "CLK");
    type_in(app, LengthField::NewTarget, "10");
    type_in(app, LengthField::NewTolerance, "0.5");
    send(app, LengthMatchingMsg::GroupAdded);
    app.document_view
        .panel_ctx
        .length_matching_ui
        .current
        .expect("the new group is picked")
}

#[test]
fn a_member_dragged_onto_another_group_moves_there_in_one_step() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let ddr = add_ddr(&mut app);
    send(
        &mut app,
        LengthMatchingMsg::NetAdded {
            group: ddr,
            net: "DDR_DQ6".into(),
        },
    );
    let clk = add_clk(&mut app);
    let before = board(&app, &path).options.clone();
    send(
        &mut app,
        LengthMatchingMsg::MemberDragged {
            group: ddr,
            net: "DDR_DQ6".into(),
        },
    );
    send(&mut app, LengthMatchingMsg::MemberDropped(clk));
    send(&mut app, LengthMatchingMsg::DragEnded);
    let groups = board(&app, &path).options.length_groups;
    let members = |uuid: Uuid| {
        groups
            .iter()
            .find(|g| g.uuid == uuid)
            .map(|g| g.members.clone())
            .unwrap_or_default()
    };
    assert!(members(ddr).is_empty(), "{groups:?}");
    assert_eq!(members(clk), ["DDR_DQ6"]);
    assert_eq!(
        app.document_view.panel_ctx.length_matching_ui.dragging,
        None
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(board(&app, &path).options, before, "one undo step");

    // Let go over its own group, it stays where it is.
    send(
        &mut app,
        LengthMatchingMsg::MemberDragged {
            group: ddr,
            net: "DDR_DQ6".into(),
        },
    );
    send(&mut app, LengthMatchingMsg::MemberDropped(ddr));
    assert_eq!(board(&app, &path).options, before);
}

/// #3519: a member let go outside the tab, where only the window's own
/// release arrives, is let go; a later click on another group moves
/// nothing.
#[test]
fn a_member_let_go_outside_the_tab_is_not_moved_by_a_later_click() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let ddr = add_ddr(&mut app);
    send(
        &mut app,
        LengthMatchingMsg::NetAdded {
            group: ddr,
            net: "DDR_DQ6".into(),
        },
    );
    let clk = add_clk(&mut app);
    let before = board(&app, &path).options.clone();
    send(
        &mut app,
        LengthMatchingMsg::MemberDragged {
            group: ddr,
            net: "DDR_DQ6".into(),
        },
    );
    assert!(
        app.is_pointer_drag_active(),
        "the window's release is heard"
    );
    let window = iced::window::Id::unique();
    let _ = app.update(Message::Ui(crate::app::UiMsg::DragEnd(window)));
    assert_eq!(
        app.document_view.panel_ctx.length_matching_ui.dragging,
        None
    );
    // A plain click let go on the CLK group sends that group's release.
    send(&mut app, LengthMatchingMsg::MemberDropped(clk));
    assert_eq!(board(&app, &path).options, before, "nothing moved");
}

#[test]
fn show_on_board_brings_the_board_tab_forward_with_the_net_highlighted() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    assert!(
        app.document_state.tabs[app.document_state.active_tab]
            .kind
            .is_length_matching()
    );
    send(
        &mut app,
        LengthMatchingMsg::MemberShown {
            net: "DDR_DQ6".into(),
        },
    );
    let docs = &app.document_state;
    assert!(matches!(
        docs.tabs[docs.active_tab].kind,
        crate::app::TabKind::Pcb
    ));
    let lit = app.interaction_state.pcb_query.net_highlight.as_ref();
    assert!(
        lit.is_some_and(|h| h.path == path && h.net == 2 && h.name == "DDR_DQ6"),
        "{lit:?}"
    );
}

#[test]
fn delete_group_waits_for_the_confirm() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    assert_eq!(board(&app, &path).options.length_groups.len(), 1);
    send(&mut app, LengthMatchingMsg::GroupDeleteCancelled);
    assert_eq!(board(&app, &path).options.length_groups.len(), 1);
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    send(&mut app, LengthMatchingMsg::GroupDeleted(group));
    assert!(board(&app, &path).options.length_groups.is_empty());
    assert_eq!(
        app.document_view.panel_ctx.length_matching_ui.deleting,
        None
    );
}

#[test]
fn esc_cancels_the_delete_confirm_and_not_the_tool_behind_it() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    // A fresh process opens the first-run tour, and its rung takes every Esc.
    app.ui_state.first_run_tour_open = false;
    assert!(app.escape_overlay_message().is_none(), "nothing is up");
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    assert!(app.has_locking_confirm_modal());
    let esc = app.escape_overlay_message();
    assert!(
        matches!(
            esc,
            Some(Message::Dock(DockMessage::Panel(PanelMsg::LengthMatching(
                LengthMatchingMsg::GroupDeleteCancelled
            ))))
        ),
        "{esc:?}"
    );
    let _ = app.update(esc.expect("a rung"));
    assert_eq!(
        app.document_view.panel_ctx.length_matching_ui.deleting,
        None
    );
    assert_eq!(board(&app, &path).options.length_groups.len(), 1);
}

/// The DDR group's rule and one other, as the project's rule text.
const RULES: &str = "rule MatchedLengths_DDR_DQ on clearance when net == \"DDR_DQ0\" require clearance >= 0.2mm then warning\nrule keep_me on clearance when net == \"CLK\" require clearance >= 0.3mm then error\n";

/// The project stores [`RULES`] and names the board as its own.
fn with_rules(app: &mut Signex) {
    let project = &mut app.document_state.projects[0].data;
    project.pcb_file = Some("board.snxpcb".into());
    project.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(RULES.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
}

/// The project stores `text` as its rule text and names the board.
fn with_rule_text(app: &mut Signex, text: &str) {
    with_rules(app);
    let rules = app.document_state.projects[0].data.rules.as_mut();
    rules.expect("rules").drc.dsl = Some(text.into());
}

/// #4454: a written rule's skew holds a group with none of its own; the
/// command and query answers and the tab show it and its source, the
/// group's own `skew_mm` staying null; a group skew takes over; a rule
/// whose scope misses a member holds nothing.
#[test]
fn the_answers_and_the_tab_show_the_skew_a_rule_holds_a_group_to() {
    let (mut app, path, _dir) = app();
    with_rule_text(
        &mut app,
        "rule ddr_skew on matched_length require skew <= 0.25mm then error\n",
    );
    let document = format!("document={}", path.display());
    let made = answered(headless(
        &mut app,
        "set_length_group",
        &[
            &document,
            "name=DDR_DQ",
            "target=28.5",
            "tolerance=1",
            "members=DDR_DQ0,DDR_DQ6",
        ],
    ));
    let group = &made["groups"][0];
    assert!(group["skew_mm"].is_null(), "{made}");
    assert_eq!(group["applied_skew_mm"], 0.25, "{made}");
    assert_eq!(group["skew_source"], "rule", "{made}");
    assert_eq!(group["skew_rule"], "ddr_skew", "{made}");
    let read = answered(headless(&mut app, "length_matching", &[&document]));
    assert_eq!(read["groups"], made["groups"]);

    send(&mut app, LengthMatchingMsg::TabOpened);
    let facts = app.length_matching_facts().expect("the board is in view");
    let row = &facts.groups[0];
    assert_eq!(row.skew_mm, None);
    assert_eq!(row.applied_skew_mm, Some(0.25));
    assert_eq!(row.skew_rule.as_deref(), Some("ddr_skew"));
    // 28.91 - 28.40 mm is over the rule's 0.25 mm, as the check reports.
    assert!(row.is_over_skew(), "{row:?}");

    let own = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=DDR_DQ", "skew=1mm"],
    ));
    let group = &own["groups"][0];
    assert_eq!(group["skew_mm"], 1.0, "{own}");
    assert_eq!(group["applied_skew_mm"], 1.0, "{own}");
    assert_eq!(group["skew_source"], "group", "{own}");
    assert!(group["skew_rule"].is_null(), "{own}");

    with_rule_text(
        &mut app,
        "rule dq0_skew on matched_length when net == \"DDR_DQ0\" require skew <= 0.25mm then error\n",
    );
    let cleared = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=DDR_DQ", "skew="],
    ));
    let group = &cleared["groups"][0];
    assert!(group["skew_mm"].is_null(), "{cleared}");
    assert!(group["applied_skew_mm"].is_null(), "{cleared}");
    assert!(group["skew_source"].is_null(), "{cleared}");
    assert!(group["skew_rule"].is_null(), "{cleared}");
}

fn project_rule_text(app: &Signex) -> String {
    app.document_state.projects[0]
        .data
        .rules
        .as_ref()
        .and_then(|r| r.drc.dsl.clone())
        .unwrap_or_default()
}

#[test]
fn delete_group_with_also_delete_rule_takes_the_rule_from_the_project() {
    let (mut app, path, _dir) = app();
    with_rules(&mut app);
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    let facts = app.document_view.panel_ctx.length_matching.clone();
    assert!(
        facts.is_some_and(|f| f.groups[0].has_rule),
        "the project writes the group's rule"
    );
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    send(&mut app, LengthMatchingMsg::DeleteRuleToggled(true));
    send(&mut app, LengthMatchingMsg::GroupDeleted(group));

    assert!(board(&app, &path).options.length_groups.is_empty());
    let text = project_rule_text(&app);
    assert!(!text.contains("MatchedLengths_DDR_DQ"), "{text}");
    assert!(
        text.contains("rule keep_me"),
        "the other rule stays: {text}"
    );
    let project = app.document_state.projects[0].path.clone();
    assert!(app.document_state.is_document_dirty(&project));
    assert!(!project.exists(), "nothing is written to disk");
    assert!(!path.exists(), "nothing is written to disk");
}

#[test]
fn a_machine_rule_is_not_offered_as_the_projects() {
    // The project stores no rules, so this machine's stand in for Run DRC;
    // the group's rule there is not the project's to delete (#3519).
    let (mut app, path, _dir) = app();
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.document_state.machine_rules.drc.dsl = Some(RULES.into());
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    let facts = app.document_view.panel_ctx.length_matching.clone();
    assert!(
        facts.is_some_and(|f| !f.groups[0].has_rule),
        "a machine rule is not the project's"
    );
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    send(&mut app, LengthMatchingMsg::DeleteRuleToggled(true));
    send(&mut app, LengthMatchingMsg::GroupDeleted(group));
    assert!(board(&app, &path).options.length_groups.is_empty());
    assert!(
        app.document_state.projects[0].data.rules.is_none(),
        "the machine's rules are not stored in the project"
    );
}

#[test]
fn delete_group_without_the_tick_keeps_the_rule() {
    let (mut app, path, _dir) = app();
    with_rules(&mut app);
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    send(&mut app, LengthMatchingMsg::GroupDeleted(group));
    assert!(board(&app, &path).options.length_groups.is_empty());
    assert_eq!(project_rule_text(&app), RULES);
}

#[test]
fn open_in_rules_shows_high_speed_with_the_groups_rule_selected() {
    let (mut app, _path, _dir) = app();
    with_rules(&mut app);
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    send(&mut app, LengthMatchingMsg::RulesOpened(group));
    let id = app.document_state.projects[0].id;
    let docs = &app.document_state;
    assert!(
        matches!(docs.tabs[docs.active_tab].kind, TabKind::Rules(held) if held == id),
        "the project's Rules tab is in front"
    );
    let rules = &app.document_view.project_tabs[&id].rules;
    assert_eq!(rules.grid.domain(), Domain::HighSpeed);
    assert_eq!(rules.selected.as_deref(), Some("MatchedLengths_DDR_DQ"));
}

#[test]
fn the_net_being_routed_is_marked_routing() {
    let (mut app, _path, _dir) = app();
    // The grid alone holds the click, as in the board tool tests.
    app.ui_state.pcb_snap.objects.clear();
    app.ui_state.pcb_snap.to_axes = false;
    let facts = app.length_matching_facts().expect("the board is in view");
    assert!(facts.routing.is_empty(), "{:?}", facts.routing);
    let id = AppCommandId::new("place_board_track").expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(id)));
    // On the DDR_DQ0 track: the run starts on its net.
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(2.0, 0.0),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
    let facts = app.length_matching_facts().expect("the board is in view");
    assert_eq!(facts.routing, ["DDR_DQ0"]);
}

/// The report's net list with a mark only a rebuild drops.
fn mark_facts(app: &mut Signex) {
    let facts = app.document_view.panel_ctx.length_matching.as_mut();
    facts.expect("facts").nets.push("MARK".into());
}

fn facts_marked(app: &Signex) -> bool {
    let facts = app.document_view.panel_ctx.length_matching.as_ref();
    facts.is_some_and(|f| f.nets.iter().any(|n| n == "MARK"))
}

#[test]
fn typing_picking_and_folding_do_not_rebuild_the_length_report() {
    // #3735 app-handlers-2-5: the report is rebuilt for edits only.
    let (mut app, _path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    mark_facts(&mut app);
    type_in(&mut app, LengthField::Target, "29");
    send(
        &mut app,
        LengthMatchingMsg::RuleTyped {
            group,
            field: LengthField::Tolerance,
            text: "0.3".into(),
        },
    );
    send(&mut app, LengthMatchingMsg::GroupPicked(group));
    send(&mut app, LengthMatchingMsg::GroupToggled(group));
    send(
        &mut app,
        LengthMatchingMsg::FilterPicked(crate::panels::length_matching::LengthFilter::OutOfBand),
    );
    send(
        &mut app,
        LengthMatchingMsg::MemberDragged {
            group,
            net: "DDR_DQ0".into(),
        },
    );
    send(&mut app, LengthMatchingMsg::DragEnded);
    send(&mut app, LengthMatchingMsg::GroupDeleteAsked(group));
    send(&mut app, LengthMatchingMsg::DeleteRuleToggled(true));
    send(&mut app, LengthMatchingMsg::GroupDeleteCancelled);
    assert!(facts_marked(&app), "no message above rebuilt the report");

    send(
        &mut app,
        LengthMatchingMsg::NetAdded {
            group,
            net: "DDR_DQ0".into(),
        },
    );
    assert!(!facts_marked(&app), "an edit rebuilds the report");
    let facts = app.document_view.panel_ctx.length_matching.as_ref();
    assert!(facts.is_some_and(|f| f.groups[0].members.len() == 1));
}

#[test]
fn an_undo_of_a_group_edit_reaches_the_report() {
    // The report follows a change made outside the Length Matching views.
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let _ = add_ddr(&mut app);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(board(&app, &path).options.length_groups.is_empty());
    let facts = app.document_view.panel_ctx.length_matching.as_ref();
    assert!(facts.is_some_and(|f| f.groups.is_empty()), "{facts:?}");
}

/// #4381 review: an empty Tolerance stays refused as not a number, on a
/// group with a skew too; only an empty Target drops the band.
#[test]
fn an_empty_tolerance_in_the_tab_is_refused_and_keeps_the_band() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let _ = add_ddr(&mut app);
    type_in(&mut app, LengthField::Skew, "0.25");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Skew),
    );
    let before = board(&app, &path).options.clone();
    assert!(before.length_groups[0].has_target(), "{before:?}");
    assert_eq!(before.length_groups[0].skew_mm, Some(0.25));
    type_in(&mut app, LengthField::Tolerance, "");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Tolerance),
    );
    assert_eq!(board(&app, &path).options, before, "the band stays");
    type_in(&mut app, LengthField::Target, "");
    send(
        &mut app,
        LengthMatchingMsg::FieldSubmitted(LengthField::Target),
    );
    let stored = &board(&app, &path).options.length_groups[0];
    assert!(!stored.has_target(), "{stored:?}");
    assert_eq!(stored.skew_mm, Some(0.25));
}

/// #4381 review: `set_length_group` drops the band on `target=` alone or
/// with `tolerance=` empty, and refuses an emptied band field beside a
/// value for the other, or `tolerance=` empty alone, with the board kept.
#[test]
fn a_command_drops_a_band_only_with_the_target_emptied() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let made = answered(headless(
        &mut app,
        "set_length_group",
        &[
            &document,
            "name=CLK",
            "target=10",
            "tolerance=0.5",
            "skew=0.1",
            "members=CLK",
        ],
    ));
    assert_eq!(made["groups"][0]["target_mm"], 10.0, "{made}");
    let before = board(&app, &path).options;
    for (operands, says) in [
        (&["target=", "tolerance=0.5"][..], "takes no `tolerance`"),
        (&["target=10", "tolerance="][..], "is not a tolerance"),
        (&["tolerance="][..], "is not a tolerance"),
    ] {
        let mut all = vec![document.as_str(), "name=CLK"];
        all.extend_from_slice(operands);
        let refused = headless(&mut app, "set_length_group", &all);
        assert!(
            matches!(&refused, CommandOutcome::Disabled { reason }
                if signex_i18n::RenderTranslatable::render_en_us(reason).contains(says)),
            "{operands:?}: {refused:?}"
        );
        assert_eq!(board(&app, &path).options, before, "{operands:?}");
    }
    let dropped = answered(headless(
        &mut app,
        "set_length_group",
        &[&document, "name=CLK", "target=", "tolerance="],
    ));
    assert!(dropped["groups"][0]["target_mm"].is_null(), "{dropped}");
    assert_eq!(dropped["groups"][0]["skew_mm"], 0.1, "{dropped}");
}

/// A group made and removed by command is one Length Matching step each,
/// and the open tab shows it; the same edit again is answered with no step.
#[test]
fn a_group_edit_by_command_is_one_step_and_reaches_the_open_tab() {
    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let document = format!("document={}", path.display());
    let steps = |app: &Signex| {
        let engine = app.document_state.board_engine(&path).expect("board");
        (engine.undo_len(), engine.undo_label().map(str::to_owned))
    };
    let shown = |app: &Signex| {
        let facts = app.document_view.panel_ctx.length_matching.as_ref();
        facts.expect("facts").groups.len()
    };
    let label = Some("Length Matching".to_string());
    let make = [document.as_str(), "name=CLK", "skew=0.1", "members=CLK"];

    let made = answered(headless(&mut app, "set_length_group", &make));
    assert_eq!((steps(&app), shown(&app)), ((1, label.clone()), 1));
    let again = answered(headless(&mut app, "set_length_group", &make));
    assert_eq!(again, made);
    assert_eq!(steps(&app), (1, label.clone()), "nothing changed");

    let remove = [document.as_str(), "name=CLK"];
    let _ = answered(headless(&mut app, "remove_length_group", &remove));
    assert_eq!((steps(&app), shown(&app)), ((2, label), 0));
}

/// The texts of the tab and the dock panel, bidi marks dropped.
fn view_texts(app: &Signex) -> Vec<String> {
    let ctx = &app.document_view.panel_ctx;
    let window = iced::Size::new(1400.0, 2000.0);
    let tab =
        crate::layout_probe::lay_out_texts(crate::panels::length_matching::tab_view(ctx), window);
    let panel =
        crate::layout_probe::lay_out_texts(crate::panels::length_matching::panel_view(ctx), window);
    (tab.into_iter().chain(panel))
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// #4381 review: a member with a via on a stack that cannot place it is
/// "not measured" in the tab and the panel, never "all in band", and the
/// DRC run names the same member as not checked.
#[test]
fn a_member_on_a_stack_that_cannot_place_its_via_reads_not_measured() {
    use signex_engine::pcb::length_match::MemberStatus;
    use signex_types::pcb_stack::{LayerStack, StackLayerKind};

    let (mut app, path, _dir) = app();
    send(&mut app, LengthMatchingMsg::TabOpened);
    let group = add_ddr(&mut app);
    send(
        &mut app,
        LengthMatchingMsg::NetAdded {
            group,
            net: "DDR_DQ0".into(),
        },
    );
    let edited = board(&app, &path);
    let standard = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let healthy = LayerStack::derived(&standard.layers, standard.thickness);
    let mut unusable = healthy.clone();
    for row in &mut unusable.layers {
        if row.kind == StackLayerKind::Dielectric {
            row.thickness_mm = 0.0;
        }
    }
    let mut edited = edited;
    edited.vias.push(
        serde_json::from_value(json!({
            "uuid": Uuid::from_u128(21), "position": {"x": 28.40, "y": 0.0},
            "diameter": 0.6, "drill": 0.3, "net": 1
        }))
        .unwrap(),
    );
    // The board with `stack`, open in a new app with its Length Matching
    // tab: the member's status, what DRC names as not measured, the texts.
    let open_on = |stack: &LayerStack| {
        let mut on = edited.clone();
        on.stackup = Some(stack.clone());
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        app.open_pcb_tab(dir.path().join("board.snxpcb"), "board".into(), on.clone());
        send(&mut app, LengthMatchingMsg::TabOpened);
        let facts = app.document_view.panel_ctx.length_matching.clone();
        let row = facts.expect("facts").groups[0].members[0].clone();
        let unmeasured = signex_drc::length_groups::unmeasured_members(&on);
        (row.status, unmeasured, view_texts(&app))
    };

    let (status, unmeasured, texts) = open_on(&healthy);
    assert_eq!(status, MemberStatus::InBand);
    assert!(unmeasured.is_empty(), "control: {unmeasured:?}");
    assert!(
        texts.iter().any(|t| t == "all in band"),
        "control: {texts:?}"
    );

    let (status, unmeasured, texts) = open_on(&unusable);
    assert_eq!(status, MemberStatus::NotMeasured);
    assert_eq!(unmeasured.len(), 1, "{unmeasured:?}");
    assert_eq!(unmeasured[0].net, "DDR_DQ0");
    assert!(!texts.iter().any(|t| t == "all in band"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "not measured"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "1 not measured"), "{texts:?}");
}
