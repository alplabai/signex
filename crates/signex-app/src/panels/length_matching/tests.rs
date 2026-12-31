//! #2797, mockup row 107: the view state of the Length Matching pair and
//! what the tab and the dock panel draw from the same rows.

use std::path::PathBuf;

use signex_engine::pcb::length_match::MemberStatus;
use signex_types::pcb_length::LengthTopology;
use uuid::Uuid;

use super::*;
use crate::app::Signex;
use crate::layout_probe::lay_out_texts;
use crate::panels::PanelContext;

const GROUP: Uuid = Uuid::from_u128(7);

fn member(net: &str, length: f64, status: MemberStatus) -> LengthMemberRow {
    LengthMemberRow {
        net: net.into(),
        length_mm: Some(length),
        delta_mm: Some(length - 28.5),
        status,
        pair: None,
    }
}

fn facts() -> LengthMatchingFacts {
    LengthMatchingFacts {
        board: PathBuf::from("/b/board.snxpcb"),
        read_only: false,
        groups: vec![LengthGroupRow {
            uuid: GROUP,
            name: "DDR_DQ".into(),
            rule: "MatchedLengths_DDR_DQ".into(),
            target_mm: 28.5,
            tolerance_mm: 0.25,
            topology: LengthTopology::Chain,
            members: vec![
                member("DDR_DQ0", 28.40, MemberStatus::InBand),
                member("DDR_DQ6", 28.91, MemberStatus::Over),
            ],
            skew_mm: None,
            applied_skew_mm: None,
            skew_rule: None,
            spread: None,
            spread_mm: Some(0.51),
            has_rule: true,
        }],
        nets: vec!["CLK".into(), "DDR_DQ0".into(), "DDR_DQ6".into()],
        routing: Vec::new(),
    }
}

fn context(facts: Option<LengthMatchingFacts>) -> PanelContext {
    let (app, _boot) = Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.length_matching = facts;
    ctx
}

fn texts(element: iced::Element<'_, crate::panels::PanelMsg>) -> Vec<String> {
    lay_out_texts(element, iced::Size::new(1200.0, 900.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn a_header_click_folds_a_panel_group_and_a_member_click_picks_its_group() {
    let mut ui = LengthMatchingUi::default();
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::GroupToggled(GROUP));
    assert!(ui.closed.contains(&GROUP));
    ui.apply(&LengthMatchingMsg::GroupToggled(GROUP));
    assert!(!ui.closed.contains(&GROUP));
    ui.apply(&LengthMatchingMsg::FieldTyped {
        field: LengthField::Target,
        text: "30".into(),
    });
    ui.apply(&LengthMatchingMsg::MemberClicked {
        group: GROUP,
        net: "DDR_DQ6".into(),
    });
    assert_eq!(ui.current, Some(GROUP));
    assert_eq!(ui.selected.as_deref(), Some("DDR_DQ6"));
    assert!(
        ui.drafts.is_empty(),
        "text typed for no group goes when one is picked"
    );
}

#[test]
fn another_board_starts_the_view_state_afresh() {
    let mut ui = LengthMatchingUi::default();
    ui.follow(std::path::Path::new("/a.snxpcb"));
    ui.apply(&LengthMatchingMsg::GroupPicked(GROUP));
    ui.follow(std::path::Path::new("/a.snxpcb"));
    assert_eq!(ui.current, Some(GROUP), "the same board keeps it");
    ui.follow(std::path::Path::new("/b.snxpcb"));
    assert_eq!(ui.current, None);
}

#[test]
fn the_out_of_band_filter_keeps_groups_with_a_member_outside() {
    let rows = facts();
    assert!(LengthFilter::OutOfBand.shows(&rows.groups[0]));
    let mut in_band = rows.groups[0].clone();
    in_band.members.truncate(1);
    assert!(!LengthFilter::OutOfBand.shows(&in_band));
    assert!(LengthFilter::All.shows(&in_band));
}

/// One group with both members in the band and its spread over its skew,
/// checked to be so: DRC's rule fails it and the tab's pill says so.
fn rev4381_over_skew_context() -> PanelContext {
    use signex_engine::pcb::length_match::Skew;

    let mut rows = facts();
    let group = &mut rows.groups[0];
    group.members.truncate(1);
    let dq6 = member("DDR_DQ6", 28.743, MemberStatus::InBand);
    group.members.push(dq6);
    group.skew_mm = Some(0.25);
    group.applied_skew_mm = Some(0.25);
    group.spread_mm = Some(0.343);
    group.spread = Some(Skew {
        longest: "DDR_DQ6".into(),
        longest_mm: 28.743,
        shortest: "DDR_DQ0".into(),
        shortest_mm: 28.4,
        spread_mm: 0.343,
        skew_mm: 0.25,
        is_over: true,
    });
    assert_eq!(group.out_of_band(), 0, "control: both members in band");
    assert!(
        LengthFilter::OutOfBand.shows(group),
        "control: Out of band only lists the group"
    );
    let ctx = context(Some(rows));
    let tab = texts(tab_view(&ctx));
    assert!(
        shows(&tab, "skew 0.343 / 0.25 mm"),
        "control: the tab's pill: {tab:?}"
    );
    ctx
}

#[test]
fn rev4381_the_panel_never_calls_a_group_over_its_skew_all_in_band() {
    let panel = texts(panel_view(&rev4381_over_skew_context()));
    assert!(shows(&panel, "DDR_DQ"), "control: the group: {panel:?}");
    assert!(!shows(&panel, "all in band"), "panel: {panel:?}");
}

#[test]
fn rev4381_the_panel_names_the_spread_of_a_group_over_its_skew() {
    let panel = texts(panel_view(&rev4381_over_skew_context()));
    assert!(shows(&panel, "DDR_DQ"), "control: the group: {panel:?}");
    assert!(panel.iter().any(|t| t.contains("0.343")), "{panel:?}");
}

#[test]
fn rev4381_the_tab_toolbar_never_calls_a_board_over_its_skew_all_in_band() {
    let tab = texts(tab_view(&rev4381_over_skew_context()));
    assert!(!shows(&tab, "all in band"), "tab: {tab:?}");
}

/// #4365: a group with a skew shows its spread against the skew in the
/// tab's header, and one over its skew passes the out-of-band filter even
/// with every member in the band.
#[test]
fn a_skew_group_shows_its_spread_and_is_out_of_band_when_over() {
    use signex_engine::pcb::length_match::Skew;

    let mut rows = facts();
    let group = &mut rows.groups[0];
    group.members.truncate(1);
    let dq6 = member("DDR_DQ6", 28.743, MemberStatus::InBand);
    group.members.push(dq6);
    group.skew_mm = Some(0.25);
    group.applied_skew_mm = Some(0.25);
    group.spread = Some(Skew {
        longest: "DDR_DQ6".into(),
        longest_mm: 28.743,
        shortest: "DDR_DQ0".into(),
        shortest_mm: 28.4,
        spread_mm: 0.343,
        skew_mm: 0.25,
        is_over: true,
    });
    assert_eq!(group.out_of_band(), 0);
    assert!(LengthFilter::OutOfBand.shows(group));
    let shown = texts(tab_view(&context(Some(rows.clone()))));
    let over = "skew 0.343 / 0.25 mm";
    assert!(shown.iter().any(|t| t == over), "{shown:?}");

    let group = &mut rows.groups[0];
    group.spread = None;
    assert!(!LengthFilter::OutOfBand.shows(group));
    let shown = texts(tab_view(&context(Some(rows))));
    assert!(shown.iter().any(|t| t == "skew max 0.25 mm"), "{shown:?}");
}

/// #4454: a group a written rule holds to a skew shows its spread against
/// the rule's skew in the tab and the panel, and names the rule; a group
/// with its own skew names none.
#[test]
fn a_rule_held_group_shows_the_rules_skew_and_names_the_rule() {
    let mut rows = facts();
    let group = &mut rows.groups[0];
    group.applied_skew_mm = Some(0.25);
    group.skew_rule = Some("ddr_skew".into());
    let ctx = context(Some(rows.clone()));
    for (view, shown) in [
        ("tab", texts(tab_view(&ctx))),
        ("panel", texts(panel_view(&ctx))),
    ] {
        assert!(shows(&shown, "skew max 0.25 mm"), "{view}: {shown:?}");
        assert!(shows(&shown, "from rule ddr_skew"), "{view}: {shown:?}");
        assert!(!shows(&shown, "spread 0.51 mm"), "{view}: {shown:?}");
    }

    let group = &mut rows.groups[0];
    group.skew_mm = Some(0.25);
    group.skew_rule = None;
    let ctx = context(Some(rows));
    let shown = texts(tab_view(&ctx));
    assert!(shows(&shown, "skew max 0.25 mm"), "{shown:?}");
    assert!(
        !shown.iter().any(|t| t.starts_with("from rule")),
        "{shown:?}"
    );
}

/// #4366: the rule box carries a Skew label and the header reads the
/// group's spread from `spread_mm`, a dash while there is none; a group
/// with a skew shows the spread once, in its pill.
#[test]
fn the_header_shows_the_skew_field_and_the_spread() {
    let mut rows = facts();
    let shown = texts(tab_view(&context(Some(rows.clone()))));
    assert!(shows(&shown, "Skew"), "{shown:?}");
    assert!(shows(&shown, "spread 0.51 mm"), "{shown:?}");
    rows.groups[0].spread_mm = None;
    let shown = texts(tab_view(&context(Some(rows.clone()))));
    assert!(shows(&shown, "spread -"), "{shown:?}");

    let group = &mut rows.groups[0];
    group.skew_mm = Some(0.25);
    group.applied_skew_mm = Some(0.25);
    group.spread_mm = Some(0.51);
    let shown = texts(tab_view(&context(Some(rows))));
    assert!(shows(&shown, "skew max 0.25 mm"), "the pill: {shown:?}");
    assert!(
        !shown.iter().any(|t| t.starts_with("spread ")),
        "no separate readout: {shown:?}"
    );
}

#[test]
fn the_panel_and_the_tab_draw_the_same_group() {
    let ctx = context(Some(facts()));
    for (view, shown) in [
        ("panel", texts(panel_view(&ctx))),
        ("tab", texts(tab_view(&ctx))),
    ] {
        for wanted in [
            "DDR_DQ",
            "DDR_DQ0",
            "DDR_DQ6",
            "Rule: MatchedLengths_DDR_DQ",
        ] {
            assert!(
                shown.iter().any(|t| t == wanted),
                "{view}: {wanted} in {shown:?}"
            );
        }
        assert!(
            shown.iter().any(|t| t == "1 out of band"),
            "{view}: {shown:?}"
        );
    }
    let tab = texts(tab_view(&ctx));
    assert!(tab.iter().any(|t| t == "Add Group"), "{tab:?}");
    assert!(tab.iter().any(|t| t == "Show as panel"), "{tab:?}");
}

#[test]
fn the_tab_edits_the_picked_group_only() {
    let mut ctx = context(Some(facts()));
    let before = texts(tab_view(&ctx));
    assert!(!before.iter().any(|t| t == "Delete group"), "{before:?}");
    ctx.length_matching_ui
        .follow(std::path::Path::new("/b/board.snxpcb"));
    ctx.length_matching_ui
        .apply(&LengthMatchingMsg::GroupPicked(GROUP));
    let after = texts(tab_view(&ctx));
    assert!(after.iter().any(|t| t == "Delete group"), "{after:?}");
    assert!(after.iter().any(|t| t == "Edit DDR_DQ"), "{after:?}");
}

#[test]
fn without_a_board_the_tab_says_so() {
    let ctx = context(None);
    let shown = texts(tab_view(&ctx));
    assert!(shown.iter().any(|t| t == "No board"), "{shown:?}");
}

// #3462: the rows the mockup draws, the callout, the confirm, the panel.

fn shows(shown: &[String], wanted: &str) -> bool {
    shown.iter().any(|t| t == wanted)
}

#[test]
fn the_tab_shows_lengths_pills_the_rule_box_and_the_topology_legend() {
    let ctx = context(Some(facts()));
    let shown = texts(tab_view(&ctx));
    for wanted in [
        "Member",
        "Length (mm)",
        "Δ target",
        "27.50",
        "28.50",
        "29.50",
        "28.40",
        "28.91",
        "ok",
        "over",
        "rule",
        "Open in Rules",
        "Star",
        "Fly-by",
        "Show on board",
    ] {
        assert!(shows(&shown, wanted), "{wanted} in {shown:?}");
    }
}

#[test]
fn an_over_member_says_by_how_much_to_shorten_it() {
    let rows = facts();
    let group = &rows.groups[0];
    let over = &group.members[1];
    let excess = over.excess_mm(group.tolerance_mm).expect("out of band");
    assert!((excess - 0.16).abs() < 1e-9, "{excess}");
    assert_eq!(group.members[0].excess_mm(group.tolerance_mm), None);
    let (app, _boot) = Signex::new();
    let line = super::tab_grid::help_line(
        &app.ui_state.i18n,
        group,
        over,
        excess,
        over.delta_mm.unwrap(),
    )
    .into_string()
    .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(
        line,
        "DDR_DQ6 is 0.16 mm over the band (28.25–28.75 mm; +0.41 mm from target 28.50). \
         Shorten its route by at least 0.16 mm; tuning only adds length, so it cannot fix a \
         long member."
    );
}

#[test]
fn delete_group_asks_first_and_offers_the_rule() {
    let mut ctx = context(Some(facts()));
    let ui = &mut ctx.length_matching_ui;
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::GroupDeleteAsked(GROUP));
    assert_eq!(
        ui.deleting,
        Some(DeleteAsk {
            group: GROUP,
            also_rule: false
        })
    );
    ui.apply(&LengthMatchingMsg::DeleteRuleToggled(true));
    let shown = texts(tab_view(&ctx));
    assert!(shows(&shown, "Delete group DDR_DQ?"), "{shown:?}");
    assert!(shows(&shown, "Cancel"), "{shown:?}");
    assert!(
        shows(&shown, "Also delete rule MatchedLengths_DDR_DQ"),
        "{shown:?}"
    );
    assert_eq!(
        ctx.length_matching_ui.deleting.map(|ask| ask.also_rule),
        Some(true)
    );
    ctx.length_matching_ui
        .apply(&LengthMatchingMsg::GroupDeleteCancelled);
    assert_eq!(ctx.length_matching_ui.deleting, None);
    assert!(!shows(&texts(tab_view(&ctx)), "Delete group DDR_DQ?"));
}

#[test]
fn delete_group_offers_no_rule_the_project_lacks() {
    let mut no_rule = facts();
    no_rule.groups[0].has_rule = false;
    let mut ctx = context(Some(no_rule));
    let ui = &mut ctx.length_matching_ui;
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::GroupDeleteAsked(GROUP));
    let shown = texts(tab_view(&ctx));
    assert!(shows(&shown, "Delete group DDR_DQ?"), "{shown:?}");
    assert!(
        !shows(&shown, "Also delete rule MatchedLengths_DDR_DQ"),
        "{shown:?}"
    );
    assert!(
        shows(
            &shown,
            "The project has no rule MatchedLengths_DDR_DQ to delete."
        ),
        "{shown:?}"
    );
}

#[test]
fn a_dragged_member_is_let_go_by_a_drop_or_a_release_elsewhere() {
    let mut ui = LengthMatchingUi::default();
    ui.apply(&LengthMatchingMsg::MemberDragged {
        group: GROUP,
        net: "DDR_DQ6".into(),
    });
    assert_eq!(
        ui.dragging,
        Some(MemberDrag {
            from: GROUP,
            net: "DDR_DQ6".into()
        })
    );
    ui.apply(&LengthMatchingMsg::MemberDropped(Uuid::from_u128(9)));
    assert_eq!(ui.dragging, None);
    ui.apply(&LengthMatchingMsg::MemberDragged {
        group: GROUP,
        net: "DDR_DQ6".into(),
    });
    ui.apply(&LengthMatchingMsg::DragEnded);
    assert_eq!(ui.dragging, None);
}

/// #3519: the tab's "rule" and "routing" tags take the colours of the dock
/// panel's tag pill, the neutral chip, in every theme.
#[test]
fn the_tabs_tag_pills_match_the_panels_neutral_chip() {
    use signex_types::theme::{ThemeId, theme_tokens};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let panel = signex_widgets::compact_group::CompactGroupStyle::from_tokens(&tokens, 12.0);
        let tab = crate::styles::pill_colors(&tokens, super::tab_grid::TAG_TONE);
        assert_eq!(tab, (panel.tag_pill.fill, panel.tag_pill.ink), "{id:?}");
    }
}

/// #3519: the pointer leaving the tab with a member held ends the drag; a
/// release out there may be taken by another widget and never reach it.
#[test]
fn a_dragged_member_is_let_go_when_the_pointer_leaves_the_tab() {
    use iced::mouse::Event as Mouse;
    let mut ctx = context(Some(facts()));
    let ui = &mut ctx.length_matching_ui;
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::MemberDragged {
        group: GROUP,
        net: "DDR_DQ6".into(),
    });
    let window = iced::Size::new(1200.0, 900.0);
    let mut sim: iced_test::Simulator<'_, crate::panels::PanelMsg> =
        iced_test::Simulator::with_size(iced::Settings::default(), window, tab_view(&ctx));
    let mut move_to = |x: f32, y: f32| {
        let position = iced::Point::new(x, y);
        sim.point_at(position);
        let _ = sim.simulate([iced::Event::Mouse(Mouse::CursorMoved { position })]);
    };
    move_to(600.0, 450.0);
    move_to(1300.0, 450.0);
    let messages: Vec<_> = sim.into_messages().collect();
    assert!(
        messages.iter().any(|m| matches!(
            m,
            crate::panels::PanelMsg::LengthMatching(LengthMatchingMsg::DragEnded)
        )),
        "{messages:?}"
    );
}

#[test]
fn typing_in_a_group_header_picks_that_group() {
    let mut ui = LengthMatchingUi::default();
    ui.apply(&LengthMatchingMsg::RuleTyped {
        group: GROUP,
        field: LengthField::Target,
        text: "30".into(),
    });
    assert_eq!(ui.current, Some(GROUP));
    assert_eq!(
        ui.drafts.get(&LengthField::Target).map(String::as_str),
        Some("30")
    );
}

#[test]
fn the_panel_filter_takes_one_group_and_the_panel_has_its_footer() {
    let mut rows = facts();
    let other = LengthGroupRow {
        uuid: Uuid::from_u128(8),
        name: "USB_D".into(),
        ..rows.groups[0].clone()
    };
    rows.groups.push(other.clone());
    let filter = LengthFilter::Group(GROUP);
    assert!(filter.shows(&rows.groups[0]));
    assert!(!filter.shows(&other));
    rows.routing = vec!["DDR_DQ6".into()];
    let ctx = context(Some(rows));
    let shown = texts(panel_view(&ctx));
    assert!(shows(&shown, "routing"), "{shown:?}");
    assert!(
        shows(
            &shown,
            "Same groups and rules as the tab. Click a row to highlight it."
        ),
        "{shown:?}"
    );
    assert!(shows(&texts(tab_view(&ctx)), "routing"));
}

#[test]
fn a_panel_group_filter_does_not_hide_groups_in_the_tab() {
    let mut rows = facts();
    rows.groups.push(LengthGroupRow {
        uuid: Uuid::from_u128(8),
        name: "USB_D".into(),
        ..rows.groups[0].clone()
    });
    let mut ctx = context(Some(rows));
    let ui = &mut ctx.length_matching_ui;
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::FilterPicked(LengthFilter::Group(GROUP)));
    let panel = texts(panel_view(&ctx));
    assert!(!shows(&panel, "USB_D"), "the panel shows its one group");
    let tab = texts(tab_view(&ctx));
    assert!(shows(&tab, "DDR_DQ"), "{tab:?}");
    assert!(shows(&tab, "USB_D"), "the tab reads it as All: {tab:?}");
}

#[test]
fn the_esc_ladder_reads_the_confirm_the_tab_paints() {
    let mut ctx = context(Some(facts()));
    assert!(!delete_confirm_shown(&ctx));
    let ui = &mut ctx.length_matching_ui;
    ui.follow(std::path::Path::new("/b/board.snxpcb"));
    ui.apply(&LengthMatchingMsg::GroupDeleteAsked(GROUP));
    assert!(delete_confirm_shown(&ctx));
    // A read-only board paints no confirm, so Esc must not claim one.
    let mut read_only = facts();
    read_only.read_only = true;
    ctx.length_matching = Some(read_only);
    assert!(!delete_confirm_shown(&ctx));
}

/// #3479 S64, mockup row 107: with no groups the tab's hint card is centred
/// and at most 440 mockup px wide, not a full-width card at the left.
#[test]
fn the_tabs_no_groups_hint_is_centred_and_capped() {
    use crate::layout_probe::find;

    let mut empty = facts();
    empty.groups.clear();
    let ctx = context(Some(empty));
    let window = iced::Size::new(1200.0, 900.0);
    let laid = lay_out_texts(tab_view(&ctx), window);
    let widest = super::view::EMPTY_MAX;
    let (left, right) = ((window.width - widest) / 2.0, (window.width + widest) / 2.0);
    // The scroller's bar room shifts the centre by a few px.
    let slack = 20.0;
    let title = find(&laid, "No length-matching groups").bounds;
    assert!(title.x >= left - slack, "{title:?} starts left of {left}");
    let body = laid
        .iter()
        .find(|t| {
            t.text
                .starts_with("This board has no length-matching groups")
        })
        .expect("the hint's body")
        .bounds;
    assert!(
        body.x + body.width <= right + slack,
        "{body:?} ends right of {right}"
    );
}

/// #3479 S64, mockup row 107: the toolbar's out-of-band count is a pill,
/// the kit's status pill height, not a bare caption in the toolbar.
#[test]
fn the_toolbars_out_of_band_count_is_a_pill() {
    use crate::kit::list_box::PILL_HEIGHT;
    use crate::layout_probe::{frame_around, lay_out_frames};

    let ctx = context(Some(facts()));
    let window = iced::Size::new(1200.0, 900.0);
    let frames = lay_out_frames(tab_view(&ctx), window);
    // The toolbar's count is the topmost one; the group rows repeat it.
    let count = lay_out_texts(tab_view(&ctx), window)
        .into_iter()
        .filter(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == "1 out of band")
        .min_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y))
        .expect("the toolbar's out-of-band count")
        .bounds;
    let pill = frame_around(&frames, count);
    assert!(
        (pill.height - PILL_HEIGHT).abs() < 0.5,
        "{pill:?} around {count:?}"
    );
}

/// #3529: the dock panel scrolls its groups in one scroller, the full width
/// of the panel with only the bar's room kept: no pane scroller around it
/// and no second side inset, so the group bands and rules reach both edges.
#[test]
fn the_panel_scrolls_its_groups_in_one_full_width_scroller() {
    use crate::dock::{DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH};
    use crate::layout_probe::lay_out_scrollables;
    use crate::panels::{PanelBody, PanelKind, panel_body, view_panel};
    let ctx = context(Some(facts()));
    assert!(matches!(
        panel_body(PanelKind::LengthMatching, &ctx),
        PanelBody::Own(_)
    ));
    for width in [DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH] {
        for height in [120.0, 1600.0] {
            let window = iced::Size::new(width, height);
            let scrolls = lay_out_scrollables(view_panel(PanelKind::LengthMatching, &ctx), window);
            assert_eq!(scrolls.len(), 1, "{width}x{height}: {scrolls:?}");
            let list = &scrolls[0].bounds;
            assert!(
                list.x.abs() < 0.5 && (list.width - width).abs() < 0.5,
                "{width}x{height}: {list:?}"
            );
        }
    }
}
