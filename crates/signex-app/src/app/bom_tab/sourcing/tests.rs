//! #2793: pick rules and their storage, bulk pick, the divider and the
//! variants, driven through `Signex::update` on a tab built from a small
//! project (`sourced_built`).

use std::collections::{BTreeMap, HashMap};

use signex_output::bom::studio::{
    Overage, PickRule, RowFacts, RowFactsBook, Sourcing, StudioIssue, StudioModel, StudioSettings,
};
use signex_output::bom::{BomRow, BomTable, PriceBook, PriceQuote};
use signex_types::project::{BomFixedCell, BomLineAlternates, BomPickRule};

use super::view_state::{DEFAULT_PERMILLE, MAX_PERMILLE, MIN_PERMILLE};
use super::{ColumnMode, RuleChoice, SourcingEvent};
use crate::app::Signex;
use crate::app::bom_tab::build::price_cache_of;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::state::StudioBuilt;
use crate::app::bom_tab::tests_data::{BOARDS, cached_at, send, shown_with, tab};
use crate::app::state::ProjectId;

pub(super) const ALT_A: &str =
    "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";
pub(super) const ALT_B: &str =
    "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000b";
pub(super) const LINE_1: &str = "mpn:P-1";
pub(super) const LINE_2: &str = "lib/p1b";
pub(super) const LINE_3: &str = "mpn:Q-1";

fn quote(distributor: &str, stock: u32, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: distributor.into(),
        currency: "EUR".into(),
        stock: Some(stock),
        breaks: breaks.to_vec(),
        age: "2 h".into(),
    }
}

fn row(references: &[&str], library_row: Option<&str>, mpn: &str, alternates: &[&str]) -> BomRow {
    let fitted = u32::try_from(references.len()).expect("a few parts");
    BomRow {
        references: references.iter().map(|r| r.to_string()).collect(),
        qty: fitted,
        fitted_qty: fitted,
        value: references[0].into(),
        footprint: "R_0402".into(),
        library_row: library_row.map(str::to_string),
        custom: BTreeMap::from([("MPN".to_string(), mpn.to_string())]),
        alternates: alternates.iter().map(|a| a.to_string()).collect(),
        ..Default::default()
    }
}

/// Three lines of 3 parts each, 306 needed of each at 100 boards and 2 %:
/// line 1 P-1 with alternates A-1 and B-2, line 2 P-1 again (its own row,
/// so it shares P-1's stock at Mouser), line 3 Q-1.
pub(super) fn sourced_built(stored: &[BomLineAlternates], variant: Option<&str>) -> StudioBuilt {
    let table = BomTable {
        rows: vec![
            row(&["R1", "R2", "R3"], None, "P-1", &[ALT_A, ALT_B]),
            row(&["R4", "R5", "R6"], Some(LINE_2), "P-1", &[]),
            row(&["C1", "C2", "C3"], None, "Q-1", &[]),
        ],
        ..Default::default()
    };
    let mut book = PriceBook::default();
    book.by_mpn.insert(
        "P-1".into(),
        vec![
            quote(
                "Mouser",
                41_200,
                &[(1, 0.21), (10, 0.13), (100, 0.084), (1000, 0.05)],
            ),
            quote("DigiKey", 120, &[(1, 0.22)]),
            quote("LCSC", 0, &[(1, 0.05)]),
        ],
    );
    book.by_row
        .insert(ALT_A.into(), vec![quote("DigiKey", 5000, &[(1, 0.09)])]);
    book.by_row.insert(
        ALT_B.into(),
        vec![quote("DigiKey", 5000, &[(1, 0.30), (500, 0.04)])],
    );
    book.by_row
        .insert(LINE_2.into(), vec![quote("Mouser", 400, &[(1, 0.20)])]);
    book.by_mpn
        .insert("Q-1".into(), vec![quote("Mouser", 50_000, &[(1, 0.10)])]);
    let facts: RowFactsBook = HashMap::from([
        (
            ALT_A.to_string(),
            RowFacts {
                mpn: "A-1".into(),
                manufacturer: Some("Yageo".into()),
                lifecycle: Some("Active".into()),
            },
        ),
        (
            ALT_B.to_string(),
            RowFacts {
                mpn: "B-2".into(),
                manufacturer: Some("Murata".into()),
                lifecycle: Some("NRND".into()),
            },
        ),
    ]);
    let settings = StudioSettings {
        build_quantity: BOARDS,
        overage: Overage::percent(2),
        ..Default::default()
    };
    let mut model = StudioModel::build(Some(&table), &book, &settings);
    let sourcing = Sourcing::build(&table, &model, &book, &facts, stored, variant);
    model.apply_sourcing(&sourcing);
    StudioBuilt {
        model,
        sourcing,
        places: HashMap::new(),
        cache: price_cache_of(&book, Some(cached_at())),
    }
}

pub(super) fn app_with(stored: &[BomLineAlternates]) -> (Signex, ProjectId) {
    let (mut app, id) = shown_with(sourced_built(stored, None));
    // The build the tab shows read the project as it is now.
    if let Some(shown) = app.document_view.bom_studio_tabs.get_mut(&id) {
        shown.build.alternates_seen = Some(Vec::new());
        // Line 1 is the one the pane shows (the table opens on C1).
        shown.selected = Some(LINE_1.to_string());
    }
    (app, id)
}

fn data(app: &Signex) -> &signex_types::project::ProjectData {
    &app.document_state.projects[0].data
}

fn event(app: &mut Signex, id: ProjectId, event: SourcingEvent) {
    send(app, id, TabEvent::Sourcing(event));
}

fn picked(app: &Signex, id: ProjectId, line: &str) -> Option<(String, String)> {
    let cell = tab(app, id)
        .built
        .as_ref()?
        .sourcing
        .pick(line)?
        .cell
        .clone()?;
    Some((cell.mpn, cell.distributor))
}

fn at(mpn: &str, distributor: &str) -> Option<(String, String)> {
    Some((mpn.into(), distributor.into()))
}

#[test]
fn each_pick_rule_is_stored_for_the_line_and_read_back_on_a_reopen() {
    let (mut app, id) = app_with(&[]);
    assert_eq!(picked(&app, id, LINE_1), at("P-1", "Mouser"), "the default");
    for (rule, expected) in [
        (RuleChoice::CheapestInStock, BomPickRule::CheapestInStock),
        (RuleChoice::PreferredFirst, BomPickRule::PreferredFirst),
    ] {
        event(
            &mut app,
            id,
            SourcingEvent::RulePicked {
                line: LINE_1.into(),
                rule,
            },
        );
        assert_eq!(data(&app).bom_pick_of(LINE_1).0, expected);
        let reopened = sourced_built(&data(&app).bom_alternates, None);
        assert_eq!(
            tab(&app, id).built.as_ref().unwrap().sourcing.resolution,
            reopened.sourcing.resolution,
            "{rule:?}"
        );
    }
    // Fixed takes the cell the line buys from now and keeps it.
    event(
        &mut app,
        id,
        SourcingEvent::RulePicked {
            line: LINE_1.into(),
            rule: RuleChoice::Fixed,
        },
    );
    let (pick, fixed) = data(&app).bom_pick_of(LINE_1);
    assert_eq!(pick, BomPickRule::Fixed);
    assert_eq!(
        fixed,
        Some(&BomFixedCell {
            mpn: "P-1".into(),
            distributor: "Mouser".into(),
            unknown: Default::default(),
        })
    );
    let reopened = sourced_built(&data(&app).bom_alternates, None);
    assert_eq!(
        reopened.sourcing.line(LINE_1).unwrap().sourcing.rule,
        PickRule::Fixed(signex_output::bom::studio::CellKey {
            mpn: "P-1".into(),
            distributor: "Mouser".into()
        })
    );
}

#[test]
fn a_press_on_a_price_fixes_the_line_and_one_undo_takes_it_back() {
    let (mut app, id) = app_with(&[]);
    event(
        &mut app,
        id,
        SourcingEvent::CellPicked {
            line: LINE_1.into(),
            cell: signex_output::bom::studio::CellKey {
                mpn: "A-1".into(),
                distributor: "DigiKey".into(),
            },
        },
    );
    assert_eq!(data(&app).bom_pick_of(LINE_1).0, BomPickRule::Fixed);
    assert_eq!(picked(&app, id, LINE_1), at("A-1", "DigiKey"));
    let model = tab(&app, id).model().unwrap();
    let line = model.lines.iter().find(|l| l.id == LINE_1).unwrap();
    assert_eq!(line.supplier.as_deref(), Some("DigiKey"));
    assert_eq!(line.unit_price, Some(0.09));
    assert_eq!(line.line_total, Some(27.54));
    assert_eq!(line.stock, Some(5000));
    assert!(line.issues.contains(&StudioIssue::Alternate));

    // The rebuild the pick asked for lands, as it does in the app, so the
    // tab is not left waiting on it.
    let generation = tab(&app, id).build.generation;
    assert!(tab(&app, id).build.pending, "the pick asked for a rebuild");
    let stored = data(&app).bom_alternates.clone();
    let _ = app.update(crate::app::Message::from(
        crate::app::bom_tab::BomStudioMsg::Built {
            project_id: id,
            generation,
            result: Box::new(Ok(sourced_built(&stored, None))),
        },
    ));
    assert!(!tab(&app, id).build.pending);
    assert!(app.step_project_tab_history(id, true), "one step back");
    assert!(data(&app).bom_alternates.is_empty(), "the whole edit");
    let _ = app.sync_bom_studio();
    assert_eq!(tab(&app, id).build.generation, generation + 1, "rebuilds");
    assert!(!app.step_project_tab_history(id, true), "nothing more");
}

#[test]
fn a_fixed_cell_that_is_no_longer_offered_stays_saved_and_warns() {
    let gone = vec![BomLineAlternates {
        line: LINE_1.into(),
        pick: BomPickRule::Fixed,
        fixed: Some(BomFixedCell {
            mpn: "P-1".into(),
            distributor: "Gone".into(),
            unknown: Default::default(),
        }),
        ..Default::default()
    }];
    let (app, id) = app_with(&gone);
    let line = tab(&app, id)
        .model()
        .unwrap()
        .lines
        .iter()
        .find(|l| l.id == LINE_1)
        .unwrap();
    assert!(line.issues.contains(&StudioIssue::FixedGone));
    assert_eq!(line.supplier, None);
    assert!(
        data(&app).bom_alternates.is_empty(),
        "the tab's data is not the project's: nothing was rewritten"
    );
}

#[test]
fn the_bulk_pick_fixes_every_ticked_line_with_stock_in_one_undo_step() {
    let (mut app, id) = app_with(&[]);
    for line in [LINE_1, LINE_3] {
        send(&mut app, id, TabEvent::LineChecked(line.into()));
    }
    event(&mut app, id, SourcingEvent::CheapestPickRequested);
    let fixed = |line| data(&app).bom_pick_of(line).1.cloned();
    assert_eq!(
        fixed(LINE_1),
        Some(BomFixedCell {
            mpn: "P-1".into(),
            distributor: "Mouser".into(),
            unknown: Default::default(),
        })
    );
    assert_eq!(
        fixed(LINE_3),
        Some(BomFixedCell {
            mpn: "Q-1".into(),
            distributor: "Mouser".into(),
            unknown: Default::default(),
        })
    );
    assert_eq!(fixed(LINE_2), None, "an unticked line is left alone");
    assert!(app.step_project_tab_history(id, true));
    assert!(data(&app).bom_alternates.is_empty(), "both in one step");
    assert!(!app.step_project_tab_history(id, true));
}

#[test]
fn a_pick_made_in_a_variant_writes_only_that_variants_override() {
    let (mut app, id) = app_with(&[]);
    app.document_state.projects[0]
        .data
        .variant_definitions
        .push("Lite".into());
    // The tab shows the variant (the pick of one asks for a build, which
    // this test does not run).
    if let Some(shown) = app.document_view.bom_studio_tabs.get_mut(&id) {
        shown.variant = Some("Lite".into());
    }
    event(
        &mut app,
        id,
        SourcingEvent::RulePicked {
            line: LINE_1.into(),
            rule: RuleChoice::CheapestInStock,
        },
    );
    let entry = &data(&app).bom_alternates[0];
    assert!(entry.pick.is_default(), "the line's own rule is untouched");
    assert_eq!(entry.variants["Lite"].pick, BomPickRule::CheapestInStock);
    assert!(
        entry.variants["Lite"].rows.is_empty(),
        "a copy of the line's stored rows, which the project does not hold"
    );
    assert!(app.step_project_tab_history(id, true));
    assert!(data(&app).bom_alternates.is_empty());
}

#[test]
fn the_column_mode_the_divider_and_the_pane_are_kept_in_the_tab() {
    let (mut app, id) = app_with(&[]);
    event(&mut app, id, SourcingEvent::ModePicked(ColumnMode::Compare));
    assert!(tab(&app, id).sourcing.is_compare());
    assert!(
        tab(&app, id).is_shown(&signex_output::bom::studio::StudioColumn::PerSupplier(
            "Mouser".into()
        ))
    );
    assert_eq!(tab(&app, id).sourcing.permille, DEFAULT_PERMILLE);
    // A move does nothing until the divider is held.
    event(&mut app, id, SourcingEvent::DividerMoved(0.3));
    assert_eq!(tab(&app, id).sourcing.permille, DEFAULT_PERMILLE);
    event(&mut app, id, SourcingEvent::DividerPressed);
    event(&mut app, id, SourcingEvent::DividerMoved(0.4));
    assert_eq!(tab(&app, id).sourcing.permille, 600);
    event(&mut app, id, SourcingEvent::DividerMoved(0.0));
    assert_eq!(tab(&app, id).sourcing.permille, MAX_PERMILLE);
    event(&mut app, id, SourcingEvent::DividerMoved(1.0));
    assert_eq!(tab(&app, id).sourcing.permille, MIN_PERMILLE);
    event(&mut app, id, SourcingEvent::DividerMoved(0.5));
    event(&mut app, id, SourcingEvent::DividerReleased);
    event(&mut app, id, SourcingEvent::DividerMoved(0.9));
    assert_eq!(tab(&app, id).sourcing.permille, 500, "released");
    // The ratio outlives a rebuild and a change of line.
    let generation = tab(&app, id).build.generation;
    let _ = app.update(crate::app::Message::from(
        crate::app::bom_tab::BomStudioMsg::Built {
            project_id: id,
            generation,
            result: Box::new(Ok(sourced_built(&[], None))),
        },
    ));
    send(&mut app, id, TabEvent::LineSelected(LINE_3.into()));
    assert_eq!(tab(&app, id).sourcing.permille, 500);
    // The collapse button and a double-click on the divider both toggle.
    assert!(!tab(&app, id).sourcing.collapsed);
    event(&mut app, id, SourcingEvent::PaneToggled);
    assert!(tab(&app, id).sourcing.collapsed);
    event(&mut app, id, SourcingEvent::PaneToggled);
    assert!(!tab(&app, id).sourcing.collapsed);
    assert_eq!(tab(&app, id).sourcing.permille, 500, "kept while collapsed");
}

#[test]
fn dragging_an_alternate_reorders_the_approved_list_as_one_undo_step() {
    let (mut app, id) = app_with(&[]);
    app.document_state.projects[0].data.bom_alternates = vec![BomLineAlternates {
        line: LINE_1.into(),
        rows: vec![ALT_A.into(), ALT_B.into()],
        ..Default::default()
    }];
    event(
        &mut app,
        id,
        SourcingEvent::PartGripPressed {
            line: LINE_1.into(),
            part: 2,
        },
    );
    event(
        &mut app,
        id,
        SourcingEvent::PartDropped {
            line: LINE_1.into(),
            onto: 1,
        },
    );
    assert_eq!(data(&app).bom_alternates_of(LINE_1), [ALT_B, ALT_A]);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(data(&app).bom_alternates_of(LINE_1), [ALT_A, ALT_B]);
    // The preferred part has no grip: a drop with nothing held does nothing.
    event(
        &mut app,
        id,
        SourcingEvent::PartDropped {
            line: LINE_1.into(),
            onto: 2,
        },
    );
    assert_eq!(data(&app).bom_alternates_of(LINE_1), [ALT_A, ALT_B]);
}
