//! #2793 as the app draws it: the Compare suppliers columns, the Sourcing
//! pane's cells and notes, the pick rule control and the selection bar.

use iced::Size;
use signex_output::bom::studio::{CellQuote, StudioColumn, compare_cells};
use signex_types::project::{BomLineAlternates, BomVariantPick};

use super::tests::{LINE_1, LINE_2, app_with, sourced_built};
use super::{ColumnMode, SourcingEvent};
use crate::app::Signex;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::tests_data::{send, tab};
use crate::app::state::ProjectId;
use crate::layout_probe::{LaidOutText, lay_out_inputs, lay_out_texts, messages_on_click};

/// Wide enough for the three supplier groups beside the pinned columns.
const WINDOW: Size = Size::new(2000.0, 1000.0);

fn texts(app: &Signex, id: ProjectId) -> Vec<LaidOutText> {
    lay_out_texts(app.view_bom_studio_tab(id), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn has(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

fn compare(app: &mut Signex, id: ProjectId) {
    send(
        app,
        id,
        TabEvent::Sourcing(SourcingEvent::ModePicked(ColumnMode::Compare)),
    );
}

#[test]
fn compare_suppliers_draws_each_suppliers_group_and_calls_supplier_chosen() {
    let (mut app, id) = app_with(&[]);
    let before = texts(&app, id);
    assert!(has(&before, "Supplier") && !has(&before, "Chosen"));
    assert!(!has(&before, "Stock") || !has(&before, "€ @ qty"));
    compare(&mut app, id);
    let t = texts(&app, id);
    for label in [
        "Chosen",
        "Stock",
        "€ @ qty",
        "Supplier PN",
        "Mouser",
        "DigiKey",
        "LCSC",
    ] {
        assert!(
            has(&t, label),
            "{label} in {:?}",
            t.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
    }
    assert!(!has(&t, "Supplier"), "the heading is Chosen now");
    // The cheapest in-stock price, and the amber 0 of an LCSC without stock.
    assert!(has(&t, "0.084 € @100+"));
    assert!(has(&t, "0.050 € @1+"));
    assert!(has(&t, "0"));
    // The details column folds away.
    assert!(!has(&t, "Cross-probe to schematic"));
    // Back to Chosen supplier: the details are back.
    send(
        &mut app,
        id,
        TabEvent::Sourcing(SourcingEvent::ModePicked(ColumnMode::Chosen)),
    );
    assert!(has(&texts(&app, id), "Cross-probe to schematic"));
}

#[test]
fn the_compare_cells_flag_the_cheapest_in_stock_and_never_an_out_of_stock_price() {
    let (app, id) = app_with(&[]);
    let built = tab(&app, id).built.as_ref().unwrap();
    let line = built.sourcing.line(LINE_1).unwrap();
    let pick = built.sourcing.pick(LINE_1).unwrap();
    let suppliers: Vec<String> = ["Mouser", "DigiKey", "LCSC"].map(String::from).to_vec();
    let cells = compare_cells(
        &line.sourcing,
        pick,
        &built.sourcing.resolution.claims,
        &suppliers,
        "EUR",
    );
    let [Some(mouser), Some(digikey), Some(lcsc)] = &cells[..] else {
        panic!("every supplier carries a part: {cells:?}");
    };
    assert!(mouser.cheapest && mouser.chosen && !mouser.out_of_stock);
    assert_eq!(mouser.price_text, "0.084 € @100+");
    assert!(!digikey.cheapest && !digikey.chosen);
    assert_eq!(
        (digikey.mpn.as_str(), digikey.price_text.as_str()),
        ("A-1", "0.090 € @1+")
    );
    assert!(
        lcsc.out_of_stock && !lcsc.cheapest,
        "an amber 0, never cheapest"
    );
    assert_eq!(lcsc.stock, Some(0));
}

#[test]
fn the_sourcing_pane_shows_the_line_its_rule_and_the_cells_texts() {
    let (app, id) = app_with(&[]);
    let t = texts(&app, id);
    for label in [
        "Sourcing",
        "need 306 (300 + 2 %)",
        "3 MPNs × 3 distributors",
        "Overage",
        "%",
        "project",
        "Preferred MPN first",
        "Cheapest in stock",
        "Fixed",
        "Add MPN",
        "Price breaks",
        "+ Distributor",
        "Approved MPN · priority",
        "Preferred",
        "Yageo",
        "Active",
        "NRND",
        "0.084 € @100+",
        "25.70 € for 306",
        "MOQ 1 · order 306 → 306",
        "41 200 in stock",
        "120 < 306",
        "0 < 306",
    ] {
        assert!(
            has(&t, label),
            "{label} in {:?}",
            t.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
    }
    // The line's "2 %" is the overage box (a text field, so not a laid-out
    // text) showing "2", with the "%" label right after it on the row of the
    // "Overage" label.
    let inputs = lay_out_inputs(app.view_bom_studio_tab(id), WINDOW);
    let same_row = |a: &LaidOutText, b: &LaidOutText| {
        a.bounds.y < b.bounds.y + b.bounds.height && b.bounds.y < a.bounds.y + a.bounds.height
    };
    let shown = inputs
        .iter()
        .filter(|input| input.text == "2")
        .any(|input| {
            let right = input.bounds.x + input.bounds.width;
            let percent = t.iter().any(|p| {
                p.text == "%"
                    && same_row(p, input)
                    && p.bounds.x >= right - 1.0
                    && p.bounds.x - right < 40.0
            });
            let label = t
                .iter()
                .any(|l| l.text == "Overage" && same_row(l, input) && l.bounds.x < input.bounds.x);
            percent && label
        });
    assert!(
        shown,
        "an Overage box showing 2 with % after it: inputs {:?}",
        inputs
            .iter()
            .map(|i| (&i.text, i.bounds))
            .collect::<Vec<_>>()
    );
    // And the box's 2 is the line's own percentage, tagged project.
    let line = tab(&app, id)
        .model()
        .and_then(|model| model.lines.iter().find(|line| line.id == LINE_1))
        .expect("line 1");
    assert_eq!(crate::bom_overage::percent_text(line.overage), "2");
    assert!(!line.overage_is_override, "the tag says project");
    // A part a distributor does not carry is a dash and "not carried".
    assert!(has(&t, "not carried"));
}

#[test]
fn the_saving_note_shows_only_when_a_bigger_order_costs_less() {
    let (app, id) = app_with(&[]);
    let t = texts(&app, id);
    // B-2 at DigiKey: 306 at 0.30 is 91.80, 500 at 0.04 is 20.00.
    assert!(has(
        &t,
        "500+ → 0.040 €: buying 500 costs 20.00 € vs 91.80 €"
    ));
    // P-1 at Mouser: the next break costs more, so only the muted line.
    assert!(has(&t, "next break 1000+ 0.050 €"));
    assert!(!t.iter().any(|t| t.text.contains("buying 1000")));
    let built = tab(&app, id).built.as_ref().unwrap();
    let line = built.sourcing.line(LINE_1).unwrap();
    let saves = |part: usize, offer: usize| {
        let held = &line.sourcing.parts[part].offers[offer];
        CellQuote::at(held, line.sourcing.need).unwrap().saves
    };
    assert!(saves(2, 0), "B-2");
    assert!(!saves(0, 0), "P-1 at Mouser");
}

#[test]
fn stock_shared_with_another_line_turns_a_cell_amber() {
    let (mut app, id) = app_with(&[]);
    send(&mut app, id, TabEvent::LineSelected(LINE_2.into()));
    let built = tab(&app, id).built.as_ref().unwrap();
    let second = built.sourcing.line(LINE_2).unwrap();
    // 400 would hold its own 306, but line 1 already takes 306 of them.
    assert!(built.sourcing.cell_state(second, 0, 0).short);
    assert!(built.sourcing.pick(LINE_2).unwrap().cell.is_none());
    assert!(has(&texts(&app, id), "400 < 306"));
}

#[test]
fn the_hover_and_the_price_breaks_toggle_show_the_tiers() {
    let (mut app, id) = app_with(&[]);
    assert!(!has(&texts(&app, id), "1000+"), "a hover, not a table");
    send(
        &mut app,
        id,
        TabEvent::Sourcing(SourcingEvent::BreaksToggled),
    );
    let t = texts(&app, id);
    for tier in ["1+", "10+", "100+", "1000+"] {
        assert!(has(&t, tier), "{tier}");
    }
    assert!(has(&t, "0.084 €"));
}

#[test]
fn a_press_on_a_compare_price_sends_the_pick_and_the_rule_control_sends_its_rule() {
    let (mut app, id) = app_with(&[]);
    compare(&mut app, id);
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, "0.090 € @1+");
    assert!(!sent.is_empty());
    for message in sent {
        let _ = app.update(message);
    }
    let (rule, fixed) = app.document_state.projects[0].data.bom_pick_of(LINE_1);
    assert_eq!(rule, signex_types::project::BomPickRule::Fixed);
    assert_eq!(fixed.map(|c| c.mpn.as_str()), Some("A-1"));
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, "Cheapest in stock");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(
        app.document_state.projects[0].data.bom_pick_of(LINE_1).0,
        signex_types::project::BomPickRule::CheapestInStock
    );
}

#[test]
fn ticked_lines_stack_a_block_each_and_the_selection_bar_offers_the_bulk_pick() {
    let (mut app, id) = app_with(&[]);
    assert!(!has(&texts(&app, id), "Pick cheapest in stock"));
    send(&mut app, id, TabEvent::LineChecked(LINE_1.into()));
    send(&mut app, id, TabEvent::LineChecked("mpn:Q-1".into()));
    let t = texts(&app, id);
    assert!(has(&t, "2 lines selected"));
    assert!(has(&t, "Pick cheapest in stock"));
    assert!(has(&t, "2 selected lines, one block each"));
    assert_eq!(
        t.iter()
            .filter(|t| t.text == "Approved MPN · priority")
            .count(),
        2,
        "a matrix for each line"
    );
}

#[test]
fn a_variant_override_the_project_no_longer_has_is_kept_with_a_note() {
    let stored = vec![BomLineAlternates {
        line: LINE_1.into(),
        variants: [("Gone".to_string(), BomVariantPick::default())].into(),
        ..Default::default()
    }];
    let built = sourced_built(&stored, None);
    assert_eq!(
        built.sourcing.line(LINE_1).unwrap().override_variants,
        vec!["Gone".to_string()]
    );
    let (app, id) = app_with(&stored);
    assert!(has(
        &texts(&app, id),
        "Variant Gone is no longer in the project. Its sourcing for this line is kept."
    ));
    // The chooser lists the same nineteen columns in Compare mode, all three
    // supplier groups ticked.
    let tab = tab(&app, id);
    assert!(
        tab.sourcing
            .shown_compare
            .contains(&StudioColumn::PerSupplier("LCSC".into()))
    );
}
