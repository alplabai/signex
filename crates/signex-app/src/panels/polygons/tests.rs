//! Mockup row 178: the Polygon Manager's model, shared by the tab and the
//! PCB panel's Polygons mode.

use std::path::PathBuf;

use signex_i18n::{I18n, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::*;

fn pour(n: u128, layer: &str, net: &str, state: PourState) -> PourRow {
    PourRow {
        zone: Uuid::from_u128(n),
        name: format!("{net}_{n}"),
        net: net.to_owned(),
        layer: layer.to_owned(),
        layer_place: 1,
        order: (state != PourState::Shelved).then_some(1),
        state,
        unfilled: None,
        clearance_mm: 0.3,
        min_width_mm: 0.254,
        islands_below_mm2: 2.5,
        dead_copper: true,
        area_mm2: Some(10.0),
        pieces: Some(1),
        islands_removed: Some(0),
    }
}

fn board() -> PathBuf {
    PathBuf::from("dcdc-buck.snxpcb")
}

fn facts() -> PolygonFacts {
    PolygonFacts {
        board: board(),
        read_only: false,
        rows: vec![
            pour(1, "Top Layer", "VIN_12V", PourState::Poured),
            pour(2, "Top Layer", "GND", PourState::Poured),
            pour(3, "Bottom Layer", "GND", PourState::Shelved),
            pour(4, "Bottom Layer", "", PourState::NotFilled),
        ],
    }
}

fn zones(rows: &[&PourRow]) -> Vec<u128> {
    rows.iter().map(|row| row.zone.as_u128()).collect()
}

fn apply(ui: &mut PolygonsUi, msg: PolygonMsg) {
    ui.apply(&msg);
}

#[test]
fn the_filters_keep_the_layer_net_and_state_together() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [1, 2, 3, 4]);
    apply(
        &mut ui,
        PolygonMsg::NetFilterPicked {
            board: board(),
            net: Some("GND".into()),
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [2, 3]);
    apply(
        &mut ui,
        PolygonMsg::LayerFilterPicked {
            board: board(),
            layer: Some("Bottom Layer".into()),
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [3]);
    apply(
        &mut ui,
        PolygonMsg::StateFilterPicked {
            board: board(),
            state: Some(PourState::Poured),
        },
    );
    assert!(ui.tab_rows(&facts, I18n::en_us_ref()).is_empty());
}

/// Mockup row 178: the name filter keeps the pours whose name or net holds
/// its text, ignoring case, together with the other filters.
#[test]
fn the_name_filter_matches_a_name_or_a_net_ignoring_case() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    apply(
        &mut ui,
        PolygonMsg::NameFilterTyped {
            board: board(),
            text: "gnd".into(),
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [2, 3]);
    apply(
        &mut ui,
        PolygonMsg::LayerFilterPicked {
            board: board(),
            layer: Some("Bottom Layer".into()),
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [3]);
    apply(
        &mut ui,
        PolygonMsg::NameFilterTyped {
            board: board(),
            text: String::new(),
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [3, 4]);
}

#[test]
fn the_shelved_page_lists_only_shelved_pours() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    apply(
        &mut ui,
        PolygonMsg::SubTabPicked {
            board: board(),
            tab: PolygonSubTab::Shelved,
        },
    );
    assert_eq!(zones(&ui.tab_rows(&facts, I18n::en_us_ref())), [3]);
}

#[test]
fn a_click_ticks_one_row_and_ticks_add_and_remove() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    let zone = |n| Uuid::from_u128(n);
    apply(
        &mut ui,
        PolygonMsg::RowTicked {
            board: board(),
            zone: zone(1),
            on: true,
        },
    );
    apply(
        &mut ui,
        PolygonMsg::RowTicked {
            board: board(),
            zone: zone(3),
            on: true,
        },
    );
    assert_eq!(ui.selected_in(&facts), [zone(1), zone(3)]);
    assert_eq!(ui.current_in(&facts).map(|r| r.zone), Some(zone(3)));
    apply(
        &mut ui,
        PolygonMsg::RowTicked {
            board: board(),
            zone: zone(3),
            on: false,
        },
    );
    assert_eq!(
        ui.current,
        Some(zone(1)),
        "the detail moves to a ticked row"
    );
    apply(
        &mut ui,
        PolygonMsg::RowClicked {
            board: board(),
            zone: zone(2),
        },
    );
    assert_eq!(ui.selected_in(&facts), [zone(2)]);
    apply(
        &mut ui,
        PolygonMsg::ShownTicked {
            board: board(),
            zones: vec![zone(1), zone(4)],
            on: true,
        },
    );
    assert_eq!(ui.selected_in(&facts), [zone(1), zone(2), zone(4)]);
}

#[test]
fn state_made_for_another_board_starts_over() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    apply(
        &mut ui,
        PolygonMsg::RowClicked {
            board: PathBuf::from("other.snxpcb"),
            zone: Uuid::from_u128(1),
        },
    );
    assert!(ui.selected_in(&facts).is_empty(), "not this board's ticks");
    assert!(ui.current_in(&facts).is_none());
    apply(
        &mut ui,
        PolygonMsg::SubTabPicked {
            board: board(),
            tab: PolygonSubTab::BulkEdit,
        },
    );
    assert!(
        ui.selected.is_empty(),
        "following a new board drops the ticks"
    );
    assert_eq!(ui.sub_tab, PolygonSubTab::BulkEdit);
}

#[test]
fn the_panel_chip_keeps_the_pours_that_need_attention() {
    let facts = facts();
    let mut ui = PolygonsUi::default();
    assert_eq!(ui.panel_rows(&facts).len(), 4);
    apply(
        &mut ui,
        PolygonMsg::AttentionPicked {
            board: board(),
            on: true,
        },
    );
    assert_eq!(zones(&ui.panel_rows(&facts)), [3, 4]);
}

#[test]
fn a_bulk_field_reads_mixed_when_the_rows_differ() {
    let mut facts = facts();
    facts.rows[1].clearance_mm = 0.25;
    facts.rows[1].dead_copper = false;
    let all: Vec<&PourRow> = facts.rows.iter().collect();
    assert_eq!(shared_value(&all, PourField::MinWidth), Some(0.254));
    assert_eq!(shared_value(&all, PourField::Clearance), None);
    assert_eq!(shared_dead_copper(&all), None);
    assert_eq!(shared_dead_copper(&all[2..]), Some(true));
    assert_eq!(shared_value(&[], PourField::Clearance), None);
}

#[test]
fn the_layers_and_nets_lists_name_each_once() {
    let facts = facts();
    assert_eq!(facts.layers(), ["Top Layer", "Bottom Layer"]);
    assert_eq!(facts.nets(), ["GND", "VIN_12V"]);
    assert_eq!(facts.count(PourState::Shelved), 1);
}

#[test]
fn the_page_and_mode_text_comes_from_the_catalog() {
    let i18n = I18n::en_us_ref();
    assert_eq!(
        t!(i18n, ids::POLYGON_MANAGER_PAGE).into_string(),
        "Polygons"
    );
    assert_eq!(
        t!(i18n, ids::POLYGON_MANAGER_OPEN).into_string(),
        "Open Polygon Manager"
    );
    let names: Vec<String> = PolygonSubTab::ALL
        .iter()
        .map(|tab| t!(i18n, tab.message()).into_string())
        .collect();
    assert_eq!(names, ["Pours", "Shelved", "Bulk edit"]);
}

#[test]
fn an_empty_clearance_reads_as_the_board_clearance() {
    assert_eq!(PourField::Clearance.read(""), Some(0.0));
    assert_eq!(PourField::Clearance.read("  "), Some(0.0));
    assert_eq!(PourField::Clearance.read("0.4 mm"), Some(0.4));
    assert_eq!(
        PourField::MinWidth.read(""),
        None,
        "only Clearance has a default"
    );
    assert_eq!(PourField::IslandsBelow.read("wide"), None);
}

#[test]
fn a_change_of_ticks_or_of_the_board_drops_the_typed_text() {
    let mut ui = PolygonsUi::default();
    let bulk = |text: &str| PolygonMsg::BulkTyped {
        board: board(),
        field: PourField::MinWidth,
        text: text.into(),
    };
    apply(&mut ui, bulk("0.3"));
    let ticked = PolygonMsg::RowTicked {
        board: board(),
        zone: Uuid::from_u128(2),
        on: true,
    };
    apply(&mut ui, ticked);
    assert!(
        ui.bulk_drafts.is_empty(),
        "typed for the rows ticked before"
    );
    apply(&mut ui, bulk("0.4"));
    let cell = PolygonMsg::FieldTyped {
        board: board(),
        zone: Uuid::from_u128(1),
        field: PourField::Clearance,
        text: "0.6".into(),
    };
    apply(&mut ui, cell);
    ui.drop_drafts_of(&PathBuf::from("another.snxpcb"));
    assert_eq!(
        ui.draft(Uuid::from_u128(1), PourField::Clearance),
        Some("0.6")
    );
    ui.drop_drafts_of(&board());
    assert!(ui.drafts.is_empty() && ui.bulk_drafts.is_empty());
}

/// The text the keypad's decimal key types on a comma layout into the
/// tab's field showing "77" on `tab`, once `typed` has put it there
/// (#2182); pours 1 and 2 are ticked.
fn keypad_decimal_typed(tab: PolygonSubTab, typed: PolygonMsg) -> String {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.polygons = Some(facts());
    ctx.pcb_panel.polygons.board = Some(board());
    ctx.pcb_panel.polygons.selected = [1, 2].map(Uuid::from_u128).into();
    ctx.pcb_panel.polygons.sub_tab = tab;
    ctx.pcb_panel.polygons.apply(&typed);
    let messages =
        crate::keypad_probe::keypad_decimal_in(|| view(&ctx), iced::Size::new(1400.0, 900.0), "77");
    crate::keypad_probe::last_typed(messages, |m| match m {
        PanelMsg::PcbPanel(PcbPanelMsg::Polygons(
            PolygonMsg::FieldTyped { text, .. } | PolygonMsg::BulkTyped { text, .. },
        )) => Some(text),
        _ => None,
    })
}

/// #2182: on a comma layout the keypad's decimal key types `.` in each
/// typed cell of the pour table: Clearance, Min Width and Islands Below.
#[test]
fn the_keypad_decimal_key_types_a_point_in_each_pour_cell() {
    for field in PourField::ALL {
        let typed = keypad_decimal_typed(
            PolygonSubTab::Pours,
            PolygonMsg::FieldTyped {
                board: board(),
                zone: Uuid::from_u128(1),
                field,
                text: "77".into(),
            },
        );
        assert!(
            typed.contains('.') && !typed.contains(','),
            "{field:?}: {typed:?}"
        );
    }
}

/// #2182: on a comma layout the keypad's decimal key types `.` in each
/// field of the Bulk edit bar.
#[test]
fn the_keypad_decimal_key_types_a_point_in_each_bulk_field() {
    for field in PourField::ALL {
        let typed = keypad_decimal_typed(
            PolygonSubTab::BulkEdit,
            PolygonMsg::BulkTyped {
                board: board(),
                field,
                text: "77".into(),
            },
        );
        assert!(
            typed.contains('.') && !typed.contains(','),
            "{field:?}: {typed:?}"
        );
    }
}

#[test]
fn builds_on_both_themes_with_and_without_a_board() {
    let (app, _boot) = crate::app::Signex::new();
    for id in ThemeId::BUILTINS {
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.tokens = theme_tokens(*id);
        let _ = view(&ctx);
        let _ = panel_view(&ctx);
        ctx.polygons = Some(facts());
        ctx.pcb_panel.polygons.board = Some(board());
        ctx.pcb_panel.polygons.selected = [1, 2].map(Uuid::from_u128).into();
        ctx.pcb_panel.polygons.current = Some(Uuid::from_u128(1));
        for tab in PolygonSubTab::ALL {
            ctx.pcb_panel.polygons.sub_tab = tab;
            let _ = view(&ctx);
        }
        let _ = panel_view(&ctx);
    }
}

/// How far `text` starts in from the left edge of the innermost scroller
/// holding it.
fn offset_in_pane(
    scrolls: &[crate::layout_probe::LaidOutScroll],
    text: &crate::layout_probe::LaidOutText,
) -> f32 {
    let pane = scrolls
        .iter()
        .filter(|s| s.bounds.contains(text.bounds.center()))
        .min_by(|a, b| {
            let area = |s: &&crate::layout_probe::LaidOutScroll| s.bounds.width * s.bounds.height;
            area(a).total_cmp(&area(b))
        })
        .expect("a scroller holds the text");
    text.bounds.x - pane.bounds.x
}

/// #3529: the page's panes pad their own content, so their scrollers keep
/// only the bar's room and not a dock panel's side insets: the table pane's
/// note starts at its own padding and the selected pour's name at the
/// detail column's edge, in Light and Dark.
#[test]
fn the_page_panes_keep_their_own_insets() {
    use crate::layout_probe::{lay_out_scrollables, lay_out_texts};
    const TAB: iced::Size = iced::Size::new(1400.0, 900.0);
    let (app, _boot) = crate::app::Signex::new();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.tokens = theme_tokens(id);
        ctx.polygons = Some(facts());
        ctx.pcb_panel.polygons.board = Some(board());
        ctx.pcb_panel.polygons.current = Some(Uuid::from_u128(1));
        let pour = facts().rows[0].name.clone();
        let laid = lay_out_texts(view(&ctx), TAB);
        let scrolls = lay_out_scrollables(view(&ctx), TAB);
        // The detail column comes after the table in the tree.
        let name = laid
            .iter()
            .rev()
            .find(|t| t.text == pour)
            .expect("the detail's name");
        let at = offset_in_pane(&scrolls, name);
        assert!(at.abs() < 0.5, "{id:?}: the name starts {at} px in");

        apply(
            &mut ctx.pcb_panel.polygons,
            PolygonMsg::NameFilterTyped {
                board: board(),
                text: "no such pour".into(),
            },
        );
        let none = t!(ctx.i18n, ids::POLYGON_MANAGER_NO_MATCH).into_string();
        let laid = lay_out_texts(view(&ctx), TAB);
        let scrolls = lay_out_scrollables(view(&ctx), TAB);
        let note = laid
            .iter()
            .find(|t| t.text == none)
            .expect("the no-match note");
        let at = offset_in_pane(&scrolls, note);
        assert!(
            (at - SP.l).abs() < 0.5,
            "{id:?}: the note starts {at} px in"
        );
    }
}
