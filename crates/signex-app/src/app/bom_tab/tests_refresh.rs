//! Refresh prices (#2793): the fetch and the price cache write through a fake
//! distributor (no network), the Messages lines, the pick that a refresh
//! leaves alone, and the button that is inert while a run goes.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::Utc;
use signex_library::{ClientUnavailable, LibraryAdapter};
use signex_output::bom::studio::{
    CellKey, LineSourcing, PickRule, StudioIssue, approved_parts, resolve_picks,
};
use signex_output::bom::{PriceBook, PriceQuote, mpn_key};
use uuid::Uuid;

use super::refresh::{
    LibraryTarget, RefreshMsg, RefreshOutcome, RefreshPlan, admit_libraries, can_start,
    message_lines, run_plan,
};
use super::tests_data::{built, shown, tab};
use super::tests_refresh_data::{FakeDistributor, install_client, library_on_disk, row};
use crate::app::Message;
use crate::app::agent::journal::tests_support::{another_bound_project, with_native_ports};
use crate::app::state::NoticeAction;
use crate::library::bom_refresh_run::BomRefreshRun;
use crate::library::pricing::{LineLevel, PricingRefreshRun};
use crate::library::state::{LibraryDisplaySettings, LibraryState, OpenLibrary};
use crate::test_scope::OwnLines;

/// Admit and run `plan` with `resolve` for the distributors' clients.
fn run(
    plan: &RefreshPlan,
    resolve: impl Fn(&str) -> signex_library::ClientResult + Send + Sync + 'static,
) -> RefreshOutcome {
    let (mut app, _) = shown();
    install_client(&mut app, resolve);
    let (libraries, _claims) = admit_libraries(&mut app, plan.clone(), &Arc::default());
    assert_eq!(libraries.len(), plan.libraries.len(), "none was refused");
    run_plan(libraries)
}

fn plan_of(path: &std::path::Path, rows: &[Uuid]) -> RefreshPlan {
    RefreshPlan {
        libraries: vec![LibraryTarget {
            path: path.to_path_buf(),
            name: "Parts".into(),
            rows: rows.iter().copied().collect::<HashSet<_>>(),
        }],
    }
}

fn lines_of(outcome: &RefreshOutcome) -> Vec<(LineLevel, String)> {
    let (app, _) = shown();
    message_lines(app.ui_state.i18n.as_ref(), &Ok(outcome.clone()))
}

#[test]
fn a_refresh_stores_new_prices_and_moves_the_cache_time() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let good = row("GOOD", id, "M-1");
    let good_id = good.row_id;
    let (file, adapter) = library_on_disk(dir.path(), id, vec![good]);
    let plan = plan_of(&file, &[good_id]);

    let first = run(&plan, FakeDistributor::up(0.25, 7).client());
    let report = first.libraries[0].result.as_ref().expect("a report");
    assert_eq!((report.store.stored, report.failures.len()), (1, 0));
    let before = adapter.table_pricing("R").unwrap()[&good_id]["Mouser"]["M-1"].clone();
    assert_eq!(before.headline_break().unwrap().unit_price, 0.25);

    let second = run(&plan, FakeDistributor::up(0.30, 3).client());
    assert_eq!(second.changed_paths(), vec![file.clone()]);
    let after = adapter.table_pricing("R").unwrap()[&good_id]["Mouser"]["M-1"].clone();
    assert_eq!(after.headline_break().unwrap().unit_price, 0.30);
    assert_eq!(after.stock, Some(3));
    assert!(after.fetched_at > before.fetched_at, "the cache time moved");

    let lines = lines_of(&second);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, LineLevel::Info);
    assert_eq!(
        lines[0].1,
        "Prices refreshed for 1 parts. Fixed picks keep their cell."
    );
}

#[test]
fn a_failed_fetch_keeps_the_old_cache_and_says_which_distributor_and_why() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let good = row("GOOD", id, "M-1");
    let good_id = good.row_id;
    let (file, adapter) = library_on_disk(dir.path(), id, vec![good]);
    let plan = plan_of(&file, &[good_id]);
    let _ = run(&plan, FakeDistributor::up(0.25, 7).client());
    let old = adapter.table_pricing("R").unwrap()[&good_id]["Mouser"]["M-1"].clone();

    let down = FakeDistributor {
        down: vec!["GOOD"],
        ..FakeDistributor::up(9.99, 1)
    };
    let outcome = run(&plan, down.client());
    let report = outcome.libraries[0].result.as_ref().expect("a report");
    assert_eq!((report.store.stored, report.failures.len()), (0, 1));
    assert!(outcome.changed_paths().is_empty(), "nothing was written");
    let kept = adapter.table_pricing("R").unwrap()[&good_id]["Mouser"]["M-1"].clone();
    assert_eq!(kept, old, "the old price and its time stay");

    let lines = lines_of(&outcome);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].0, LineLevel::Warning);
    assert_eq!(
        lines[0].1,
        "Prices from Mouser were not refreshed (1 parts): Mouser network: timed out"
    );
    assert_eq!(
        lines[1].1,
        "No price was refreshed. The old prices and their time stay."
    );
}

#[test]
fn missing_credentials_name_the_distributor_and_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let good = row("GOOD", id, "M-1");
    let good_id = good.row_id;
    let (file, adapter) = library_on_disk(dir.path(), id, vec![good]);
    let outcome = run(&plan_of(&file, &[good_id]), |_| {
        Err(ClientUnavailable::AuthMissing(
            "Mouser: no API key in the keyring".into(),
        ))
    });
    assert!(adapter.table_pricing("R").unwrap().is_empty());
    let lines = lines_of(&outcome);
    assert_eq!(lines[0].0, LineLevel::Warning);
    assert_eq!(
        lines[0].1,
        "Prices from Mouser were not refreshed (1 parts): Mouser: no API key in the keyring"
    );
}

#[test]
fn a_partial_refresh_keeps_what_it_fetched_and_lists_the_failures() {
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::now_v7();
    let (good, bad) = (row("GOOD", id, "M-1"), row("BAD", id, "M-2"));
    let (good_id, bad_id) = (good.row_id, bad.row_id);
    let (file, adapter) = library_on_disk(dir.path(), id, vec![good, bad]);
    let down = FakeDistributor {
        down: vec!["BAD"],
        ..FakeDistributor::up(0.25, 7)
    };
    let outcome = run(&plan_of(&file, &[good_id, bad_id]), down.client());

    let stored = adapter.table_pricing("R").unwrap();
    assert!(stored.contains_key(&good_id), "the fetched price is kept");
    assert!(!stored.contains_key(&bad_id), "the failed row has none");
    assert_eq!(outcome.changed_paths(), vec![file]);
    let lines = lines_of(&outcome);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].1.contains("Mouser") && lines[0].1.contains("timed out"));
    assert_eq!(
        lines[1].1,
        "Prices refreshed for 1 parts; 1 could not be refreshed and keep their old price."
    );
    assert_eq!(lines[1].0, LineLevel::Warning);
}

#[test]
fn a_library_that_cannot_open_is_said_and_nothing_else_is_lost() {
    let missing = PathBuf::from("/nonexistent/Parts/Parts.snxlib");
    let outcome = run(
        &plan_of(&missing, &[Uuid::now_v7()]),
        FakeDistributor::up(1.0, 1).client(),
    );
    assert!(outcome.libraries[0].result.is_err());
    let lines = lines_of(&outcome);
    assert!(
        lines[0]
            .1
            .starts_with("Prices of library Parts were not refreshed: ")
    );
    let (app, _) = shown();
    let not_run = message_lines(app.ui_state.i18n.as_ref(), &Err("worker gone".into()));
    assert_eq!(not_run[0].1, "Prices were not refreshed: worker gone");
}

fn quote(stock: u32) -> PriceQuote {
    PriceQuote {
        distributor: "Mouser".into(),
        currency: "EUR".into(),
        stock: Some(stock),
        breaks: vec![(1, 0.21)],
        age: "now".into(),
    }
}

fn book_of(mpn: &str, stock: u32) -> PriceBook {
    let mut book = PriceBook::default();
    book.by_mpn.insert(mpn_key(mpn), vec![quote(stock)]);
    book
}

#[test]
fn a_fixed_pick_stays_when_a_refresh_drops_its_stock() {
    let mut model = built().model;
    let line = model
        .lines
        .iter()
        .find(|line| line.mpn.is_some() && line.need > 10)
        .expect("a priced line")
        .clone();
    let mpn = line.mpn.clone().expect("an MPN");
    let fixed = CellKey {
        mpn: mpn.clone(),
        distributor: "Mouser".into(),
    };
    let pick_in = |book: &PriceBook| {
        let parts = approved_parts(book, std::slice::from_ref(&mpn), None);
        let sourcing = LineSourcing::for_line(&line, parts, None, PickRule::Fixed(fixed.clone()));
        resolve_picks(&[sourcing]).picks.remove(0)
    };

    let before = pick_in(&book_of(&mpn, 100_000));
    assert_eq!(before.cell.as_ref(), Some(&fixed));
    assert!(before.issues().is_empty());

    // The refresh finds 10 left: the cell stays, and the line is short.
    let after = pick_in(&book_of(&mpn, 10));
    assert_eq!(after.cell.as_ref(), Some(&fixed), "never silently switched");
    assert_eq!(after.issues(), vec![StudioIssue::ShortStock]);
    model.apply_picks(std::slice::from_ref(&after));
    let shown = model.lines.iter().find(|l| l.id == line.id).unwrap();
    assert_eq!(shown.supplier.as_deref(), Some("Mouser"));
    assert!(shown.issues.contains(&StudioIssue::ShortStock));
}

pub(super) fn open_library(id: Uuid, rows: Vec<signex_library::ComponentRow>) -> LibraryState {
    let mut state = LibraryState {
        clock: Utc::now(),
        ..Default::default()
    };
    state.open_libraries.push(OpenLibrary {
        root: PathBuf::from("/tmp/refresh/P.snxlib"),
        display_name: "P".into(),
        library_id: id,
        tables: HashMap::from([("R".to_string(), rows)]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    state
}

#[test]
fn the_plan_asks_for_the_rows_the_lines_use_and_no_others() {
    let lib = Uuid::now_v7();
    let by_mpn = row("GRM21BR71E106KA73L", lib, "M-1");
    let alternate = row("ALT-ONE", lib, "M-2");
    let stranger = row("UNUSED", lib, "M-3");
    let (mpn_id, alt_id) = (by_mpn.row_id, alternate.row_id);
    let state = open_library(lib, vec![by_mpn, alternate.clone(), stranger]);
    let lines = built().model.lines;
    let alternates: Vec<signex_types::project::BomLineAlternates> =
        serde_json::from_value(serde_json::json!([{
            "line": "lib/c10",
            "rows": [format!("{lib}/{alt_id}")],
        }]))
        .expect("alternates");

    let plan = RefreshPlan::of(&lines, &alternates, &state);
    assert_eq!(plan.libraries.len(), 1);
    assert_eq!(
        plan.libraries[0].rows,
        HashSet::from([mpn_id, alt_id]),
        "the approved MPN's row and the line's alternate, not the stranger"
    );
    assert!(RefreshPlan::of(&lines, &[], &LibraryState::default()).is_empty());
}

#[test]
fn the_button_is_inert_while_a_refresh_runs_and_a_second_press_is_ignored() {
    let (mut app, id) = shown();
    assert!(can_start(tab(&app, id)));
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .unwrap()
        .refreshing = true;
    assert!(!can_start(tab(&app, id)));
    let generation = tab(&app, id).build.generation;
    let _ = app.update(Message::from(RefreshMsg::Pressed(id)));
    assert!(tab(&app, id).refreshing, "still the first run");
    assert_eq!(tab(&app, id).build.generation, generation);
    // Drawing it while it runs is pure and does not panic.
    let _ = app.view_bom_studio_tab(id);
}

#[test]
fn a_press_with_no_library_part_to_refresh_runs_nothing() {
    let (mut app, id) = shown();
    let _ = app.update(Message::from(RefreshMsg::Pressed(id)));
    assert!(!tab(&app, id).refreshing, "no library is open: nothing ran");
}

#[test]
fn a_run_that_wrote_nothing_leaves_the_tab_and_its_cache_time_as_they_were() {
    let (mut app, id) = shown();
    let cached = tab(&app, id).built.as_ref().unwrap().cache.newest;
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .unwrap()
        .refreshing = true;
    let generation = tab(&app, id).build.generation;
    let outcome = std::sync::Arc::new(Err::<RefreshOutcome, String>("offline".into()));
    let _ = app.update(Message::from(RefreshMsg::Finished {
        project_id: id,
        outcome,
    }));
    let tab = tab(&app, id);
    assert!(!tab.refreshing, "the button is back");
    assert_eq!(tab.build.generation, generation, "no rebuild was asked");
    assert_eq!(tab.built.as_ref().unwrap().cache.newest, cached);
}

#[test]
fn once_the_libraries_are_read_again_the_tab_builds_and_the_button_returns() {
    let (mut app, id) = shown();
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .unwrap()
        .refreshing = true;
    let generation = tab(&app, id).build.generation;
    let _ = app.update(Message::from(RefreshMsg::Reloaded(id)));
    assert!(!tab(&app, id).refreshing);
    assert_eq!(tab(&app, id).build.generation, generation + 1);
}

fn register_run(app: &mut crate::app::Signex, path: &str) -> BomRefreshRun {
    let run = BomRefreshRun {
        libraries: vec![PathBuf::from(path)],
        cancel: Default::default(),
        finished: Default::default(),
        claims: Vec::new(),
    };
    app.library.bom_refresh = Some(run.clone());
    run
}

#[test]
fn quitting_cancels_the_refresh_and_waits_for_its_worker_to_finish() {
    let (mut app, _) = shown();
    let run = register_run(&mut app, "/libs/Parts/Parts.snxlib");
    let _ = app.flush_quit_writes_then(iced::Task::none());
    assert!(
        run.cancel.load(Ordering::Relaxed),
        "the run is told to stop"
    );
    // The quit waits on the run's own flag: a worker that is saving sets it
    // when its commit is done, and the wait returns then, not before.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(150));
            run.finished.store(true, Ordering::SeqCst);
        });
        let start = std::time::Instant::now();
        assert!(PricingRefreshRun::wait_finished(
            std::slice::from_ref(&run.finished),
            std::time::Duration::from_secs(5)
        ));
        assert!(start.elapsed() >= std::time::Duration::from_millis(100));
    });
}

#[test]
fn one_quit_wait_covers_the_refresh_and_the_pricing_walk() {
    let (mut app, _) = shown();
    assert!(app.library.refresh_finished_flags().is_empty());
    let run = register_run(&mut app, "/libs/Parts/Parts.snxlib");
    assert_eq!(app.library.refresh_finished_flags().len(), 1);
    app.library.pricing_refresh = Some(PricingRefreshRun {
        library_path: PathBuf::from("/libs/Other/Other.snxlib"),
        cancel: Default::default(),
        finished: Default::default(),
        claim: None,
    });
    let flags = app.library.refresh_finished_flags();
    assert_eq!(flags.len(), 2);
    assert!(
        flags
            .iter()
            .any(|flag| std::sync::Arc::ptr_eq(flag, &run.finished))
    );
    // The wait holds until the slower of the two is done.
    assert!(!PricingRefreshRun::wait_finished(
        &flags,
        std::time::Duration::from_millis(60)
    ));
    run.finished.store(true, Ordering::SeqCst);
    assert!(!PricingRefreshRun::wait_finished(
        &flags,
        std::time::Duration::from_millis(60)
    ));
    for flag in &flags {
        flag.store(true, Ordering::SeqCst);
    }
    assert!(PricingRefreshRun::wait_finished(
        &flags,
        std::time::Duration::from_millis(60)
    ));
}

#[test]
fn closing_its_library_cancels_the_refresh_and_another_library_does_not() {
    let (mut app, _) = shown();
    let run = register_run(&mut app, "/libs/Parts/Parts.snxlib");
    app.library
        .cancel_bom_refresh_of(&[PathBuf::from("/libs/Other/Other.snxlib")]);
    assert!(!run.cancel.load(Ordering::Relaxed));
    app.library
        .cancel_bom_refresh_of(&[PathBuf::from("/libs/Parts/Parts.snxlib")]);
    assert!(run.cancel.load(Ordering::Relaxed));
}

#[test]
fn a_finished_refresh_frees_the_quit_slot_and_a_running_one_refuses_a_second() {
    let (mut app, id) = shown();
    let _ = register_run(&mut app, "/libs/Parts/Parts.snxlib");
    let _ = app.update(Message::from(RefreshMsg::Pressed(id)));
    assert!(!tab(&app, id).refreshing, "refused while one runs");
    let outcome = std::sync::Arc::new(Err::<RefreshOutcome, String>("offline".into()));
    let _ = app.update(Message::from(RefreshMsg::Finished {
        project_id: id,
        outcome,
    }));
    assert!(app.library.bom_refresh.is_none());
}

/// An open library named `name` at `file`, holding a part the tab's lines use.
fn used_library(name: &str, file: PathBuf) -> LibraryState {
    let id = Uuid::now_v7();
    let mut state = open_library(id, vec![row("GRM21BR71E106KA73L", id, "M-1")]);
    state.open_libraries[0].root = file;
    state.open_libraries[0].display_name = name.into();
    state
}

/// How many of the `caught` lines named `library` as not refreshed.
fn said_not_refreshed(caught: &OwnLines, library: &str) -> usize {
    // Fluent puts isolation marks around an argument.
    let named = format!("\u{2068}{library}\u{2069} were not refreshed: ");
    caught.count(&named)
}

#[test]
fn a_refresh_of_an_unbound_projects_library_is_refused_and_says_so() {
    // The press is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let (mut app, id) = shown();
    with_native_ports(&mut app);
    app.library = used_library("Unbound1", "/work/dcdc/lib/U.snxlib".into());
    assert_eq!(said_not_refreshed(&caught, "Unbound1"), 0);
    drop(app.update(Message::from(RefreshMsg::Pressed(id))));

    assert!(!tab(&app, id).refreshing, "nothing ran");
    assert!(app.library.bom_refresh.is_none());
    assert!(!app.document_state.document_saves.is_any_saving());
    let card = app.document_view.error_notice.as_ref().expect("a card");
    let offer = NoticeAction::SaveProjectAs { project: id };
    assert_eq!(card.action, Some(offer));
    assert_eq!(said_not_refreshed(&caught, "Unbound1"), 1);
}

/// The refused library is skipped, the others are refreshed, and the run
/// counts as their save until its end, a failed one too, was handled.
#[test]
fn a_refresh_skips_the_refused_library_and_counts_the_rest_as_saving() {
    // The press is handled in `update`, on this thread; the run's task is
    // dropped, so nothing of it runs elsewhere.
    let caught = OwnLines::begin();
    let (mut app, id) = shown();
    let dir = tempfile::tempdir().unwrap();
    another_bound_project(&mut app, &dir.path().join("Bound.snxprj"));
    let bound = dir.path().join("lib").join("B.snxlib");
    app.library = used_library("Bound2", bound.clone());
    let refused = used_library("Unbound2", "/work/dcdc/lib/U.snxlib".into());
    app.library.open_libraries.extend(refused.open_libraries);
    assert_eq!(said_not_refreshed(&caught, "Unbound2"), 0);
    drop(app.update(Message::from(RefreshMsg::Pressed(id))));

    let run = app.library.bom_refresh.as_ref().expect("a run");
    assert_eq!(run.libraries, vec![bound.clone()]);
    assert_eq!(said_not_refreshed(&caught, "Unbound2"), 1);
    assert_eq!(said_not_refreshed(&caught, "Bound2"), 0);
    assert!(app.document_state.document_saves.is_saving(&bound));

    let outcome = std::sync::Arc::new(Err::<RefreshOutcome, String>("offline".into()));
    drop(app.update(Message::from(RefreshMsg::Finished {
        project_id: id,
        outcome,
    })));
    assert!(!app.document_state.document_saves.is_saving(&bound));
}

#[test]
fn a_press_refused_as_busy_builds_no_refresh_plan() {
    let (mut app, id) = shown();
    let _ = register_run(&mut app, "/libs/Parts/Parts.snxlib");
    super::refresh::PLANS_BUILT.with(|built| built.set(0));
    let _ = app.update(Message::from(RefreshMsg::Pressed(id)));
    assert!(!tab(&app, id).refreshing, "refused while one runs");
    assert_eq!(super::refresh::PLANS_BUILT.with(std::cell::Cell::get), 0);
    // A free press still builds its plan.
    app.library.bom_refresh = None;
    let _ = app.update(Message::from(RefreshMsg::Pressed(id)));
    assert_eq!(super::refresh::PLANS_BUILT.with(std::cell::Cell::get), 1);
}
