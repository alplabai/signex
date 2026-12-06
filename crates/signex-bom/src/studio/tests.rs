//! #2793 / mockup #113: need and overage, stats, filters, sort, columns.

use std::collections::BTreeMap;

use super::*;
use crate::PriceQuote;

fn quote(distributor: &str, currency: &str, stock: u32, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: distributor.into(),
        currency: currency.into(),
        stock: Some(stock),
        breaks: breaks.to_vec(),
        age: "2 h".into(),
    }
}

fn row(
    references: &[&str],
    value: &str,
    footprint: &str,
    library_row: Option<&str>,
    custom: &[(&str, &str)],
) -> BomRow {
    let fitted = references.len() as u32;
    BomRow {
        references: references.iter().map(|r| r.to_string()).collect(),
        qty: fitted,
        fitted_qty: fitted,
        value: value.into(),
        footprint: footprint.into(),
        library_row: library_row.map(str::to_string),
        custom: custom
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<BTreeMap<_, _>>(),
        ..Default::default()
    }
}

/// 10uF (priced, two alternates), 10k, 22uF (short stock), a header with no
/// MPN, a test point with neither MPN nor footprint, and a DNP diode.
fn fixture() -> (BomTable, PriceBook) {
    let mut ten_uf = row(
        &["C1", "C2", "C5"],
        "10uF",
        "C_0805",
        Some("lib/c10"),
        &[("MPN", "GRM21BR71E106KA73L"), ("Manufacturer", "Murata")],
    );
    ten_uf.description = "Capacitor MLCC 25V X7R".into();
    ten_uf.alternates = vec!["lib/alt1".into(), "lib/alt2".into()];
    let mut diode = row(&["D2"], "B340A", "SMA", None, &[("MPN", "B340A-13-F")]);
    diode.fitted_qty = 0;
    diode.not_fitted_qty = 1;
    let table = BomTable {
        rows: vec![
            ten_uf,
            row(
                &["R1", "R2", "R3", "R4"],
                "10k",
                "R_0402",
                Some("lib/r10k"),
                &[("MPN", "RC0402FR-0710KL")],
            ),
            row(
                &["C3", "C4"],
                "22uF",
                "C_1206",
                Some("lib/c22"),
                &[("MPN", "GRM31CR61C226ME15L")],
            ),
            row(&["J2"], "Conn_01x04", "PinHeader_1x04", None, &[]),
            row(&["TP1", "TP2"], "TestPoint", "", None, &[]),
            diode,
        ],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row.insert(
        "lib/c10".into(),
        vec![quote(
            "Mouser",
            "EUR",
            41_200,
            &[(1, 0.21), (10, 0.13), (100, 0.084)],
        )],
    );
    book.by_row.insert(
        "lib/r10k".into(),
        vec![quote(
            "LCSC",
            "EUR",
            1_200_000,
            &[(10, 0.006), (100, 0.004), (1000, 0.001)],
        )],
    );
    book.by_row.insert(
        "lib/c22".into(),
        vec![quote("DigiKey", "EUR", 100, &[(1, 0.162)])],
    );
    (table, book)
}

fn settings() -> StudioSettings {
    StudioSettings {
        build_quantity: 100,
        ..Default::default()
    }
}

fn model() -> StudioModel {
    let (table, book) = fixture();
    StudioModel::build(Some(&table), &book, &settings())
}

fn firsts(lines: &[&StudioLine]) -> Vec<String> {
    lines.iter().map(|l| l.designators[0].clone()).collect()
}

fn query(column: StudioColumn, descending: bool) -> StudioQuery {
    StudioQuery {
        sort: StudioSort { column, descending },
        ..Default::default()
    }
}

#[test]
fn need_is_per_board_times_build_plus_overage_rounded_up() {
    let two = Overage::percent(2);
    assert_eq!(two.need(3, 100), 306, "300 + 2 %");
    assert_eq!(two.need(1, 100), 102);
    assert_eq!(two.need(1, 150), 153, "153 exactly");
    assert_eq!(two.need(1, 10), 11, "10.2 rounds up");
    assert_eq!(Overage::NONE.need(3, 100), 300);
    assert_eq!(two.need(0, 100), 0, "a DNP line needs nothing");
    // Quarter and half percents are exact: 10.25 and 10.5 both round up.
    assert_eq!(Overage::from_basis_points(250).need(1, 10), 11);
    assert_eq!(Overage::from_basis_points(500).need(1, 10), 11);
    assert_eq!(Overage::percent(2).need(u32::MAX, u32::MAX), u32::MAX);
    assert_eq!(Overage::percent(2).label(), "2 %");
    assert_eq!(Overage::from_basis_points(250).label(), "2.5 %");
    assert_eq!(Overage::from_basis_points(225).label(), "2.25 %");

    let line = &model().lines[0];
    assert_eq!((line.base_need, line.need), (300, 306));
    assert_eq!(line.need_label(), "need 306 (300 + 2 %)");
    assert!(!line.overage_is_override);
}

#[test]
fn a_line_overage_replaces_the_project_one() {
    let (table, book) = fixture();
    let mut settings = settings();
    settings
        .line_overage
        .insert(line_id(&table.rows[0]), Overage::percent(10));
    let built = StudioModel::build(Some(&table), &book, &settings);
    let line = &built.lines[0];
    assert_eq!(line.need, 330);
    assert!(line.overage_is_override);
    assert_eq!(line.need_label(), "need 330 (300 + 10 %)");
    assert_eq!(
        built.lines[1].need, 408,
        "other lines keep the project's 2 %"
    );
    assert!(!built.lines[1].overage_is_override);
}

#[test]
fn a_line_is_priced_at_the_break_its_need_fits() {
    let model = model();
    let c = &model.lines[0];
    assert_eq!(c.supplier.as_deref(), Some("Mouser"));
    assert_eq!(c.unit_price, Some(0.084));
    assert_eq!(c.buy_qty, Some(306));
    assert_eq!(c.line_total, Some(25.70), "306 x 0.084 to cents");
    assert_eq!(c.stock, Some(41_200));
    assert_eq!(c.price_age.as_deref(), Some("2 h"));
    assert_eq!(c.manufacturer.as_deref(), Some("Murata"));
    assert_eq!(c.mpn.as_deref(), Some("GRM21BR71E106KA73L"));
    assert_eq!(c.alternates, 2);
    assert_eq!(c.index, 1);
    assert_eq!(model.lines[3].mpn, None);
}

#[test]
fn stats_total_the_lines_in_the_price_books_currency() {
    let model = model();
    assert_eq!(model.currency.as_deref(), Some("EUR"));
    // 25.70 + 1.63 (408 x 0.004) + 33.05 (204 x 0.162)
    let stats = model.stats;
    assert_eq!(stats.lines, Some(6));
    assert_eq!(stats.parts, Some(12), "3 + 4 + 2 + 1 + 2 + 0 per board");
    assert_eq!(stats.total, Some(60.38));
    assert_eq!(stats.per_board, Some(0.60));
    assert_eq!(model.build_quantity, 100);
}

#[test]
fn a_quote_in_another_currency_is_no_price() {
    let (table, mut book) = fixture();
    book.by_row.insert(
        "lib/r10k".into(),
        vec![quote("LCSC", "USD", 5, &[(1, 0.01)])],
    );
    let model = StudioModel::build(Some(&table), &book, &settings());
    // EUR is the first priced line's; the USD line is left out, not converted.
    assert_eq!(model.currency.as_deref(), Some("EUR"));
    assert_eq!(model.lines[1].unit_price, None);
    assert!(model.lines[1].issues.contains(&StudioIssue::NoPrice));
    assert_eq!(model.stats.total, Some(58.75));

    let mut ask_usd = settings();
    ask_usd.currency = Some(" usd ".into());
    let usd = StudioModel::build(Some(&table), &book, &ask_usd);
    assert_eq!(usd.currency.as_deref(), Some("usd"));
    assert_eq!(usd.lines[0].unit_price, None);
    assert_eq!(usd.lines[1].supplier.as_deref(), Some("LCSC"));
}

#[test]
fn issues_are_no_mpn_no_footprint_no_price_and_short_stock() {
    let model = model();
    let issues = |at: usize| model.lines[at].issues.clone();
    assert!(issues(0).is_empty());
    assert_eq!(issues(2), vec![StudioIssue::ShortStock], "100 < 204");
    assert_eq!(issues(3), vec![StudioIssue::NoMpn]);
    assert_eq!(
        issues(4),
        vec![StudioIssue::NoMpn, StudioIssue::NoFootprint]
    );
    assert!(issues(5).is_empty(), "a DNP line carries no issues");
    assert!(model.lines[5].dnp);
    assert_eq!(model.lines[5].need, 0);
    assert_eq!(StudioIssue::NoMpn.label(), "No MPN");
}

#[test]
fn each_filter_shows_its_lines_and_the_chips_count_them() {
    let model = model();
    assert_eq!(
        model.counts(),
        FilterCounts {
            all: 6,
            issues: 3,
            no_price: 2,
            dnp: 1
        }
    );
    let shown = |filter| {
        let q = StudioQuery {
            filter,
            ..Default::default()
        };
        firsts(&model.visible(&q))
    };
    assert_eq!(shown(StudioFilter::All).len(), 6);
    assert_eq!(shown(StudioFilter::Issues), ["C3", "J2", "TP1"]);
    assert_eq!(shown(StudioFilter::NoPrice), ["J2", "TP1"]);
    assert_eq!(shown(StudioFilter::Dnp), ["D2"]);
    for filter in StudioFilter::ALL {
        assert_eq!(model.counts().of(filter), shown(filter).len());
    }
}

#[test]
fn the_text_filter_reads_value_designators_mpn_manufacturer_and_description() {
    let model = model();
    let find = |text: &str| {
        let q = StudioQuery {
            text: text.into(),
            ..Default::default()
        };
        firsts(&model.visible(&q))
    };
    assert_eq!(find("10UF"), ["C1"], "value, any case");
    assert_eq!(find("c5"), ["C1"], "a designator inside a line");
    assert_eq!(find("rc0402"), ["R1"], "MPN");
    assert_eq!(find("murata"), ["C1"], "manufacturer");
    assert_eq!(find("mlcc"), ["C1"], "description");
    assert_eq!(find("  b340a "), ["D2"], "trimmed");
    assert!(find("no such part").is_empty());
    assert_eq!(find("").len(), 6);
    assert!(find("c_0805").is_empty(), "the footprint is not searched");

    let both = StudioQuery {
        filter: StudioFilter::Issues,
        text: "test".into(),
        ..Default::default()
    };
    assert_eq!(firsts(&model.visible(&both)), ["TP1"]);
}

#[test]
fn the_default_sort_is_designators_ascending_and_naturally_ordered() {
    let model = model();
    let order = firsts(&model.visible(&StudioQuery::default()));
    assert_eq!(order, ["C1", "C3", "D2", "J2", "R1", "TP1"]);
}

#[test]
fn sorting_is_stable_in_both_directions() {
    let model = model();
    // U (C3, index 3) and TP (index 5) both have two parts per board.
    let up = model.visible(&query(StudioColumn::Qty, false));
    assert_eq!(firsts(&up), ["D2", "J2", "C3", "TP1", "C1", "R1"]);
    let down = model.visible(&query(StudioColumn::Qty, true));
    assert_eq!(firsts(&down), ["R1", "C1", "C3", "TP1", "J2", "D2"]);
}

#[test]
fn sorting_by_price_stock_status_and_index() {
    let model = model();
    let by = |column, descending| firsts(&model.visible(&query(column, descending)));
    // No price sorts before every price.
    assert_eq!(by(StudioColumn::UnitPrice, false)[..2], ["J2", "TP1"]);
    assert_eq!(by(StudioColumn::LineTotal, true)[0], "C3");
    assert_eq!(by(StudioColumn::Stock, true)[0], "R1");
    assert_eq!(by(StudioColumn::Index, true)[0], "D2");
    // Lines with issues come first, ascending.
    assert_eq!(by(StudioColumn::Status, false)[..3], ["C3", "J2", "TP1"]);
    assert_eq!(
        by(StudioColumn::Value, false)[..2],
        ["R1", "C1"],
        "10k, 10uF"
    );
    // A column with no per-line data keeps the table order.
    let supplier = StudioColumn::PerSupplier("Mouser".into());
    assert_eq!(by(supplier, true), ["C1", "R1", "C3", "J2", "TP1", "D2"]);
}

#[test]
fn the_default_columns_are_the_mockups_thirteen_of_nineteen() {
    let suppliers = ["Mouser", "DigiKey", "LCSC"];
    let all = StudioColumn::catalog(&suppliers);
    assert_eq!(all.len(), 19);
    let chosen = StudioColumn::default_chosen(&suppliers);
    let labels: Vec<&str> = chosen.iter().map(StudioColumn::label).collect();
    assert_eq!(
        labels,
        [
            "#",
            "Value",
            "Designators",
            "Qty",
            "Footprint",
            "MPN",
            "Manufacturer",
            "Supplier",
            "Supplier PN",
            "Unit price",
            "Line total",
            "Stock",
            "Status",
        ]
    );
    assert_eq!(chosen.len(), 13);
    for off in [
        StudioColumn::Description,
        StudioColumn::BuyQty,
        StudioColumn::PriceAge,
        StudioColumn::PerSupplier("Mouser".into()),
    ] {
        assert!(!chosen.contains(&off), "{} is off by default", off.label());
    }
    // The 13 do not depend on how many suppliers there are.
    assert_eq!(StudioColumn::default_chosen::<&str>(&[]).len(), 13);
}

#[test]
fn columns_have_their_groups_and_pins() {
    let all = StudioColumn::catalog(&["Mouser", "DigiKey", "LCSC"]);
    let in_group = |group| all.iter().filter(|c| c.group() == group).count();
    assert_eq!(in_group(StudioColumnGroup::Part), 8);
    assert_eq!(in_group(StudioColumnGroup::Sourcing), 7);
    assert_eq!(in_group(StudioColumnGroup::PerSupplier), 3);
    assert_eq!(in_group(StudioColumnGroup::Status), 1);
    let labels: Vec<&str> = StudioColumnGroup::ALL.iter().map(|g| g.label()).collect();
    assert_eq!(labels, ["Part", "Sourcing", "Per-supplier", "Status"]);

    let pinned = |pin| -> Vec<&str> {
        all.iter()
            .filter(|c| c.pin() == Some(pin))
            .map(StudioColumn::label)
            .collect()
    };
    assert_eq!(pinned(Pin::Left), ["#", "Value"]);
    assert_eq!(pinned(Pin::Right), ["Status"]);
    assert!(StudioColumn::UnitPrice.is_numeric());
    assert!(!StudioColumn::Mpn.is_numeric());
}

#[test]
fn with_no_project_every_stat_is_none() {
    let (_, book) = fixture();
    let none = StudioModel::build(None, &book, &settings());
    assert_eq!(none.stats, StudioStats::default());
    assert_eq!(none.stats.lines, None);
    assert_eq!(none.stats.parts, None);
    assert_eq!(none.stats.per_board, None);
    assert_eq!(none.stats.total, None);
    assert!(none.lines.is_empty());
    assert_eq!(none, StudioModel::empty());
    assert_eq!(none.counts(), FilterCounts::default());
    assert!(none.visible(&StudioQuery::default()).is_empty());
}

#[test]
fn an_open_project_with_no_lines_has_zero_stats_not_none() {
    let empty = BomTable::default();
    let model = StudioModel::build(Some(&empty), &PriceBook::default(), &settings());
    assert_eq!(model.stats.lines, Some(0));
    assert_eq!(model.stats.total, Some(0.0));
    assert_eq!(model.currency, None);
}
