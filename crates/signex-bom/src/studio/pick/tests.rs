//! #2793 / mockup #113: cell maths, stock sharing, pick rules, Compare.

use super::*;
use crate::studio::{Overage, StudioSettings, compare_cells};
use crate::{BomRow, BomTable};

const BREAKS: [(u32, f64); 3] = [(1, 0.21), (10, 0.13), (100, 0.084)];

fn offer(distributor: &str, stock: u32, breaks: &[(u32, f64)]) -> Offer {
    Offer {
        distributor: distributor.into(),
        stock: Some(stock),
        breaks: breaks.to_vec(),
        moq: None,
        multiple: 1,
        supplier_pn: None,
        age: "1 h".into(),
    }
}

fn part(mpn: &str, offers: Vec<Offer>) -> ApprovedPart {
    ApprovedPart {
        mpn: mpn.into(),
        offers,
    }
}

fn line(id: &str, need: u32, parts: Vec<ApprovedPart>, rule: PickRule) -> LineSourcing {
    LineSourcing {
        id: id.into(),
        need,
        parts,
        lifecycle: None,
        rule,
    }
}

fn key(mpn: &str, distributor: &str) -> CellKey {
    CellKey {
        mpn: mpn.into(),
        distributor: distributor.into(),
    }
}

/// Preferred "P" at Mouser 0.20 and DigiKey 0.15; alternate "A" at LCSC
/// 0.10; every cell holds 1000.
fn two_parts() -> Vec<ApprovedPart> {
    vec![
        part(
            "P",
            vec![
                offer("Mouser", 1000, &[(1, 0.20)]),
                offer("DigiKey", 1000, &[(1, 0.15)]),
            ],
        ),
        part("A", vec![offer("LCSC", 1000, &[(1, 0.10)])]),
    ]
}

fn pick_of(line: LineSourcing) -> LinePick {
    resolve_picks(&[line]).picks.remove(0)
}

#[test]
fn order_qty_is_the_need_raised_to_the_moq_and_up_to_the_multiple() {
    let mut lcsc = offer(
        "LCSC",
        1_000_000,
        &[(10, 0.006), (100, 0.004), (1000, 0.001)],
    );
    lcsc.moq = Some(10);
    lcsc.multiple = 5;
    let at = |need| CellQuote::at(&lcsc, need).unwrap();
    assert_eq!(at(306).order_qty, 310);
    assert_eq!(at(306).order_text(), "MOQ 10 · ×5 · order 306 → 310");
    assert_eq!(at(3).order_qty, 10, "below the MOQ buys the MOQ");
    assert_eq!(at(11).order_qty, 15);
    assert_eq!(at(0).order_qty, 0);
    assert_eq!(at(0).extended, 0.0);

    // No stated MOQ: the smallest break; multiple 0 reads as 1.
    let mut plain = offer("D", 10, &[(5, 0.2)]);
    plain.multiple = 0;
    let quote = CellQuote::at(&plain, 2).unwrap();
    assert_eq!((quote.moq, quote.multiple, quote.order_qty), (5, 1, 5));
    assert_eq!(quote.order_text(), "MOQ 5 · order 2 → 5");
    assert!(CellQuote::at(&offer("D", 10, &[]), 2).is_none());
}

#[test]
fn the_break_is_the_largest_at_or_below_the_order_and_the_texts_say_so() {
    let mouser = offer("Mouser", 41_200, &BREAKS);
    let quote = CellQuote::at(&mouser, 306).unwrap();
    assert_eq!((quote.break_qty, quote.unit_price), (100, 0.084));
    assert_eq!(quote.price_text("EUR"), "0.084 € @100+");
    assert_eq!(quote.extended_text("EUR"), "25.70 € for 306");
    assert_eq!(CellQuote::at(&mouser, 99).unwrap().break_qty, 10);
    assert_eq!(CellQuote::at(&mouser, 100).unwrap().break_qty, 100);
    // Breaks stored out of order are read by quantity.
    let shuffled = offer("Mouser", 41_200, &[(100, 0.084), (1, 0.21), (10, 0.13)]);
    assert_eq!(CellQuote::at(&shuffled, 12).unwrap().unit_price, 0.13);
}

#[test]
fn the_saving_hint_shows_only_when_a_bigger_break_costs_less() {
    let lcsc = offer(
        "LCSC",
        1_200_000,
        &[(10, 0.006), (100, 0.004), (1000, 0.001)],
    );
    let saving = CellQuote::at(&lcsc, 410).unwrap();
    assert_eq!(saving.extended, 1.64);
    assert!(saving.saves);
    assert_eq!(
        saving.next_text("EUR").unwrap(),
        "1000+ → 0.001 €: buying 1000 costs 1.00 € vs 1.64 €"
    );

    // 1000 at 0.09 costs 90 against 10: only a muted note.
    let dear = offer("D", 5000, &[(1, 0.10), (1000, 0.09)]);
    let muted = CellQuote::at(&dear, 100).unwrap();
    assert!(!muted.saves);
    assert_eq!(muted.next_text("EUR").unwrap(), "next break 1000+ 0.090 €");

    // The stock cannot hold the bigger order: no hint.
    let thin = offer("LCSC", 500, &[(10, 0.006), (100, 0.004), (1000, 0.001)]);
    assert!(!CellQuote::at(&thin, 410).unwrap().saves);
    // Nothing above the top break.
    assert_eq!(CellQuote::at(&lcsc, 1000).unwrap().next_text("EUR"), None);
}

#[test]
fn cheapest_never_picks_an_out_of_stock_cell() {
    let parts = vec![part(
        "P",
        vec![
            offer("Cheap", 10, &[(1, 0.05)]),
            offer("Dear", 1000, &[(1, 0.10)]),
        ],
    )];
    let pick = pick_of(line("l", 100, parts.clone(), PickRule::CheapestInStock));
    assert_eq!(pick.cell, Some(key("P", "Dear")));
    assert!(!pick.short);

    let none = vec![part("P", vec![offer("Cheap", 10, &[(1, 0.05)])])];
    let pick = pick_of(line("l", 100, none, PickRule::CheapestInStock));
    assert_eq!(pick.cell, None);
    assert_eq!(pick.issues(), vec![StudioIssue::ShortStock]);
    let empty = pick_of(line("l", 100, vec![part("P", vec![])], PickRule::default()));
    assert_eq!(empty.issues(), vec![StudioIssue::NoPrice]);
}

#[test]
fn cheapest_compares_the_extended_cost_after_moq_and_multiple() {
    // 0.10 each but a MOQ of 100 costs 10.00; 0.12 each at 50 costs 6.00.
    let mut bound = offer("Bound", 1000, &[(1, 0.10)]);
    bound.moq = Some(100);
    let parts = vec![part("P", vec![bound, offer("Free", 1000, &[(1, 0.12)])])];
    let pick = pick_of(line("l", 50, parts, PickRule::CheapestInStock));
    assert_eq!(pick.cell, Some(key("P", "Free")));
}

#[test]
fn lines_sharing_a_part_and_distributor_add_their_needs_against_its_stock() {
    let parts = vec![part(
        "P",
        vec![
            offer("Mouser", 100, &[(1, 0.10)]),
            offer("DigiKey", 1000, &[(1, 0.12)]),
        ],
    )];
    let lines = [
        line("a", 60, parts.clone(), PickRule::CheapestInStock),
        line("b", 60, parts.clone(), PickRule::CheapestInStock),
    ];
    let resolved = resolve_picks(&lines);
    assert_eq!(resolved.picks[0].cell, Some(key("P", "Mouser")));
    assert_eq!(
        resolved.picks[1].cell,
        Some(key("P", "DigiKey")),
        "60 + 60 > 100 at Mouser"
    );
    assert!(resolved.picks.iter().all(|p| !p.short));
    assert_eq!(
        resolved.claims.total("p", "Mouser"),
        60,
        "MPN is normalised"
    );

    // Both fixed to the same cell: the amber uses the sum.
    let fixed = PickRule::Fixed(key("P", "Mouser"));
    let lines = [
        line("a", 60, parts.clone(), fixed.clone()),
        line("b", 60, parts.clone(), fixed),
    ];
    let picks = resolve_picks(&lines).picks;
    assert!(picks.iter().all(|p| p.short));
    assert_eq!(picks[0].issues(), vec![StudioIssue::ShortStock]);
    // One line alone fits.
    assert!(!resolve_picks(&lines[..1]).picks[0].short);
}

#[test]
fn preferred_first_takes_the_preferred_mpn_then_the_next_in_stock() {
    let pick = pick_of(line("l", 50, two_parts(), PickRule::PreferredFirst));
    assert_eq!(
        pick.cell,
        Some(key("P", "DigiKey")),
        "the preferred MPN's cheapest distributor, though A is cheaper"
    );
    assert!(!pick.alternate);

    let mut parts = two_parts();
    parts[0].offers.iter_mut().for_each(|o| o.stock = Some(5));
    let pick = pick_of(line("l", 50, parts, PickRule::PreferredFirst));
    assert_eq!(pick.cell, Some(key("A", "LCSC")));
    assert!(pick.alternate);
    assert!(pick.issues().contains(&StudioIssue::Alternate));
    assert!(!StudioIssue::Alternate.is_problem());
}

#[test]
fn cheapest_in_stock_may_buy_an_alternate_and_fixed_is_taken_as_given() {
    let pick = pick_of(line("l", 50, two_parts(), PickRule::CheapestInStock));
    assert_eq!(pick.cell, Some(key("A", "LCSC")));
    assert!(pick.alternate);
    assert_eq!(pick.quote.as_ref().unwrap().extended, 5.0);

    let fixed = PickRule::Fixed(key("P", "Mouser"));
    let pick = pick_of(line("l", 50, two_parts(), fixed));
    assert_eq!(pick.cell, Some(key("P", "Mouser")));
    assert!(!pick.alternate);

    // A Fixed cell that no longer exists picks nothing, not another cell.
    let gone = PickRule::Fixed(key("P", "Nowhere"));
    assert_eq!(pick_of(line("l", 50, two_parts(), gone)).cell, None);
}

#[test]
fn a_fixed_pick_survives_a_price_change_and_a_stock_loss() {
    let rule = PickRule::Fixed(key("P", "Mouser"));
    let mut parts = two_parts();
    assert_eq!(
        pick_of(line("l", 50, parts.clone(), rule.clone())).cell,
        Some(key("P", "Mouser"))
    );
    // The alternate gets far cheaper and the pick's own price rises.
    parts[1].offers[0].breaks = vec![(1, 0.001)];
    parts[0].offers[0].breaks = vec![(1, 0.90)];
    let refreshed = pick_of(line("l", 50, parts.clone(), rule.clone()));
    assert_eq!(refreshed.cell, Some(key("P", "Mouser")));
    assert_eq!(refreshed.quote.unwrap().unit_price, 0.90);

    // Out of stock: same cell, and the line says Short stock.
    parts[0].offers[0].stock = Some(0);
    let starved = pick_of(line("l", 50, parts, rule));
    assert_eq!(starved.cell, Some(key("P", "Mouser")));
    assert!(starved.short);
    assert_eq!(starved.issues(), vec![StudioIssue::ShortStock]);
}

#[test]
fn an_nrnd_or_eol_preferred_part_is_flagged_and_still_picked() {
    for word in ["NRND", "eol", " EOL "] {
        let mut sourcing = line("l", 50, two_parts(), PickRule::PreferredFirst);
        sourcing.lifecycle = Some(word.into());
        let pick = pick_of(sourcing);
        assert_eq!(pick.cell, Some(key("P", "DigiKey")), "not refused");
        assert_eq!(pick.issues(), vec![StudioIssue::PreferredLifecycle]);
    }
    for word in ["Active", ""] {
        let mut sourcing = line("l", 50, two_parts(), PickRule::PreferredFirst);
        sourcing.lifecycle = Some(word.into());
        assert!(pick_of(sourcing).issues().is_empty());
    }
}

fn studio_model(need: u32) -> StudioModel {
    let row = BomRow {
        references: vec!["C1".into()],
        qty: 1,
        fitted_qty: 1,
        footprint: "C_0805".into(),
        library_row: Some("lib/c".into()),
        custom: [("MPN".to_string(), "P".to_string())].into(),
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row.insert(
        "lib/c".into(),
        vec![PriceQuote {
            distributor: "Mouser".into(),
            currency: "EUR".into(),
            stock: Some(1000),
            breaks: vec![(1, 0.20)],
            age: "1 h".into(),
        }],
    );
    let settings = StudioSettings {
        build_quantity: need,
        overage: Overage::NONE,
        ..Default::default()
    };
    let table = BomTable {
        rows: vec![row],
        ..Default::default()
    };
    StudioModel::build(Some(&table), &book, &settings)
}

#[test]
fn the_picks_reach_the_line_as_status_and_price() {
    let mut model = studio_model(50);
    assert_eq!(model.lines[0].need, 50);
    let mut sourcing = LineSourcing::for_line(
        &model.lines[0],
        two_parts(),
        None,
        PickRule::CheapestInStock,
    );
    let resolved = resolve_picks(std::slice::from_ref(&sourcing));
    model.apply_picks(&resolved.picks);
    let line = &model.lines[0];
    assert_eq!(line.supplier.as_deref(), Some("LCSC"));
    assert_eq!(
        (line.unit_price, line.line_total, line.buy_qty),
        (Some(0.10), Some(5.0), Some(50))
    );
    assert_eq!(line.issues, vec![StudioIssue::Alternate]);
    assert_eq!(model.stats.total, Some(5.0));
    assert_eq!(
        model.counts().issues,
        0,
        "Alternate is a status, not an issue"
    );

    // The NRND preferred part is an issue the filter counts.
    sourcing.lifecycle = Some("NRND".into());
    model.apply_picks(&resolve_picks(&[sourcing]).picks);
    assert_eq!(
        model.lines[0].issues,
        vec![StudioIssue::PreferredLifecycle, StudioIssue::Alternate]
    );
    assert_eq!(model.counts().issues, 1);
}

#[test]
fn bulk_pick_cheapest_changes_only_the_ticked_lines() {
    let lines = [
        line("one", 50, two_parts(), PickRule::PreferredFirst),
        line("two", 50, two_parts(), PickRule::PreferredFirst),
        line("three", 50, two_parts(), PickRule::PreferredFirst),
        line(
            "four",
            50,
            vec![part("P", vec![offer("Cheap", 1, &[(1, 0.05)])])],
            PickRule::PreferredFirst,
        ),
    ];
    let ticked: BTreeSet<String> = ["one", "three", "four"].map(String::from).into();
    let picks = pick_cheapest(&lines, &ticked);
    let ids: Vec<&str> = picks.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        ["one", "three"],
        "line two is not ticked; four has no stock"
    );
    assert!(picks.iter().all(|p| p.cell == key("A", "LCSC")));
    assert!(pick_cheapest(&lines, &BTreeSet::new()).is_empty());
}

#[test]
fn compare_cells_show_stock_price_and_pn_and_flag_the_cheapest_in_stock() {
    let mut parts = two_parts();
    parts[0].offers[0].supplier_pn = Some("M-1".into());
    parts[0].offers.push(offer("Newark", 10, &[(1, 0.01)]));
    let sourcing = line("l", 50, parts, PickRule::CheapestInStock);
    let resolved = resolve_picks(std::slice::from_ref(&sourcing));
    let distributors: Vec<String> = ["DigiKey", "LCSC", "Mouser", "Newark", "Farnell"]
        .map(String::from)
        .into();
    let cells = compare_cells(
        &sourcing,
        &resolved.picks[0],
        &resolved.claims,
        &distributors,
        "EUR",
    );

    let lcsc = cells[1].as_ref().unwrap();
    assert!(lcsc.cheapest && lcsc.chosen && !lcsc.out_of_stock);
    assert_eq!(
        (lcsc.mpn.as_str(), lcsc.price_text.as_str()),
        ("A", "0.100 € @1+")
    );
    assert_eq!(lcsc.stock_text(), "1000 in stock");

    let mouser = cells[2].as_ref().unwrap();
    assert_eq!(mouser.supplier_pn.as_deref(), Some("M-1"));
    assert!(!mouser.cheapest && !mouser.chosen);

    let newark = cells[3].as_ref().unwrap();
    assert!(newark.out_of_stock && !newark.cheapest, "0.01 but 10 < 50");
    assert_eq!(newark.stock_text(), "10 < 50");

    assert_eq!(cells[0].as_ref().unwrap().mpn, "P");
    assert!(cells[4].is_none(), "Farnell carries none of the parts");
}

#[test]
fn the_book_supplies_parts_by_mpn_and_the_distributor_columns() {
    let mut book = PriceBook::default();
    let quote = |distributor: &str, currency: &str| PriceQuote {
        distributor: distributor.into(),
        currency: currency.into(),
        stock: Some(5),
        breaks: vec![(1, 1.0)],
        age: "2 d".into(),
    };
    book.by_mpn.insert(
        mpn_key("RC0402"),
        vec![quote("Mouser", "EUR"), quote("DigiKey", "USD")],
    );
    book.by_row
        .insert("lib/x".into(), vec![quote("LCSC", "eur")]);
    let mpns = ["rc0402", "other"].map(String::from);
    let parts = approved_parts(&book, &mpns, Some("EUR"));
    assert_eq!(parts[0].offers.len(), 1);
    assert_eq!(parts[0].offers[0].distributor, "Mouser");
    assert!(parts[1].offers.is_empty());
    assert_eq!(book_distributors(&book, Some("EUR")), ["LCSC", "Mouser"]);
    assert_eq!(
        book_distributors(&book, None),
        ["DigiKey", "LCSC", "Mouser"]
    );
}
