//! #3580: the project reads of the agent channel (`query_bom`,
//! `check_requirements`, `bom_lines`, `update_pcb_from_schematic`) go through
//! the request path and see only the libraries of the document's project.
//! Project B's library holds the one priced row for the MPN project A's parts
//! carry. Each answer for A is checked against a control: the same request
//! once A lists library B too, which must show the price, so a request that
//! reads no price at all cannot pass.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use signex_library::distributor::PriceBreak;
use signex_library::{CachedPricing, DistributorListing, ManufacturerPart, RowPricing};
use uuid::Uuid;

use super::library_scope::{doc, entry, two_projects};
use super::{call_pending, call_settled, fixture, open_the_child, settle_pending};
use crate::app::Signex;
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::test_scope::OwnLines;

const MPN: &str = "RC0603";
const DISTRIBUTOR: &str = "Distributor B";
/// A unit price no other line has.
const PRICE: f64 = 0.0777;

/// Library B's one row carries `MPN` and a cached price.
fn price_in_library_b(app: &mut Signex, id_b: Uuid) {
    let library = app
        .library
        .open_libraries
        .iter_mut()
        .find(|library| library.library_id == id_b)
        .expect("library B is open");
    let row = library
        .tables
        .values_mut()
        .flatten()
        .next()
        .expect("a row in B");
    row.primary_mpn = ManufacturerPart::draft("Acme", MPN);
    row.supply = vec![DistributorListing::new(DISTRIBUTOR, "SKU-B")];
    let cached = CachedPricing {
        sku: "SKU-B".into(),
        currency: "USD".into(),
        stock: Some(500),
        breaks: vec![PriceBreak {
            qty: 1,
            unit_price: PRICE,
        }],
        fetched_at: Utc::now() - Duration::hours(1),
    };
    let pricing = RowPricing::from([(
        DISTRIBUTOR.to_string(),
        BTreeMap::from([("SKU-B".to_string(), cached)]),
    )]);
    let row_id = row.row_id;
    library.pricing.insert(row_id, pricing);
}

/// Every part of project A's open sheets carries `MPN`.
fn mpn_on_every_part(app: &mut Signex, dir: &Path) {
    let paths: Vec<PathBuf> = app
        .document_state
        .engines
        .keys()
        .filter(|path| path.starts_with(dir))
        .cloned()
        .collect();
    for path in paths {
        let engine = app.document_state.engines.get_mut(&path).expect("open");
        let mut sheet = engine.document().clone();
        for symbol in sheet.symbols.iter_mut().filter(|s| !s.is_power) {
            symbol.fields.insert("MPN".into(), MPN.into());
        }
        engine.set_document(sheet);
    }
}

/// Projects A and B open, B's library priced, A's parts carrying the MPN, A's
/// whole hierarchy in memory.
fn priced_in_b(a: &Path, b: &Path) -> (Signex, Uuid) {
    let (mut app, _, id_b) = two_projects(a, b);
    // Set only while a request runs, as on the channel.
    app.agent.serving = false;
    open_the_child(&mut app);
    price_in_library_b(&mut app, id_b);
    mpn_on_every_part(&mut app, a);
    (app, id_b)
}

/// Project A lists library B beside its own: the control.
fn list_library_b(app: &mut Signex, id_b: Uuid) {
    app.document_state.projects[0]
        .data
        .libraries
        .push(entry("B.snxlib", id_b));
}

fn template(columns: &[&str]) -> String {
    let mut text = String::from("format = \"snxbomt/1\"\n");
    for column in columns {
        text.push_str(&format!("\n[[columns]]\ncolumn = \"{column}\"\n"));
    }
    text.replace('\n', "\\n")
}

fn answered(reply: &Value) -> String {
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"].to_string()
}

/// A's `query_bom` shows no price from library B; with B listed it does.
#[test]
fn query_bom_prices_only_from_the_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_b) = priced_in_b(a.path(), b.path());
    let ask = |app: &mut Signex| {
        answered(&call_settled(
            app,
            "query_bom",
            json!({"document": doc(a.path())}),
        ))
    };
    let scoped = ask(&mut app);
    assert!(!scoped.contains(&PRICE.to_string()), "{scoped}");
    list_library_b(&mut app, id_b);
    let listed = ask(&mut app);
    assert!(listed.contains(&PRICE.to_string()), "{listed}");
}

/// A's `bom_lines` names no library B price, stock or distributor; with B
/// listed it does.
#[test]
fn bom_lines_prices_only_from_the_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_b) = priced_in_b(a.path(), b.path());
    let columns = template(&["designator", "unit_price", "stock", "distributor"]);
    let ask = |app: &mut Signex| {
        answered(&call_settled(
            app,
            "bom_lines",
            json!({"document": doc(a.path()), "template": columns}),
        ))
    };
    let scoped = ask(&mut app);
    assert!(!scoped.contains(DISTRIBUTOR), "{scoped}");
    list_library_b(&mut app, id_b);
    let listed = ask(&mut app);
    assert!(listed.contains(DISTRIBUTOR), "{listed}");
}

/// A's `bom_cost` requirement finds no price in library B, so its cost is
/// not known; with B listed the line is priced.
#[test]
fn check_requirements_prices_only_from_the_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_b) = priced_in_b(a.path(), b.path());
    app.document_state.projects[0].data.requirements = serde_json::from_value(json!([
        {"id": "cost", "kind": "bom_cost", "quantity": 1, "currency": "USD",
         "max_unit_cost": 100},
    ]))
    .expect("requirements");
    const UNKNOWN: &str = "have no cached price in USD";
    let ask = |app: &mut Signex| {
        answered(&call_settled(
            app,
            "check_requirements",
            json!({"document": doc(a.path())}),
        ))
    };
    let scoped = ask(&mut app);
    assert!(scoped.contains(UNKNOWN), "{scoped}");
    list_library_b(&mut app, id_b);
    let listed = ask(&mut app);
    assert!(!listed.contains(UNKNOWN), "{listed}");
}

/// `P.snxpcb` of an empty board in `dir`, named by project A, and no board
/// open: the board opens behind the request.
fn closed_board(app: &mut Signex, dir: &Path) {
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(dir.join("P.snxpcb"), text).expect("write the board");
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    fixture::activate(app, &dir.join("b.snxsch"));
}

/// Update PCB with the board closed reads the board's project's libraries
/// only. Library B's folder is gone, so reading it logs a warning that names
/// it: none for A's request, one once A lists B.
#[test]
fn update_pcb_with_the_board_closed_reads_only_the_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    // The flag is on only for the length of a request: the board's later
    // read runs with it off, which is the leak this test is for.
    app.agent.serving = false;
    closed_board(&mut app, a.path());
    // B's root is its `.snxlib` file.
    std::fs::remove_file(b.path().join("B.snxlib")).expect("remove B's library file");
    // B's library file, the root a read of it names; not B's folder, which
    // other lines name too (the agent registry's `Q.snxprj`).
    let named = b.path().join("B.snxlib").display().to_string();
    // The read's library errors are logged when its result lands in
    // `update`, on this thread.
    let caught = OwnLines::begin();
    let ask = |app: &mut Signex| {
        let reply = call_settled(
            app,
            "update_pcb_from_schematic",
            json!({"document": doc(a.path()), "dry_run": true}),
        );
        assert_eq!(reply["status"], "answered", "{reply}");
        caught.count(&named)
    };
    assert!(
        app.document_state
            .board_engine(&a.path().join("P.snxpcb"))
            .is_none(),
        "the board is closed"
    );
    assert_eq!(ask(&mut app), 0, "library B was read");
    list_library_b(&mut app, id_b);
    assert!(ask(&mut app) > 0, "the control reads library B");
}

/// A branch switch of project A starts and ends. It changes no document, so
/// nothing is reloaded for it.
fn switch_branch_of(app: &mut Signex, dir: &Path) {
    app.document_state.begin_branch_switch(dir.to_path_buf());
    app.begin_checkout("other".to_string());
    let done = SwitchDone {
        root: dir.to_path_buf(),
        branch: "other".to_string(),
        changed: vec![PathBuf::from("README.md")],
        reopen: Vec::new(),
        projects: Vec::new(),
    };
    let switched = ProjectGitMsg::BranchSwitched {
        project_id: app.document_state.projects[0].id,
        result: Ok(done),
    };
    // Its probes and reads of the repository are not what is tested.
    let _probes = app.update(switched.into());
}

/// How many lines name library B's file for a dry run of A's request, with a
/// branch switch after it was sent or without one.
fn lines_on_library_b(app: &mut Signex, (a, b): (&Path, &Path), is_switched: bool) -> usize {
    let named = b.join("B.snxlib").display().to_string();
    // The read's lines are logged when its result lands in `update`.
    let caught = OwnLines::begin();
    let args = json!({"document": doc(a), "dry_run": true});
    let pending = call_pending(app, "update_pcb_from_schematic", args);
    if is_switched {
        switch_branch_of(app, a);
    }
    let reply = settle_pending(app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    caught.count(&named)
}

/// A run that starts again after a branch switch reads the libraries of the
/// request's project only, as the first one does. The control, with library
/// B listed, reads B once more when a switch came, so the run did start again.
#[test]
fn update_pcb_started_again_after_a_switch_reads_only_the_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    // Set only while a request runs, as on the channel.
    app.agent.serving = false;
    closed_board(&mut app, a.path());
    std::fs::remove_file(b.path().join("B.snxlib")).expect("remove B's library file");
    let folders = (a.path(), b.path());

    let scoped = lines_on_library_b(&mut app, folders, true);
    assert_eq!(scoped, 0, "library B was read");

    list_library_b(&mut app, id_b);
    let once = lines_on_library_b(&mut app, folders, false);
    let twice = lines_on_library_b(&mut app, folders, true);
    assert!(once > 0, "the control reads library B");
    assert!(twice > once, "the run did not start again");
}
