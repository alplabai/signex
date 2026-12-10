//! #2793: the sourcing of a line follows the rule the project stores, a
//! stale Fixed cell keeps its warning, and stock is shared between lines.

use std::collections::BTreeSet;

use signex_types::project::{BomFixedCell, BomLineAlternates, BomPickRule};

use super::*;
use crate::{BomRow, BomTable, PriceBook, PriceQuote};

fn quote(distributor: &str, stock: u32, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: distributor.into(),
        currency: "EUR".into(),
        stock: Some(stock),
        breaks: breaks.to_vec(),
        age: "1 h".into(),
    }
}

fn row(references: &[&str], library_row: &str, mpn: &str, alternates: &[&str]) -> BomRow {
    let fitted = u32::try_from(references.len()).unwrap();
    BomRow {
        references: references.iter().map(|r| r.to_string()).collect(),
        qty: fitted,
        fitted_qty: fitted,
        value: references[0].into(),
        footprint: "R_0402".into(),
        library_row: Some(library_row.into()),
        custom: [("MPN".to_string(), mpn.to_string())].into_iter().collect(),
        alternates: alternates.iter().map(|a| a.to_string()).collect(),
        ..Default::default()
    }
}

const LINE_A: &str = "lib/ra";
const LINE_B: &str = "lib/rb";

/// Line A (300 needed): preferred P-1 at Mouser 0.20 and DigiKey 0.15,
/// alternate A-1 at LCSC 0.10. Line B (300 needed): P-1 at DigiKey only,
/// 400 in stock.
fn fixture() -> (BomTable, PriceBook, RowFactsBook) {
    let table = BomTable {
        rows: vec![
            row(&["R1", "R2", "R3"], LINE_A, "P-1", &["lib/alt"]),
            row(&["R4", "R5", "R6"], LINE_B, "P-1", &[]),
        ],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row.insert(
        LINE_A.into(),
        vec![
            quote("Mouser", 1000, &[(1, 0.20)]),
            quote("DigiKey", 1000, &[(1, 0.15)]),
        ],
    );
    book.by_row
        .insert(LINE_B.into(), vec![quote("DigiKey", 400, &[(1, 0.15)])]);
    book.by_row
        .insert("lib/alt".into(), vec![quote("LCSC", 1000, &[(1, 0.10)])]);
    let mut facts = RowFactsBook::new();
    facts.insert(
        "lib/alt".into(),
        RowFacts {
            mpn: "A-1".into(),
            manufacturer: Some("Yageo".into()),
            lifecycle: Some("Active".into()),
        },
    );
    (table, book, facts)
}

fn settings() -> StudioSettings {
    StudioSettings {
        build_quantity: 100,
        overage: Overage::NONE,
        ..Default::default()
    }
}

fn built(stored: &[BomLineAlternates]) -> (StudioModel, Sourcing) {
    let (table, book, facts) = fixture();
    let mut model = StudioModel::build(Some(&table), &book, &settings());
    let sourcing = Sourcing::build(&table, &model, &book, &facts, stored, None);
    model.apply_sourcing(&sourcing);
    (model, sourcing)
}

fn built_in(stored: &[BomLineAlternates], variant: &str) -> Sourcing {
    let (table, book, facts) = fixture();
    let model = StudioModel::build(Some(&table), &book, &settings());
    Sourcing::build(&table, &model, &book, &facts, stored, Some(variant))
}

fn stored(pick: BomPickRule, fixed: Option<(&str, &str)>) -> Vec<BomLineAlternates> {
    vec![BomLineAlternates {
        line: LINE_A.into(),
        rows: vec!["lib/alt".into()],
        pick,
        fixed: fixed.map(|(mpn, distributor)| BomFixedCell {
            mpn: mpn.into(),
            distributor: distributor.into(),
            unknown: Default::default(),
        }),
        ..Default::default()
    }]
}

fn cell_of(sourcing: &Sourcing, id: &str) -> Option<(String, String)> {
    let cell = sourcing.pick(id)?.cell.as_ref()?;
    Some((cell.mpn.clone(), cell.distributor.clone()))
}

fn at(mpn: &str, distributor: &str) -> Option<(String, String)> {
    Some((mpn.into(), distributor.into()))
}

#[test]
fn each_pick_rule_chooses_by_its_own_rule() {
    let (model, sourcing) = built(&[]);
    assert_eq!(cell_of(&sourcing, LINE_A), at("P-1", "DigiKey"), "default");
    assert_eq!(model.lines[0].supplier.as_deref(), Some("DigiKey"));

    let (_, cheapest) = built(&stored(BomPickRule::CheapestInStock, None));
    assert_eq!(cell_of(&cheapest, LINE_A), at("A-1", "LCSC"));

    let fixed = stored(BomPickRule::Fixed, Some(("P-1", "Mouser")));
    let (model, fixed) = built(&fixed);
    assert_eq!(cell_of(&fixed, LINE_A), at("P-1", "Mouser"));
    assert_eq!(model.lines[0].supplier.as_deref(), Some("Mouser"));
    assert_eq!(model.lines[0].unit_price, Some(0.20));
    assert_eq!(model.lines[0].line_total, Some(60.0));
}

#[test]
fn a_rule_comes_back_the_same_after_a_save_and_a_reopen() {
    for stored in [
        stored(BomPickRule::PreferredFirst, None),
        stored(BomPickRule::CheapestInStock, None),
        stored(BomPickRule::Fixed, Some(("P-1", "Mouser"))),
    ] {
        let kept: Vec<BomLineAlternates> =
            serde_json::from_value(serde_json::to_value(&stored).unwrap()).unwrap();
        let (_, before) = built(&stored);
        let (_, after) = built(&kept);
        assert_eq!(before.resolution, after.resolution, "{stored:?}");
    }
}

#[test]
fn a_fixed_cell_that_is_gone_warns_and_stays_saved() {
    let gone = stored(BomPickRule::Fixed, Some(("P-1", "Nowhere")));
    let (model, sourcing) = built(&gone);
    let pick = sourcing.pick(LINE_A).unwrap();
    assert!(pick.cell.is_none() && pick.fixed_gone);
    assert!(model.lines[0].issues.contains(&StudioIssue::FixedGone));
    assert!(model.lines[0].has_problem());
    assert_eq!(model.lines[0].supplier, None, "nothing is bought instead");
    // The stored cell is data, not something the build rewrites.
    assert_eq!(gone[0].fixed.as_ref().unwrap().distributor, "Nowhere");
    assert_eq!(StudioIssue::FixedGone.label(), "Fixed pick not offered");
    // An MPN no longer approved is the same.
    let (_, other) = built(&stored(BomPickRule::Fixed, Some(("X-9", "Mouser"))));
    assert!(other.pick(LINE_A).unwrap().fixed_gone);
}

#[test]
fn lines_sharing_an_mpn_and_distributor_add_their_needs_against_its_stock() {
    let (model, sourcing) = built(&[]);
    // A takes 300 of DigiKey's 400 for P-1; B needs 300 more.
    assert_eq!(cell_of(&sourcing, LINE_A), at("P-1", "DigiKey"));
    assert_eq!(cell_of(&sourcing, LINE_B), None);
    assert!(model.lines[1].issues.contains(&StudioIssue::ShortStock));
    let b = sourcing.line(LINE_B).unwrap();
    assert!(sourcing.cell_state(b, 0, 0).short, "400 < 300 + 300");
    let a = sourcing.line(LINE_A).unwrap();
    let digikey = a.sourcing.parts[0]
        .offers
        .iter()
        .position(|o| o.distributor == "DigiKey")
        .unwrap();
    let state = sourcing.cell_state(a, 0, digikey);
    assert!(!state.short && state.chosen && !state.cheapest);
    let lcsc = sourcing.cell_state(a, 1, 0);
    assert!(
        lcsc.cheapest && !lcsc.chosen,
        "A-1 at LCSC is cheaper still"
    );
}

#[test]
fn the_bulk_pick_names_a_cell_for_each_ticked_line_with_stock() {
    let both: BTreeSet<String> = [LINE_A.to_string(), LINE_B.to_string()].into();
    let (_, sourcing) = built(&stored(BomPickRule::Fixed, Some(("P-1", "DigiKey"))));
    let bulk = sourcing.cheapest_for(&both);
    let named: Vec<(&str, &str, &str)> = bulk
        .iter()
        .map(|b| {
            (
                b.id.as_str(),
                b.cell.mpn.as_str(),
                b.cell.distributor.as_str(),
            )
        })
        .collect();
    assert_eq!(
        named,
        vec![(LINE_A, "A-1", "LCSC"), (LINE_B, "P-1", "DigiKey")],
        "A moves to LCSC, which frees DigiKey's stock for B"
    );
    // Only B ticked: A keeps its Fixed claim, so B finds no stock and is
    // left out, not changed.
    let only_b: BTreeSet<String> = [LINE_B.to_string()].into();
    assert!(sourcing.cheapest_for(&only_b).is_empty());
}

#[test]
fn a_line_without_a_part_has_no_sourcing_and_an_alternate_is_named_by_its_row() {
    let (_, sourcing) = built(&[]);
    let a = sourcing.line(LINE_A).unwrap();
    assert_eq!(a.sourcing.parts.len(), 2);
    assert!(a.is_own(0) && !a.is_own(1));
    assert_eq!(a.facts[1].row.as_deref(), Some("lib/alt"));
    assert_eq!(a.facts[1].manufacturer.as_deref(), Some("Yageo"));
    assert_eq!(a.part_named(" a-1 "), Some(1));
    assert_eq!(a.stored_key.as_deref(), Some(LINE_A));
}

#[test]
fn a_variant_uses_its_override_when_it_has_one_else_the_lines_own() {
    use signex_types::project::BomVariantPick;
    let mut stored = stored(BomPickRule::Fixed, Some(("P-1", "Mouser")));
    stored[0].variants.insert(
        "Lite".into(),
        BomVariantPick {
            rows: Vec::new(),
            pick: BomPickRule::CheapestInStock,
            fixed: None,
            unknown: Default::default(),
        },
    );
    // Base and a variant with no override: the line's own rule and rows.
    assert_eq!(
        cell_of(&built_in(&stored, "Other"), LINE_A),
        at("P-1", "Mouser")
    );
    let own = built_in(&stored, "Other");
    assert_eq!(own.line(LINE_A).unwrap().sourcing.parts.len(), 2);
    // Lite: no alternates, the cheapest rule; the stale name is listed.
    let lite = built_in(&stored, "Lite");
    let line = lite.line(LINE_A).unwrap();
    assert_eq!(
        line.sourcing.parts.len(),
        1,
        "the override has no alternate"
    );
    assert_eq!(cell_of(&lite, LINE_A), at("P-1", "DigiKey"));
    assert_eq!(line.override_variants, vec!["Lite".to_string()]);
    // The override is data of the line, never dropped by a build.
    assert!(stored[0].variants.contains_key("Lite"));
}

#[test]
fn the_tiers_list_the_break_that_fits_each_quantity() {
    let offer = Offer {
        distributor: "Mouser".into(),
        stock: Some(10),
        breaks: vec![(10, 0.13), (100, 0.084)],
        moq: None,
        multiple: 1,
        supplier_pn: None,
        age: String::new(),
    };
    assert_eq!(
        tier_prices(&offer),
        vec![
            (1, None),
            (10, Some(0.13)),
            (100, Some(0.084)),
            (1000, Some(0.084))
        ]
    );
}

/// #3758: with no currency asked or priced, the first offer's currency is
/// chosen before the offers are filtered, so a pick in another currency is
/// no price and never added into the total.
#[test]
fn picks_in_another_currency_are_flagged_not_added_into_the_total() {
    let table = BomTable {
        rows: vec![
            row(&["R1"], "lib/x1", "X-1", &["lib/eur"]),
            row(&["R2"], "lib/x2", "X-2", &["lib/usd"]),
        ],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row
        .insert("lib/eur".into(), vec![quote("LCSC", 1000, &[(1, 0.10)])]);
    let usd = PriceQuote {
        currency: "USD".into(),
        ..quote("Mouser", 1000, &[(1, 0.50)])
    };
    book.by_row.insert("lib/usd".into(), vec![usd]);
    let mut facts = RowFactsBook::new();
    for (key, mpn) in [("lib/eur", "E-1"), ("lib/usd", "U-1")] {
        let named = RowFacts {
            mpn: mpn.into(),
            ..Default::default()
        };
        facts.insert(key.into(), named);
    }
    let mut model = StudioModel::build(Some(&table), &book, &settings());
    assert_eq!(model.currency, None, "no line of its own is priced");
    let sourcing = Sourcing::build(&table, &model, &book, &facts, &[], None);
    model.apply_sourcing(&sourcing);
    assert_eq!(model.lines[0].line_total, Some(10.0));
    assert_eq!(model.lines[1].line_total, None);
    assert!(model.lines[1].issues.contains(&StudioIssue::NoPrice));
    assert_eq!(model.stats.total, Some(10.0));
}

/// #3758: the currency the sourcing chose is the model's, so every view of
/// the total names it.
#[test]
fn the_model_takes_the_currency_the_sourcing_chose() {
    let table = BomTable {
        rows: vec![row(&["R1"], "lib/x1", "X-1", &["lib/eur"])],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row
        .insert("lib/eur".into(), vec![quote("LCSC", 1000, &[(1, 0.10)])]);
    let mut model = StudioModel::build(Some(&table), &book, &settings());
    assert_eq!(model.currency, None, "no line of its own is priced");
    let sourcing = Sourcing::build(&table, &model, &book, &RowFactsBook::new(), &[], None);
    model.apply_sourcing(&sourcing);
    assert_eq!(model.currency.as_deref(), Some("EUR"));
    assert_eq!(model.stats.total, Some(10.0));
}
