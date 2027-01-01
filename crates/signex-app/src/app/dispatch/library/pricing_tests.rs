//! Refresh All Pricing at the app seam: re-entrancy refusal and what the
//! Messages panel receives.

use iced::Task;
use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use signex_library::{
    ComponentRow, FailureKind, LibraryAdapter, PricingRefreshReport, RowFailure, StoreOutcome,
};
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use uuid::Uuid;

use crate::app::agent::journal::tests_support::another_bound_project;
use crate::app::bom_tab::tests_refresh_data::{
    FakeDistributor, install_client, library_on_disk, row as part,
};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{ContextMenuMsg, LibraryRowRef, Message, ProjectTreeAction, Signex};
use crate::library::messages::LibraryMessage;
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};
use crate::persist::run_task::outputs;

fn lines_containing(needle: &str) -> Vec<String> {
    crate::diagnostics::recent_entries()
        .into_iter()
        .map(|e| e.message)
        .filter(|m| m.contains(needle))
        .collect()
}

/// A project listing one open library, plus the row that names it.
fn app_with_open_library(name: &str) -> (Signex, LibraryRowRef) {
    app_with_library_at(name, PathBuf::from(format!("/libs/{name}/{name}.snxlib")))
}

fn app_with_library_at(name: &str, root: PathBuf) -> (Signex, LibraryRowRef) {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace("/proj", &[]);
    app.document_state.projects[0]
        .data
        .libraries
        .push(LibraryEntry {
            path: root.clone(),
            kind: LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        });
    app.refresh_panel_ctx();
    app.library.open_libraries.push(OpenLibrary {
        root: root.clone(),
        display_name: name.into(),
        library_id: Uuid::now_v7(),
        tables: Default::default(),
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
    let project_id = app.document_state.projects[0].id;
    (app, LibraryRowRef { project_id, root })
}

fn pick(app: &mut Signex, row: &LibraryRowRef) {
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::RefreshLibraryPricing(row.clone()),
    )));
}

#[test]
fn the_menu_action_starts_a_background_walk_without_blocking_update() {
    let (mut app, row) = app_with_open_library("PxStart");
    pick(&mut app, &row);
    let run = app
        .library
        .pricing_refresh
        .as_ref()
        .expect("a walk is recorded as running");
    assert_eq!(run.library_path, row.root);
    assert!(!run.cancel.load(Ordering::Relaxed));
    assert!(!lines_containing("Refresh All Pricing started for PxStart").is_empty());
}

/// Run the walk of a library on disk that holds a part the distributor
/// prices, one it is down for and one no distributor lists.
fn walk_three_parts(name: &str, set_up: impl FnOnce(&mut Signex, &Path)) {
    let dir = tempfile::tempdir().expect("a folder");
    let id = Uuid::now_v7();
    let good = part("GOOD", id, "M-1");
    let good_id = good.row_id;
    let unlisted = ComponentRow {
        supply: Vec::new(),
        ..part("NONE", id, "")
    };
    let rows = vec![good, part("BAD", id, "M-2"), unlisted];
    let (file, adapter) = library_on_disk(dir.path(), id, rows);
    let (mut app, row) = app_with_library_at(name, file);
    let distributor = FakeDistributor {
        down: vec!["BAD"],
        ..FakeDistributor::up(0.25, 7)
    };
    install_client(&mut app, distributor.client());
    set_up(&mut app, dir.path());

    let walk = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::RefreshLibraryPricing(row),
    )));
    let finished = (outputs(walk).into_iter()).find_map(|message| match message {
        Message::Library(LibraryMessage::PricingRefreshFinished { outcome, .. }) => Some(outcome),
        _ => None,
    });

    let outcome = finished.expect("the walk says how it ended");
    let report = outcome.as_ref().as_ref().expect("a report");
    assert_eq!((report.store.stored, report.failures.len()), (1, 2));
    let stored = adapter.table_pricing("R").expect("the prices read");
    let cached = &stored[&good_id]["Mouser"]["M-1"];
    assert_eq!((cached.currency.as_str(), cached.stock), ("EUR", Some(7)));
    let price = cached.headline_break().expect("a price").unit_price;
    assert_eq!(price, 0.25);
    let run = app.library.pricing_refresh.as_ref().expect("the run");
    assert!(run.finished.load(Ordering::SeqCst), "a quit waits no more");
}

#[test]
fn the_walk_stores_prices_through_the_library_and_reports_failures() {
    walk_three_parts("PxOutside", |_, _| ());
}

/// Such a library is written under its project's own stamp.
#[test]
fn the_walk_stores_prices_of_a_library_inside_an_open_project() {
    walk_three_parts("PxInside", |app, dir| {
        another_bound_project(app, &dir.join("Bound.snxprj"));
    });
}

#[test]
fn a_second_refresh_while_one_runs_is_refused_with_a_message() {
    // The refusal is said in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let (mut app, row) = app_with_open_library("PxBusy");
    pick(&mut app, &row);
    let first = Arc::clone(&app.library.pricing_refresh.as_ref().unwrap().cancel);

    pick(&mut app, &row);

    let refused: Vec<String> = (caught.messages().into_iter())
        .filter(|m| m.contains("Refresh All Pricing refused for PxBusy"))
        .collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("still running"));
    let still = app
        .library
        .pricing_refresh
        .as_ref()
        .expect("first walk kept");
    assert!(
        Arc::ptr_eq(&still.cancel, &first),
        "the running walk was not replaced"
    );
}

#[test]
fn finishing_frees_the_slot_and_reports_failures_and_a_summary() {
    let (mut app, row) = app_with_open_library("PxDone");
    pick(&mut app, &row);
    let report = PricingRefreshReport {
        rows_considered: 3,
        failures: vec![RowFailure {
            table: "R".into(),
            internal_pn: "R-7".into(),
            distributor: Some("Mouser".into()),
            kind: FailureKind::Auth,
            detail: "no Mouser API key in keyring".into(),
        }],
        store: StoreOutcome {
            stored: 2,
            dropped: Vec::new(),
        },
        ..Default::default()
    };

    let _ = app.update(Message::Library(LibraryMessage::PricingRefreshFinished {
        library_path: row.root.clone(),
        outcome: Arc::new(Ok(report)),
    }));

    assert!(app.library.pricing_refresh.is_none(), "slot freed");
    assert!(
        !lines_containing("Pricing PxDone: R / R-7: no Mouser API key in keyring (Mouser)")
            .is_empty(),
        "the failed row is named"
    );
    assert!(
        !lines_containing("PxDone: Pricing refresh: 2 updated, 1 failed (3 rows)").is_empty(),
        "the summary line"
    );
    // The slot is usable again.
    pick(&mut app, &row);
    assert!(app.library.pricing_refresh.is_some());
}

#[test]
fn a_walk_that_fails_as_a_whole_is_reported_and_frees_the_slot() {
    let (mut app, row) = app_with_open_library("PxFail");
    pick(&mut app, &row);
    let _ = app.update(Message::Library(LibraryMessage::PricingRefreshFinished {
        library_path: row.root.clone(),
        outcome: Arc::new(Err("library file is unreadable".into())),
    }));
    assert!(app.library.pricing_refresh.is_none());
    assert!(
        !lines_containing("Refresh All Pricing failed for PxFail: library file is unreadable")
            .is_empty()
    );
}

fn cancel_flag(app: &Signex) -> Arc<std::sync::atomic::AtomicBool> {
    Arc::clone(
        &app.library
            .pricing_refresh
            .as_ref()
            .expect("a walk is running")
            .cancel,
    )
}

#[test]
fn closing_the_library_cancels_its_walk() {
    let (mut app, row) = app_with_open_library("PxClose");
    pick(&mut app, &row);
    let flag = cancel_flag(&app);
    assert!(!flag.load(Ordering::Relaxed));
    app.library.close_library(&row.root);
    assert!(
        flag.load(Ordering::Relaxed),
        "a closed library must not be written to"
    );
}

#[test]
fn closing_another_library_leaves_the_walk_running() {
    let (mut app, row) = app_with_open_library("PxOther");
    pick(&mut app, &row);
    let flag = cancel_flag(&app);
    app.library
        .close_library(std::path::Path::new("/libs/Elsewhere/Elsewhere.snxlib"));
    assert!(!flag.load(Ordering::Relaxed));
}

#[test]
fn closing_the_project_leaves_its_librarys_walk_running() {
    let (mut app, row) = app_with_open_library("PxProj");
    pick(&mut app, &row);
    let flag = cancel_flag(&app);
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![app.document_state.projects[0].id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(
        crate::app::ProjectMsg::CloseRefsResolved {
            project_id: row.project_id,
            result,
        },
    ));
    assert!(app.document_state.projects.is_empty(), "the project closed");
    assert!(
        !flag.load(Ordering::Relaxed),
        "the library stays mounted (and may be shared), so its walk finishes and saves"
    );
}

#[test]
fn quitting_cancels_the_walk() {
    let (mut app, row) = app_with_open_library("PxQuit");
    pick(&mut app, &row);
    let flag = cancel_flag(&app);
    let _ = app.flush_quit_writes_then(Task::none());
    assert!(flag.load(Ordering::Relaxed));
}

/// #798 x #152: a read-only mount refuses Refresh All Pricing up front. The
/// job opens its own adapter on the path, so only the dispatcher guard
/// stands between the stock library and a price write.
#[test]
fn refresh_pricing_on_a_read_only_library_is_refused_and_starts_no_walk() {
    use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
    use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
    use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};

    let tmp = tempfile::tempdir().unwrap();
    let snxlib = tmp.path().join("PxRo.snxlib");
    LocalGitAdapter::init(
        &snxlib,
        SnxlibManifest {
            format: FORMAT_TOKEN.into(),
            library_id: Uuid::now_v7(),
            library: LibrarySection {
                name: "PxRo".into(),
                description: None,
                ..Default::default()
            },
            mode: LibraryMode::default(),
            workflow: WorkflowConfig::default(),
            users: UsersConfig::default(),
            classes: Vec::new(),
        },
        LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        },
    )
    .unwrap();
    let (mut app, row) = app_with_library_at("PxRo", snxlib.clone());
    // Mounting is idempotent: drop the placeholder so the real read-only
    // mount lands.
    app.library.open_libraries.clear();
    app.library.open_library_read_only(snxlib).unwrap();

    pick(&mut app, &row);

    assert!(
        app.library.pricing_refresh.is_none(),
        "no walk may start on a read-only mount"
    );
    let notice = app.document_view.error_notice.as_ref().expect("explained");
    assert_eq!(notice.title.render_en_us(), "Library Is Read-Only");
}
