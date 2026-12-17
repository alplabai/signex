//! A tab as a `.snxbom` snapshot and back.

use std::path::{Path, PathBuf};

use signex_output::bom::studio::{CellKey, PickRule, StudioColumn, StudioFilter, StudioIssue};
use signex_types::bom_snapshot::{
    self, ApprovedMpn, SnapshotFilter, SnapshotIssue, SnapshotPickRule, SnapshotProject,
};

use super::snapshot::{snapshot_of, tab_of, with_folder};
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::tests_data::{
    BOARDS, built, built_by_alternate, send, shown, shown_with, tab,
};

const TAKEN: &str = "2026-12-06T09:30:00Z";

fn project() -> SnapshotProject {
    SnapshotProject {
        name: "ProjectA".into(),
        path: "/work/dcdc/ProjectA.snxprj".into(),
    }
}

#[test]
fn the_snapshot_holds_every_line_with_its_offer_and_issues() {
    let (app, id) = shown();
    let snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    assert_eq!(snapshot.taken_at, TAKEN);
    assert_eq!(snapshot.build_qty, BOARDS);
    assert_eq!(snapshot.overage_basis_points, 200);
    assert_eq!(snapshot.currency.as_deref(), Some("EUR"));
    assert_eq!(
        snapshot.price_cache_at.as_deref(),
        Some("2026-11-18T09:12:00Z")
    );
    assert_eq!(snapshot.lines.len(), 6, "hidden lines are kept too");

    let model = built().model;
    let ten_uf = &snapshot.lines[0];
    let line = &model.lines[0];
    assert_eq!(ten_uf.id, line.id);
    assert_eq!(ten_uf.designators, ["C1", "C2", "C5"]);
    assert_eq!(ten_uf.per_board, 3);
    assert_eq!(
        ten_uf.approved,
        [ApprovedMpn {
            mpn: "GRM21BR71E106KA73L".into(),
            preferred: true
        }]
    );
    assert_eq!(ten_uf.pick, SnapshotPickRule::PreferredFirst);
    assert!(ten_uf.issues.is_empty());
    let offer = ten_uf.offer.as_ref().expect("priced from Mouser");
    assert_eq!(offer.distributor, "Mouser");
    assert_eq!(offer.unit_price_micros, 84_000);
    // The break the price is at, not the order quantity (306 here).
    assert_eq!(offer.break_qty, 100);
    assert_eq!(line.buy_qty, Some(306));
    assert_eq!(offer.stock, Some(41_200));
    assert_eq!(offer.age.as_deref(), Some("2 h"));

    // The header with no MPN: no approved part, no offer, a fault.
    let header = &snapshot.lines[3];
    assert!(header.approved.is_empty() && header.offer.is_none());
    assert_eq!(header.issues, [SnapshotIssue::NoMpn]);
    // The DNP diode fits none.
    assert_eq!(snapshot.lines[5].per_board, 0);
}

/// #3758: with no line's own part priced, the snapshot names the currency
/// of the first offer, the one the total is in.
#[test]
fn the_snapshot_names_the_currency_of_the_first_offer() {
    let (app, id) = shown_with(built_by_alternate());
    let snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    assert_eq!(snapshot.currency.as_deref(), Some("EUR"));
    assert!(snapshot.lines[0].offer.is_some(), "the alternate is priced");
}

#[test]
fn the_layout_is_the_columns_sort_and_filter_of_the_tab() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::FilterPicked(StudioFilter::Issues));
    send(&mut app, id, TabEvent::FilterEdited("conn".into()));
    send(
        &mut app,
        id,
        TabEvent::HeaderPressed(StudioColumn::Designators),
    );
    let snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    let layout = &snapshot.layout;
    assert_eq!(
        layout.columns.len(),
        19,
        "the 15 fixed, 3 suppliers, Status"
    );
    assert_eq!(layout.visible.len(), 13);
    assert_eq!(layout.sort_column, "designators");
    assert!(layout.sort_descending);
    assert_eq!(layout.filter, SnapshotFilter::Issues);
    assert_eq!(layout.text, "conn");
    assert_eq!(snapshot.lines.len(), 6, "the filter does not drop lines");
    assert!(layout.columns.contains(&"supplier:Mouser".to_string()));
}

#[test]
fn a_snapshot_made_from_a_tab_survives_the_codec() {
    let (app, id) = shown();
    let snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    let text = bom_snapshot::encode(&snapshot);
    assert_eq!(bom_snapshot::decode(&text), Ok(snapshot));
}

#[test]
fn a_tab_with_no_model_makes_no_snapshot() {
    let (mut app, id) = shown();
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .expect("the tab")
        .built = None;
    assert!(snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).is_none());
}

#[test]
fn the_project_path_is_relative_to_the_folder_it_is_saved_in() {
    let (app, id) = shown();
    let snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    let beside = with_folder(snapshot.clone(), Path::new("/work/dcdc"));
    assert_eq!(beside.project.path, "ProjectA.snxprj");
    let above = with_folder(snapshot.clone(), Path::new("/work"));
    assert_eq!(above.project.path, "dcdc/ProjectA.snxprj");
    let elsewhere = with_folder(snapshot.clone(), Path::new("/home/me"));
    assert_eq!(elsewhere.project.path, "/work/dcdc/ProjectA.snxprj");
}

#[test]
fn a_snapshot_opens_as_the_tab_it_was_saved_from() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::FilterPicked(StudioFilter::Issues));
    send(
        &mut app,
        id,
        TabEvent::HeaderPressed(StudioColumn::Designators),
    );
    send(&mut app, id, TabEvent::ColumnToggled(StudioColumn::Stock));
    let was = tab(&app, id);
    let snapshot = snapshot_of(was, project(), TAKEN.into(), &Default::default()).expect("a model");
    let file = PathBuf::from("/work/dcdc/power.snxbom");
    let opened = tab_of(&snapshot, file.clone());

    let meta = opened.snapshot.as_ref().expect("a snapshot tab");
    assert_eq!(meta.file, file);
    assert_eq!(meta.taken_at, TAKEN);
    assert_eq!(meta.project, "ProjectA");
    assert_eq!(opened.boards, BOARDS);
    assert_eq!(opened.overage, was.overage);
    assert_eq!(opened.currency.as_deref(), Some("EUR"));
    assert_eq!(opened.query, was.query);
    assert_eq!(opened.order, was.order);
    assert_eq!(opened.shown_columns(), was.shown_columns());
    assert_eq!(
        opened.built.as_ref().expect("a model").cache,
        was.built.as_ref().expect("a model").cache
    );

    // The same lines are shown, in the same order.
    let ids = |tab: &crate::app::bom_tab::BomStudioTab| -> Vec<String> {
        tab.visible_lines().iter().map(|l| l.id.clone()).collect()
    };
    assert_eq!(ids(&opened), ids(was));
    let (was_model, model) = (
        was.model().expect("a model"),
        opened.model().expect("a model"),
    );
    assert_eq!(model.lines.len(), was_model.lines.len());
    assert_eq!(model.currency, was_model.currency);
    for (got, want) in model.lines.iter().zip(&was_model.lines) {
        assert_eq!(got.index, want.index);
        assert_eq!(got.value, want.value);
        assert_eq!(got.mpn, want.mpn);
        assert_eq!(got.supplier, want.supplier);
        assert_eq!(got.buy_qty, want.buy_qty, "{}", want.value);
        assert_eq!(got.need, want.need, "{}", want.value);
        assert_eq!(got.dnp, want.dnp, "{}", want.value);
        let same = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            (None, None) => true,
            _ => false,
        };
        assert!(same(got.unit_price, want.unit_price), "{}", want.value);
        assert!(same(got.line_total, want.line_total), "{}", want.value);
        // The faults come back; Alternate and the lifecycle are the pick's.
        let faults = |issues: &[StudioIssue]| -> Vec<StudioIssue> {
            issues.iter().copied().filter(|i| i.is_problem()).collect()
        };
        assert_eq!(faults(&got.issues), faults(&want.issues), "{}", want.value);
    }
}

#[test]
fn the_stored_pick_rule_and_fixed_cell_are_written_and_read_back() {
    let mut built = built();
    let id = built.model.lines[0].id.clone();
    let cell = CellKey {
        mpn: "GRM21BR71E106KA73L".into(),
        distributor: "Mouser".into(),
    };
    built.sourcing.set_rule(&id, PickRule::Fixed(cell.clone()));
    let cheap = built.model.lines[1].id.clone();
    built.sourcing.set_rule(&cheap, PickRule::CheapestInStock);
    let (app, project_id) = shown_with(built);
    let snapshot = snapshot_of(
        tab(&app, project_id),
        project(),
        TAKEN.into(),
        &Default::default(),
    )
    .expect("a model");
    assert_eq!(
        snapshot.lines[0].pick,
        SnapshotPickRule::Fixed {
            mpn: cell.mpn.clone(),
            distributor: cell.distributor.clone()
        }
    );
    assert_eq!(snapshot.lines[1].pick, SnapshotPickRule::CheapestInStock);

    let opened = tab_of(&snapshot, PathBuf::from("/x.snxbom"));
    let again =
        snapshot_of(&opened, project(), TAKEN.into(), &Default::default()).expect("a model");
    for (got, want) in again.lines.iter().zip(&snapshot.lines) {
        assert_eq!(got.pick, want.pick, "{}", want.value);
        assert_eq!(
            got.offer.as_ref().map(|offer| offer.break_qty),
            want.offer.as_ref().map(|offer| offer.break_qty),
            "{}",
            want.value
        );
    }
}

#[test]
fn a_fixed_cell_that_is_gone_adds_no_fault_to_the_file() {
    let (app, id) = shown();
    let mut was = tab(&app, id).clone();
    let built = was.built.as_mut().expect("a model");
    built.model.lines[0].issues.push(StudioIssue::FixedGone);
    let snapshot =
        snapshot_of(&was, project(), TAKEN.into(), &Default::default()).expect("a model");
    assert!(snapshot.lines[0].issues.is_empty());
}

#[test]
fn a_line_overage_comes_back_as_the_lines_own() {
    let (app, id) = shown();
    let mut snapshot =
        snapshot_of(tab(&app, id), project(), TAKEN.into(), &Default::default()).expect("a model");
    snapshot.lines[1].overage_basis_points = Some(500);
    let opened = tab_of(&snapshot, PathBuf::from("/x.snxbom"));
    let line = &opened.model().expect("a model").lines[1];
    assert!(line.overage_is_override);
    assert_eq!(line.overage.basis_points(), 500);
    // 4 parts x 100 boards, plus 5 %.
    assert_eq!(line.need, 420);
    let project = &opened.model().expect("a model").lines[0];
    assert!(!project.overage_is_override);
    assert_eq!(project.need, 306);
}
