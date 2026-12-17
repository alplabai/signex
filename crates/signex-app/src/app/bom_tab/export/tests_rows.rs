//! The CSV and XLSX of BOM Studio: the visible columns, sort and filter, and
//! the three ways approved MPNs are written.

use signex_output::bom::studio::{StudioColumn, StudioFilter, StudioLine};

use super::rows::{Approved, approved_of, sheet_from, sheet_of};
use super::state::Alternates;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::tests_data::{send, shown, tab};

const BOM: &str = "\u{feff}";

/// The CSV text of the tab's current view.
fn csv_of(alternates: Alternates) -> String {
    let (app, id) = shown();
    let book = Default::default();
    let sheet = sheet_of(&app.ui_state.i18n, tab(&app, id), alternates, &book).expect("a model");
    String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8")
}

fn rows(csv: &str) -> Vec<&str> {
    csv.trim_start_matches(BOM)
        .split("\r\n")
        .filter(|row| !row.is_empty())
        .collect()
}

#[test]
fn the_csv_has_the_shown_columns_and_every_line_by_default() {
    let csv = csv_of(Alternates::PreferredOnly);
    let rows = rows(&csv);
    assert_eq!(
        rows[0],
        "#,Value,Designators,Qty,Footprint,MPN,Manufacturer,Supplier,Supplier PN,\
         Unit price €,Line total €,Stock,Status"
    );
    // The six lines of the fixture.
    assert_eq!(rows.len(), 1 + 6, "{rows:#?}");
}

#[test]
fn a_filter_and_a_sort_apply_to_the_csv() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::FilterPicked(StudioFilter::Issues));
    // Designators is the sort already: a second press turns it round.
    send(
        &mut app,
        id,
        TabEvent::HeaderPressed(StudioColumn::Designators),
    );
    let sheet = sheet_of(
        &app.ui_state.i18n,
        tab(&app, id),
        Alternates::PreferredOnly,
        &Default::default(),
    )
    .expect("a model");
    let csv = String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8");
    let rows = rows(&csv);
    // The test point, the header and the short-stock 22uF, last first.
    assert_eq!(rows.len(), 1 + 3, "{rows:#?}");
    assert_eq!(
        rows[1],
        "5,TestPoint,\"TP1, TP2\",2,,,,,,,,,No MPN; No footprint"
    );
    assert_eq!(rows[2], "4,Conn_01x04,J2,1,PinHeader_1x04,,,,,,,,No MPN");
    assert!(rows[3].starts_with("3,22uF,\"C3, C4\",2,C_1206,GRM31CR61C226ME15L,"));
    assert!(rows[3].contains(",DigiKey,"), "{}", rows[3]);
    assert!(rows[3].contains(",0.162,"), "{}", rows[3]);
    assert!(rows[3].ends_with(",Short stock"), "{}", rows[3]);
    assert!(!csv.contains("Murata"), "the 10uF line is filtered out");
}

#[test]
fn a_hidden_column_is_not_in_the_file() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::ColumnToggled(StudioColumn::Stock));
    send(&mut app, id, TabEvent::ColumnToggled(StudioColumn::BuyQty));
    let sheet = sheet_of(
        &app.ui_state.i18n,
        tab(&app, id),
        Alternates::PreferredOnly,
        &Default::default(),
    )
    .expect("a model");
    let csv = String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8");
    let header: Vec<&str> = rows(&csv)[0].split(',').collect();
    assert!(!header.contains(&"Stock"), "{header:?}");
    assert!(header.contains(&"Buy qty"), "{header:?}");
}

#[test]
fn the_prices_are_written_as_the_table_writes_them() {
    let csv = csv_of(Alternates::PreferredOnly);
    // 10uF: 0.084 at the 100 break, 306 parts to 25.70, in Mouser's 41 200.
    let ten = rows(&csv)
        .into_iter()
        .find(|row| row.contains("GRM21BR71E106KA73L"))
        .expect("the 10uF line")
        .to_string();
    assert!(ten.contains(",Mouser,"), "{ten}");
    assert!(ten.contains(",0.084,25.70,41200,OK"), "{ten}");
}

#[test]
fn the_xlsx_is_a_workbook_of_the_same_rows() {
    let (app, id) = shown();
    let sheet = sheet_of(
        &app.ui_state.i18n,
        tab(&app, id),
        Alternates::ExtraRows,
        &Default::default(),
    )
    .expect("a model");
    let bytes = sheet.xlsx().expect("an XLSX");
    assert_eq!(&bytes[..2], b"PK", "a zip");
}

/// The 10uF line with two alternates, the others with their preferred MPN.
fn with_two_alternates(line: &StudioLine) -> Vec<Approved> {
    let mut approved = approved_of(line);
    if line.mpn.as_deref() == Some("GRM21BR71E106KA73L") {
        approved.push(Approved {
            mpn: "ALT-A".into(),
            manufacturer: Some("Yageo".into()),
        });
        approved.push(Approved {
            mpn: "ALT-B".into(),
            manufacturer: None,
        });
    }
    approved
}

fn csv_with_alternates(alternates: Alternates) -> String {
    let (app, id) = shown();
    let tab = tab(&app, id);
    let lines = tab.visible_lines();
    let sheet = sheet_from(
        &app.ui_state.i18n,
        &lines,
        &tab.shown_columns(),
        Some("EUR"),
        alternates,
        &with_two_alternates,
    );
    String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8")
}

#[test]
fn preferred_only_writes_no_alternate() {
    let csv = csv_with_alternates(Alternates::PreferredOnly);
    let rows = rows(&csv);
    assert_eq!(rows.len(), 1 + 6);
    assert_eq!(rows[0].split(',').count(), 13);
    assert!(!csv.contains("ALT-A") && !csv.contains("MPN 2"), "{csv}");
}

#[test]
fn extra_columns_add_mpn_and_manufacturer_after_the_shown_ones() {
    let csv = csv_with_alternates(Alternates::ExtraColumns);
    let rows = rows(&csv);
    assert_eq!(rows.len(), 1 + 6);
    assert!(
        rows[0].ends_with(",Status,MPN 2,Manufacturer 2,MPN 3,Manufacturer 3"),
        "{}",
        rows[0]
    );
    let ten = rows
        .iter()
        .find(|row| row.contains("GRM21BR71E106KA73L"))
        .expect("the 10uF line");
    assert!(ten.ends_with(",OK,ALT-A,Yageo,ALT-B,"), "{ten}");
    // A line with no alternate has the four cells empty.
    let ten_k = rows
        .iter()
        .find(|row| row.contains("RC0402FR-0710KL"))
        .expect("the 10k line");
    assert!(ten_k.ends_with(",OK,,,,"), "{ten_k}");
}

#[test]
fn extra_rows_put_each_further_mpn_under_its_line() {
    let csv = csv_with_alternates(Alternates::ExtraRows);
    let rows = rows(&csv);
    assert_eq!(rows.len(), 1 + 6 + 2, "{rows:#?}");
    assert_eq!(rows[0].split(',').count(), 13, "the heading does not grow");
    let at = rows
        .iter()
        .position(|row| row.contains("GRM21BR71E106KA73L"))
        .expect("the 10uF line");
    assert_eq!(rows[at + 1], "1,10uF,,,,ALT-A,Yageo,,,,,,");
    assert_eq!(rows[at + 2], "1,10uF,,,,ALT-B,,,,,,,");
}

#[test]
fn a_formula_in_a_cell_is_neutralised_by_the_writer() {
    let (app, _) = shown();
    // A value a spreadsheet would run.
    let mut built = crate::app::bom_tab::tests_data::built();
    built.model.lines[0].value = "=1+1".into();
    let sheet = sheet_from(
        &app.ui_state.i18n,
        &built.model.lines.iter().collect::<Vec<_>>(),
        &[StudioColumn::Value],
        None,
        Alternates::PreferredOnly,
        &approved_of,
    );
    let csv = String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8");
    assert!(csv.contains("\"'=1+1\""), "{csv}");
}
