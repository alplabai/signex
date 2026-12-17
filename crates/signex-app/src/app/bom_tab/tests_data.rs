//! What the BOM Studio tab's tests share: the lines of a small project, a
//! price cache with three distributors, and an app showing them.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use chrono::{DateTime, TimeZone, Utc};
use signex_output::bom::studio::{RowFacts, RowFactsBook, Sourcing, StudioModel, StudioSettings};
use signex_output::bom::{BomRow, BomTable, PriceBook, PriceQuote};
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::build::price_cache_of;
use super::msg::BomStudioMsg;
use super::state::{PartPlace, StudioBuilt};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The build quantity the fixtures are priced for.
pub(super) const BOARDS: u32 = 100;

/// When the newest price was cached.
pub(super) fn cached_at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 18, 9, 12, 0)
        .single()
        .expect("a real time")
}

fn quote(distributor: &str, stock: u32, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: distributor.into(),
        currency: "EUR".into(),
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
    let fitted = u32::try_from(references.len()).expect("a few parts");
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
pub(super) fn table() -> (BomTable, PriceBook) {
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
            41_200,
            &[(1, 0.21), (10, 0.13), (100, 0.084)],
        )],
    );
    book.by_row.insert(
        "lib/r10k".into(),
        vec![quote("LCSC", 1_200_000, &[(10, 0.006), (100, 0.004)])],
    );
    book.by_row
        .insert("lib/c22".into(), vec![quote("DigiKey", 100, &[(1, 0.162)])]);
    (table, book)
}

/// What the build answers for [`table`]: the model, where each part sits
/// and the cache the prices came from.
pub(super) fn built() -> StudioBuilt {
    let (table, book) = table();
    let settings = StudioSettings {
        build_quantity: BOARDS,
        ..Default::default()
    };
    let sheets = [
        ("C1", "power_in"),
        ("C2", "power_in"),
        ("C5", "dcdc"),
        ("R1", "mcu"),
        ("J2", "connectors"),
    ];
    let places: HashMap<String, PartPlace> = sheets
        .iter()
        .enumerate()
        .map(|(at, (designator, sheet))| {
            (
                designator.to_string(),
                PartPlace {
                    sheet: sheet.to_string(),
                    path: PathBuf::from(format!("/work/dcdc/{sheet}.snxsch")),
                    symbol: Uuid::from_u128(at as u128 + 1),
                },
            )
        })
        .collect();
    let model = StudioModel::build(Some(&table), &book, &settings);
    let sourcing = Sourcing::build(&table, &model, &book, &RowFactsBook::new(), &[], None);
    StudioBuilt {
        model,
        sourcing,
        places,
        cache: price_cache_of(&book, Some(cached_at())),
    }
}

/// One line whose own part has no price and whose alternate is offered in
/// EUR, so only the sourcing names the currency (#3758).
pub(super) fn built_by_alternate() -> StudioBuilt {
    let mut line = row(&["R1"], "10k", "R_0402", Some("lib/x1"), &[("MPN", "X-1")]);
    line.alternates = vec!["lib/alt".into()];
    let table = BomTable {
        rows: vec![line],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_row
        .insert("lib/alt".into(), vec![quote("LCSC", 1000, &[(1, 0.10)])]);
    let mut facts = RowFactsBook::new();
    let alternate = RowFacts {
        mpn: "A-1".into(),
        ..Default::default()
    };
    facts.insert("lib/alt".into(), alternate);
    let settings = StudioSettings {
        build_quantity: BOARDS,
        ..Default::default()
    };
    let mut model = StudioModel::build(Some(&table), &book, &settings);
    let sourcing = Sourcing::build(&table, &model, &book, &facts, &[], None);
    model.apply_sourcing(&sourcing);
    StudioBuilt {
        model,
        sourcing,
        places: HashMap::new(),
        cache: price_cache_of(&book, Some(cached_at())),
    }
}

/// The app with its project's BOM Studio tab open on `built`, for
/// [`BOARDS`] boards. The tab is current, so nothing rebuilds it.
pub(super) fn shown_with(built: StudioBuilt) -> (Signex, ProjectId) {
    let mut app = app_workspace("/work/dcdc", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    // A new app opens its first-run tour over the tab, which takes the keys.
    app.ui_state.first_run_tour_open = false;
    // The project's sheet is open, so a rebuild an edit asks for can read it
    // (it runs off-thread and is not awaited here) and the shown build stays.
    open_with(
        &mut app.document_state,
        &PathBuf::from("/work/dcdc").join("top.snxsch"),
        SchematicSheet::default(),
    );
    // The Build qty is the project's (#3715): the tab opens on it.
    app.document_state.projects[0]
        .data
        .set_bom_build_quantity(BOARDS)
        .expect("a quantity");
    let _ = app.open_bom_studio_tab(id);
    let epoch = app.document_state.sheet_content_epoch;
    let tab = app
        .document_view
        .bom_studio_tabs
        .get_mut(&id)
        .expect("the tab opened");
    tab.build.epoch = Some(epoch);
    let generation = tab.build.generation;
    let _ = app.update(Message::from(BomStudioMsg::Built {
        project_id: id,
        generation,
        result: Box::new(Ok(built)),
    }));
    (app, id)
}

/// [`shown_with`] the standard fixture.
pub(super) fn shown() -> (Signex, ProjectId) {
    shown_with(built())
}

/// The tab of `id`.
pub(super) fn tab(app: &Signex, id: ProjectId) -> &super::BomStudioTab {
    &app.document_view.bom_studio_tabs[&id]
}

/// `event` on `id`'s tab, through `Signex::update`.
pub(super) fn send(app: &mut Signex, id: ProjectId, event: super::TabEvent) {
    let _ = app.update(Message::from(BomStudioMsg::Tab {
        project_id: id,
        event,
    }));
}

/// A person's Ctrl+Z with the sheet at `path` in view: the active sheet's
/// undo, which moves a whole undo group (a BOM edit of a line on several
/// sheets) as one step. `step_sheet_on` refuses such a group.
pub(super) fn ctrl_z_on_sheet(app: &mut Signex, path: &std::path::Path) -> bool {
    app.document_state.active_path = Some(path.to_path_buf());
    app.undo_active_sheet()
}
