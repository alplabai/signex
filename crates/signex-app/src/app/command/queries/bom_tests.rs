//! #2938, #1297: `query_bom` prices the project's BOM off the UI thread
//! from the cached prices (a priced line, a line with no price, a line
//! served by an alternate, a variant), and `search_parts` finds library
//! rows by the panel's words and by their parameters, with their cached
//! offers, never fetching one.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use chrono::{Duration, Local, TimeZone, Utc};
use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_library::distributor::PriceBreak;
use signex_library::{
    CachedPricing, ComponentRow, DistributorListing, InternalPn, LifecycleState, ParamValue,
    RowPricing,
};
use signex_types::format::SnxSchematic;
use signex_types::project::{BomLineAlternates, VALUE_PARAMETER, VariantPart};
use signex_types::schematic::Symbol;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::io_ports::Clock;
use crate::keymap::AppCommandId;
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

/// The rows of the test library, by part number.
struct Rows {
    library: Uuid,
    resistor: Uuid,
    capacitor: Uuid,
    regulator: Uuid,
    alternate: Uuid,
}

fn row(pn: &str, sku: &str, parameters: &[(&str, ParamValue)]) -> ComponentRow {
    let mut row = crate::library::component_preview::test_row();
    row.internal_pn = InternalPn::new(pn);
    row.primary_mpn = signex_library::ManufacturerPart::draft("Acme", format!("{pn}-MPN"));
    row.supply = vec![DistributorListing::new("Distributor A", sku)];
    row.state = LifecycleState::Released;
    row.parameters = parameters
        .iter()
        .map(|(name, value)| ((*name).to_string(), value.clone()))
        .collect();
    row
}

fn ohms(value: f64) -> ParamValue {
    ParamValue::Measurement {
        value,
        unit: "ohm".into(),
    }
}

fn priced(sku: &str, stock: u32, breaks: &[(u32, f64)]) -> RowPricing {
    RowPricing::from([(
        "Distributor A".to_string(),
        BTreeMap::from([(
            sku.to_string(),
            CachedPricing {
                sku: sku.into(),
                currency: "USD".into(),
                stock: Some(stock),
                breaks: breaks
                    .iter()
                    .map(|(qty, unit_price)| PriceBreak {
                        qty: *qty,
                        unit_price: *unit_price,
                    })
                    .collect(),
                // Ages are read against the library's clock, set before
                // this fixture runs: two days and two hours keeps the
                // label at two days whatever the gap between the two.
                fetched_at: Utc::now() - Duration::hours(50),
            },
        )]),
    )])
}

/// A library open in memory: a 10k resistor priced and in stock, a
/// capacitor with no cached price, a regulator priced but out of stock, and
/// its alternate, priced and in stock.
fn mount_library(app: &mut Signex) -> Rows {
    let resistor = row(
        "R-10K",
        "DK-R",
        &[
            ("value", ohms(10_000.0)),
            ("package", ParamValue::Text("0603".into())),
            (
                "tolerance",
                ParamValue::Measurement {
                    value: 1.0,
                    unit: "%".into(),
                },
            ),
            (
                "power",
                ParamValue::Measurement {
                    value: 0.1,
                    unit: "W".into(),
                },
            ),
        ],
    );
    let capacitor = row("C-100N", "DK-C", &[]);
    let regulator = row("U-LDO", "DK-U", &[]);
    let alternate = row("U-LDO-ALT", "DK-A", &[]);
    let rows = Rows {
        library: Uuid::now_v7(),
        resistor: resistor.row_id,
        capacitor: capacitor.row_id,
        regulator: regulator.row_id,
        alternate: alternate.row_id,
    };
    let pricing = HashMap::from([
        (
            rows.resistor,
            priced("DK-R", 1000, &[(1, 0.10), (10, 0.05)]),
        ),
        (rows.regulator, priced("DK-U", 0, &[(1, 2.00)])),
        (rows.alternate, priced("DK-A", 50, &[(1, 2.50)])),
    ]);
    // Only this library is open, so the counts below are its own.
    app.library.open_libraries.clear();
    app.library.open_libraries.push(OpenLibrary {
        root: PathBuf::from("/tmp/bom-query/P.snxlib"),
        display_name: "P".into(),
        library_id: rows.library,
        tables: HashMap::from([(
            "Parts".to_string(),
            vec![resistor, capacitor, regulator, alternate],
        )]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing,
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    rows
}

fn part(reference: &str, value: &str, library: Uuid, row: Uuid) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        value: value.into(),
        unit: 1,
        library_id: Some(library),
        row_id: Some(row),
        ..Symbol::default()
    }
}

/// The closed child sheet with R1 and R2 (the resistor), C1 (the
/// capacitor, not fitted in variant `Lite`) and U1 (the regulator).
fn write_child(dir: &tempfile::TempDir, rows: &Rows) {
    write_child_with_regulator(dir, rows, "LDO");
}

/// [`write_child`] with U1's value written as `regulator`.
fn write_child_with_regulator(dir: &tempfile::TempDir, rows: &Rows, regulator: &str) {
    let mut sheet = child();
    sheet
        .symbols
        .push(part("R1", "10k", rows.library, rows.resistor));
    sheet
        .symbols
        .push(part("R2", "10k", rows.library, rows.resistor));
    let mut c1 = part("C1", "100n", rows.library, rows.capacitor);
    c1.fields.insert("dnp@Lite".into(), "true".into());
    sheet.symbols.push(c1);
    sheet
        .symbols
        .push(part("U1", regulator, rows.library, rows.regulator));
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("child.snxsch"), text).expect("write sheet");
}

fn key(rows: &Rows, row: Uuid) -> String {
    format!("{}/{row}", rows.library)
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, operands).expect("operands parse");
    match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

fn answer(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    match run(app, id, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{id} did not answer: {other:?}"),
    }
}

fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    match run(app, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

/// The line of `bom` whose designators are `designators`.
fn line<'a>(bom: &'a Value, designators: &[&str]) -> &'a Value {
    bom["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .find(|line| line["designators"] == json!(designators))
        .unwrap_or_else(|| panic!("no line {designators:?} in {bom}"))
}

fn bom_app(dir: &tempfile::TempDir) -> (Signex, Rows, String) {
    let mut app = project_app(dir);
    let rows = mount_library(&mut app);
    write_child(dir, &rows);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions.push("Lite".into());
    data.bom_alternates = vec![BomLineAlternates {
        line: key(&rows, rows.regulator),
        rows: vec![key(&rows, rows.alternate)],
        ..Default::default()
    }];
    let document = format!("document={}", app.document_state.projects[0].path.display());
    (app, rows, document)
}

#[test]
fn query_bom_prices_each_line_for_the_build_and_reports_an_unpriced_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, rows, document) = bom_app(&dir);
    let bom = answer(
        &mut app,
        "query_bom",
        &[&document, "quantity=5", "currency=usd"],
    );
    assert_eq!(bom["source"], "cache");
    assert_eq!(
        (bom["quantity"].clone(), bom["currency"].clone()),
        (json!(5), json!("USD"))
    );

    let resistors = line(&bom, &["R1", "R2"]);
    assert_eq!(resistors["key"], json!(key(&rows, rows.resistor)));
    assert_eq!(resistors["value"], "10k");
    assert_eq!(
        (
            resistors["quantity"].clone(),
            resistors["build_quantity"].clone()
        ),
        (json!(2), json!(10))
    );
    assert_eq!(
        resistors["price"]["unit_price"], 0.05,
        "10 parts at the 10 break"
    );
    assert_eq!(resistors["price"]["extended_price"], 0.5);
    assert_eq!(resistors["unpriced"], Value::Null);

    let capacitor = line(&bom, &["C1"]);
    assert_eq!(capacitor["price"], Value::Null);
    assert_eq!(capacitor["unpriced"], "no_price");

    let regulator = line(&bom, &["U1"]);
    assert_eq!(regulator["unpriced"], Value::Null, "priced, so counted");
    assert_eq!(
        regulator["alternates"][0]["row"],
        json!(key(&rows, rows.alternate))
    );
    assert_eq!(
        regulator["served_by"]["row"],
        json!(key(&rows, rows.alternate))
    );
    assert_eq!(regulator["served_by"]["reason"], "no_stock");
    assert_eq!(regulator["served_by"]["price"]["extended_price"], 12.5);

    assert_eq!(bom["unpriced"], json!(["C1"]));
    assert_eq!(bom["total"], Value::Null, "an unpriced line: no total");
    assert_eq!(bom["known_total"], 10.5);
}

#[test]
fn query_bom_of_a_variant_leaves_out_its_unfitted_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rows, document) = bom_app(&dir);
    let bom = answer(
        &mut app,
        "query_bom",
        &[&document, "variant=Lite", "currency=USD"],
    );
    assert_eq!(bom["variant"], "Lite");
    let designators: Vec<Value> = bom["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["designators"].clone())
        .collect();
    assert_eq!(designators, [json!(["R1", "R2"]), json!(["U1"])]);
    // Every line is priced: a total and a unit cost, for one board.
    assert_eq!(bom["total"], 2.2);
    assert_eq!(bom["unit_cost"], 2.2);
    let reason = refusal(&mut app, "query_bom", &[&document, "variant=Pro"]);
    assert!(reason.contains("no variant `Pro`"), "{reason}");
    let reason = refusal(&mut app, "query_bom", &[&document, "quantity=0"]);
    assert!(reason.contains("whole number from 1"), "{reason}");
}

/// The designators of each line of `bom`, in order.
fn designators(bom: &Value) -> Vec<Value> {
    bom["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line["designators"].clone())
        .collect()
}

#[test]
fn query_bom_follows_a_fit_set_in_the_projects_variant_settings() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rows, document) = bom_app(&dir);
    // R2 is fitted on its sheet; the Variant Manager leaves it out of Lite.
    app.document_state.projects[0]
        .data
        .variant_settings
        .parts
        .push(VariantPart {
            variant: "Lite".into(),
            designator: "R2".into(),
            fitted: Some(false),
            ..Default::default()
        });
    let bom = answer(&mut app, "query_bom", &[&document, "variant=Lite"]);
    assert_eq!(designators(&bom), [json!(["R1"]), json!(["U1"])]);
    // The base design has no such setting: R2 stays.
    let base = answer(&mut app, "query_bom", &[&document, "variant=Base"]);
    assert_eq!(line(&base, &["R1", "R2"])["quantity"], 2);
}

#[test]
fn query_bom_follows_a_value_set_in_the_projects_variant_settings() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _rows, document) = bom_app(&dir);
    let mut regulator = VariantPart {
        variant: "Lite".into(),
        designator: "U1".into(),
        ..Default::default()
    };
    regulator
        .parameters
        .insert(VALUE_PARAMETER.to_string(), "LDO-1V8".to_string());
    app.document_state.projects[0]
        .data
        .variant_settings
        .parts
        .push(regulator);
    let bom = answer(&mut app, "query_bom", &[&document, "variant=Lite"]);
    assert_eq!(line(&bom, &["U1"])["value"], "LDO-1V8");
    let base = answer(&mut app, "query_bom", &[&document, "variant=Base"]);
    assert_eq!(line(&base, &["U1"])["value"], "LDO");
}

/// A value that reads `active_variant` shows the variant the BOM is built
/// for, not the project's active one, as print and PDF do (#2430).
#[test]
fn query_bom_of_another_variant_names_that_variant_in_its_values() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, rows, document) = bom_app(&dir);
    write_child_with_regulator(&dir, &rows, "LDO-${active_variant}");
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions.push("Full".into());
    data.active_variant = Some("Lite".into());
    let active = answer(&mut app, "query_bom", &[&document]);
    assert_eq!(line(&active, &["U1"])["value"], "LDO-Lite");
    let full = answer(&mut app, "query_bom", &[&document, "variant=Full"]);
    assert_eq!(full["variant"], "Full");
    assert_eq!(line(&full, &["U1"])["value"], "LDO-Full");
    let base = answer(&mut app, "query_bom", &[&document, "variant=Base"]);
    let value = line(&base, &["U1"])["value"].to_string();
    assert!(
        !value.contains("Lite"),
        "Base shows no trace of Lite: {value}"
    );
}

/// A value written over a project parameter evaluates in `query_bom`, as it
/// does in the BOM export.
#[test]
fn query_bom_reads_a_project_parameter_in_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, rows, document) = bom_app(&dir);
    write_child_with_regulator(&dir, &rows, "LDO-${RAIL}");
    app.document_state.projects[0]
        .data
        .parameters
        .insert("RAIL".into(), "3V3".into());
    let bom = answer(&mut app, "query_bom", &[&document]);
    assert_eq!(line(&bom, &["U1"])["value"], "LDO-3V3");
}

/// A value that reads `CurrentDate` shows the date of the query's clock, as
/// the BOM export does.
#[test]
fn query_bom_prints_the_clock_in_a_value_that_reads_the_current_date() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, rows, document) = bom_app(&dir);
    write_child_with_regulator(&dir, &rows, "LDO-${CurrentDate}");
    let noon = Local.with_ymd_and_hms(2026, 11, 18, 12, 0, 0).unwrap();
    app.configure_clock(Clock::Fixed(noon));
    let bom = answer(&mut app, "query_bom", &[&document]);
    assert_eq!(line(&bom, &["U1"])["value"], "LDO-2026-11-18");
}

#[test]
fn search_parts_matches_words_and_parameters_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let found = answer(
        &mut app,
        "search_parts",
        &[
            "query=10k",
            "package=0603",
            "tolerance=1%",
            "rating=0.0625W",
        ],
    );
    assert_eq!(found["source"], "cache");
    assert_eq!(found["count"], 1);
    let resistor = &found["matches"][0];
    assert_eq!(resistor["part"], json!(rows.resistor.to_string()));
    assert_eq!(resistor["library"], json!(rows.library.to_string()));
    assert_eq!(resistor["internal_pn"], "R-10K");
    assert_eq!(resistor["mpn"], "R-10K-MPN");
    assert_eq!(resistor["lifecycle"], "released");
    assert_eq!(resistor["stock"], 1000);
    assert_eq!(resistor["offers"][0]["distributor"], "Distributor A");
    assert_eq!(resistor["offers"][0]["unit_price"], 0.1);
    assert_eq!(resistor["offers"][0]["age"], "2 d ago");

    let tighter = answer(&mut app, "search_parts", &["query=10k", "tolerance=0.5%"]);
    assert_eq!(tighter["count"], 0, "1% is above 0.5%");
    let stronger = answer(&mut app, "search_parts", &["query=10k", "rating=0.25W"]);
    assert_eq!(stronger["count"], 0, "0.1 W is below 0.25 W");
    let by_value = answer(&mut app, "search_parts", &["value=10k"]);
    assert_eq!(by_value["count"], 1);
    let in_stock = answer(&mut app, "search_parts", &["query=U-LDO", "min_stock=1"]);
    assert_eq!(in_stock["count"], 1, "only the alternate is in stock");
    assert_eq!(
        in_stock["matches"][0]["part"],
        json!(rows.alternate.to_string())
    );
    let all = answer(&mut app, "search_parts", &["limit=2"]);
    assert_eq!(
        (all["count"].clone(), all["truncated"].clone()),
        (json!(4), json!(true))
    );
    assert_eq!(all["matches"].as_array().unwrap().len(), 2);

    let reason = refusal(&mut app, "search_parts", &["query=10k", "refresh=true"]);
    assert!(
        reason.contains("search the cached supplier data"),
        "{reason}"
    );
    let reason = refusal(&mut app, "search_parts", &["query=10k", "rating=high"]);
    assert!(reason.contains("`rating` is a number"), "{reason}");
}

/// #2986: the answer does not follow the window's language. Under tr-TR a
/// `pic` typed in the panel folds to `pic` and `PIC16F` to `pıc16f`; the
/// search folds both by the invariant rules and finds the part.
#[test]
fn search_parts_finds_the_same_parts_whatever_the_window_language() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let pic = row("PIC16F", "DK-P", &[]);
    let pic_id = pic.row_id;
    let library = app
        .library
        .open_libraries
        .iter_mut()
        .find(|l| l.library_id == rows.library)
        .expect("the library");
    library
        .tables
        .get_mut("Parts")
        .expect("the table")
        .push(pic);
    app.library.touch_data();
    app.ui_state.i18n = std::sync::Arc::new(signex_i18n::I18n::with_message_locale_for_test("tr"));
    let found = answer(&mut app, "search_parts", &["query=pic"]);
    assert_eq!(found["count"], 1, "{found}");
    assert_eq!(found["matches"][0]["part"], json!(pic_id.to_string()));
}

/// Adds `row` to the test library.
fn add_row(app: &mut Signex, rows: &Rows, row: ComponentRow) {
    let library = app
        .library
        .open_libraries
        .iter_mut()
        .find(|l| l.library_id == rows.library)
        .expect("the library");
    library
        .tables
        .get_mut("Parts")
        .expect("the table")
        .push(row);
    app.library.touch_data();
}

/// A JSON list of queries answers each query alone, in order, with the
/// query it answers; one that finds nothing is listed with a count of 0.
#[test]
fn search_parts_answers_a_list_of_queries_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let alone = answer(&mut app, "search_parts", &["query=10k"]);
    let listed = answer(
        &mut app,
        "search_parts",
        &[r#"query=["10k","U-LDO","no-such-part"]"#],
    );
    let queries = listed["queries"].as_array().expect("queries");
    assert_eq!(queries.len(), 3, "{listed}");
    let mut first = queries[0].clone();
    assert_eq!(first["query"], "10k");
    first.as_object_mut().unwrap().remove("query");
    assert_eq!(first, alone, "a listed query answers as it does alone");
    assert_eq!(queries[1]["query"], "U-LDO");
    assert_eq!(queries[1]["count"], 2, "the regulator and its alternate");
    assert_eq!(
        queries[1]["matches"][0]["part"],
        json!(rows.regulator.to_string())
    );
    assert_eq!(queries[2]["query"], "no-such-part");
    assert_eq!(queries[2]["count"], 0);
    assert!(
        alone.get("queries").is_none(),
        "a single query keeps its shape"
    );
}

/// A plain query is one query, its comma kept (`4,7k` is a decimal comma),
/// and answers with no `queries` wrapper; in a JSON list the same text is
/// one item, answered as the plain query is.
#[test]
fn a_comma_in_a_query_is_part_of_the_query() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    mount_library(&mut app);
    let plain = answer(&mut app, "search_parts", &["query=4,7k"]);
    assert!(plain.get("queries").is_none(), "{plain}");
    assert!(plain.get("count").is_some(), "{plain}");
    let two = answer(&mut app, "search_parts", &["query=10k,U-LDO"]);
    assert!(two.get("queries").is_none(), "one query, not a list: {two}");

    let listed = answer(&mut app, "search_parts", &[r#"query=["4,7k"]"#]);
    let queries = listed["queries"].as_array().expect("queries");
    assert_eq!(queries.len(), 1, "{listed}");
    let mut only = queries[0].clone();
    assert_eq!(only["query"], "4,7k");
    only.as_object_mut().unwrap().remove("query");
    assert_eq!(only, plain, "the item answers as the plain query does");
}

/// A query that finds nothing and ends in a value word searches the words
/// before it and keeps the rows whose `value` is that word (stored as text
/// too), saying so in `value_filter`; a query that finds rows plainly is
/// never filtered.
#[test]
fn search_parts_reads_a_last_value_word_only_when_nothing_matched() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let mut ceramic = row(
        "C-CER",
        "DK-K",
        &[("value", ParamValue::Text("100nF".into()))],
    );
    ceramic.description = "Ceramic capacitor".into();
    let ceramic_id = ceramic.row_id;
    add_row(&mut app, &rows, ceramic);

    let found = answer(&mut app, "search_parts", &["query=ceramic 100nF"]);
    assert_eq!(found["count"], 1, "{found}");
    assert_eq!(found["matches"][0]["part"], json!(ceramic_id.to_string()));
    assert_eq!(found["value_filter"], "100nF");
    let same = answer(&mut app, "search_parts", &["query=ceramic 0.1uF"]);
    assert_eq!(same["count"], 1, "0.1uF is 100nF: {same}");
    assert_eq!(same["value_filter"], "0.1uF");
    let other = answer(&mut app, "search_parts", &["query=ceramic 22pF"]);
    assert_eq!(other["count"], 0);
    assert!(other.get("value_filter").is_none(), "{other}");

    // A row that names 100nF in its description matches plainly: the
    // answer is the plain one, its 1uF value not filtered out.
    let mut written = row(
        "C-BULK",
        "DK-B",
        &[("value", ParamValue::Text("1uF".into()))],
    );
    written.description = "Ceramic 100nF bulk".into();
    let written_id = written.row_id;
    add_row(&mut app, &rows, written);
    let plain = answer(&mut app, "search_parts", &["query=ceramic 100nF"]);
    assert_eq!(plain["count"], 1, "{plain}");
    assert_eq!(plain["matches"][0]["part"], json!(written_id.to_string()));
    assert!(plain.get("value_filter").is_none(), "{plain}");
    let resistor = answer(&mut app, "search_parts", &["query=10k"]);
    assert_eq!(resistor["count"], 1);
    assert!(resistor.get("value_filter").is_none());
}

/// Adds two capacitors with no `value` (set when placed, as the Stock
/// library's are) and returns their ids, in table order.
fn add_generic_capacitors(app: &mut Signex, rows: &Rows) -> [String; 2] {
    let mut ids = Vec::new();
    for pn in ["C-GEN-A", "C-GEN-B"] {
        let mut generic = row(pn, "DK-G", &[]);
        generic.description = "Generic capacitor".into();
        ids.push(generic.row_id.to_string());
        add_row(app, rows, generic);
    }
    [ids[0].clone(), ids[1].clone()]
}

/// When no row has the value word's value, the rows with no `value` set
/// answer, flagged with `value_unmatched`.
#[test]
fn search_parts_answers_parts_with_no_value_when_none_has_the_value_word() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let generic = add_generic_capacitors(&mut app, &rows);

    let found = answer(&mut app, "search_parts", &["query=capacitor 100nF"]);
    assert_eq!(found["count"], 2, "{found}");
    assert_eq!(found["matches"][0]["part"], json!(generic[0]));
    assert_eq!(found["matches"][1]["part"], json!(generic[1]));
    assert!(found["matches"][0]["parameters"].get("value").is_none());
    assert_eq!(found["value_filter"], "100nF");
    assert_eq!(found["value_unmatched"], true);
}

/// A capacitor whose `value` is the value word answers alone, with no
/// `value_unmatched`; the parts with no value are not added to it.
#[test]
fn search_parts_keeps_only_the_valued_part_when_one_has_the_value_word() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    add_generic_capacitors(&mut app, &rows);
    let mut ceramic = row(
        "C-CER",
        "DK-K",
        &[("value", ParamValue::Text("100nF".into()))],
    );
    ceramic.description = "Ceramic capacitor".into();
    let ceramic_id = ceramic.row_id;
    add_row(&mut app, &rows, ceramic);

    let found = answer(&mut app, "search_parts", &["query=capacitor 100nF"]);
    assert_eq!(found["count"], 1, "{found}");
    assert_eq!(found["matches"][0]["part"], json!(ceramic_id.to_string()));
    assert_eq!(found["value_filter"], "100nF");
    assert!(found.get("value_unmatched").is_none(), "{found}");
}

/// In a JSON list each query falls back on its own: the value word with
/// no valued row answers the parts with no value, flagged; a valued
/// match is unflagged; a plain match is not filtered.
#[test]
fn search_parts_list_flags_a_value_word_fallback_per_query() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    let generic = add_generic_capacitors(&mut app, &rows);
    let mut ceramic = row(
        "C-CER",
        "DK-K",
        &[("value", ParamValue::Text("100nF".into()))],
    );
    ceramic.description = "Ceramic capacitor".into();
    let ceramic_id = ceramic.row_id;
    add_row(&mut app, &rows, ceramic);

    let listed = answer(
        &mut app,
        "search_parts",
        &[r#"query=["capacitor 22pF","capacitor 100nF","10k"]"#],
    );
    let queries = listed["queries"].as_array().expect("queries");
    assert_eq!(queries.len(), 3, "{listed}");
    assert_eq!(queries[0]["count"], 2, "{listed}");
    assert_eq!(queries[0]["matches"][0]["part"], json!(generic[0]));
    assert_eq!(queries[0]["matches"][1]["part"], json!(generic[1]));
    assert_eq!(queries[0]["value_filter"], "22pF");
    assert_eq!(queries[0]["value_unmatched"], true);
    assert_eq!(queries[1]["count"], 1, "{listed}");
    assert_eq!(
        queries[1]["matches"][0]["part"],
        json!(ceramic_id.to_string())
    );
    assert_eq!(queries[1]["value_filter"], "100nF");
    assert!(queries[1].get("value_unmatched").is_none(), "{listed}");
    assert_eq!(queries[2]["count"], 1, "{listed}");
    assert!(queries[2].get("value_filter").is_none(), "{listed}");
    assert!(queries[2].get("value_unmatched").is_none(), "{listed}");
}

/// #4055: a query word also matches the part's category, read with its `_`
/// as spaces, and a part that needs its category for some word comes after
/// every part that matches without it; the AND rule stays.
#[test]
fn search_parts_matches_a_category_after_the_plain_matches() {
    use signex_library::ComponentClass;

    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rows = mount_library(&mut app);
    // Added first, so in table order it comes before the linear regulator.
    let mut buck = row("SX3301", "DK-S", &[]);
    buck.class = ComponentClass::new("regulator_switching");
    buck.description = "2 A synchronous step-down converter, SOT-23-6.".into();
    let buck_id = buck.row_id.to_string();
    add_row(&mut app, &rows, buck);
    let mut linear = row(
        "U-LIN",
        "DK-L",
        &[(
            "vout",
            ParamValue::Measurement {
                value: 3.3,
                unit: "V".into(),
            },
        )],
    );
    linear.description = "Linear regulator".into();
    let linear_id = linear.row_id.to_string();
    add_row(&mut app, &rows, linear);

    let found = answer(&mut app, "search_parts", &["query=regulator"]);
    assert_eq!(found["count"], 2, "{found}");
    assert_eq!(found["matches"][0]["part"], json!(linear_id), "plain first");
    assert_eq!(found["matches"][1]["part"], json!(buck_id), "{found}");
    for query in [
        "query=switching",
        "query=regulator switching",
        "query=step-down",
    ] {
        let found = answer(&mut app, "search_parts", &[query]);
        assert_eq!(found["count"], 1, "{query}: {found}");
        assert_eq!(found["matches"][0]["part"], json!(buck_id), "{query}");
    }
    let limited = answer(&mut app, "search_parts", &["query=regulator", "limit=1"]);
    assert_eq!(limited["count"], 2);
    assert_eq!(limited["truncated"], true);
    assert_eq!(limited["matches"][0]["part"], json!(linear_id));
    // AND: the buck has no 3.3 V parameter or text.
    let exact = answer(&mut app, "search_parts", &["query=regulator 3.3V"]);
    assert_eq!(exact["count"], 1, "{exact}");
    assert_eq!(exact["matches"][0]["part"], json!(linear_id));
    // A query that matches without the category answers as before.
    let resistor = answer(&mut app, "search_parts", &["query=10k"]);
    assert_eq!(resistor["count"], 1);
}
