//! #3971: what reads the pour fills while the board job owes them. The area
//! panel's Copper card and the Polygon Manager say "updating" and show the
//! copper once the job lands; a Repour's report waits for the job and is
//! said when it lands. Driven through `Signex::update`.

use std::path::Path;

use pcb_geom::ClickMode;
use signex_i18n::{ids, t};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::pcb_board_job_tests::{app, land_jobs, open};
use crate::app::state::pour_report::pour_report;
use crate::app::state::poured_board;
use crate::app::{Message, Signex, UiMsg};
use crate::diagnostics::logged_count;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, ZoneFacts, copper_updating};
use crate::pcb_canvas::PcbCanvasMsg;

/// The area panel of the pour picked on the board in view.
fn area_panel(app: &Signex) -> ZoneFacts {
    let board = app.document_view.panel_ctx.pcb_board.as_ref();
    match board.and_then(|b| b.primitive.clone()) {
        Some(PcbPrimitiveFacts::Zone(facts)) => facts,
        other => panic!("the area panel, not {other:?}"),
    }
}

/// Whether the area panel's Copper card says "updating".
fn says_updating(app: &Signex) -> bool {
    copper_updating(
        &area_panel(app),
        app.document_view.panel_ctx.polygons_updating,
    )
}

#[test]
fn the_area_panel_says_updating_until_the_job_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    // Inside the net-1 pour, off its pads and the net-2 pour.
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(45.0, 15.0),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
    let facts = area_panel(&app);
    assert!(facts.is_pour);
    assert_eq!(facts.copper, None, "not filled in update");
    assert!(says_updating(&app), "updating, not an empty copper area");

    land_jobs(&mut app);
    let facts = area_panel(&app);
    assert!(
        facts.copper.is_some_and(|(area, _)| area > 0.0),
        "{facts:?}"
    );
    assert!(!says_updating(&app));
}

#[test]
fn the_polygon_manager_shows_updating_rows_then_their_copper() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    let id = AppCommandId::new("polygon_manager").unwrap();
    let _shown = app.update(Message::Menu(MenuMessage::Command(id)));
    let docs = &app.document_state;
    assert!(docs.tabs[docs.active_tab].kind.is_polygon_manager());
    let ctx = &app.document_view.panel_ctx;
    let rows = &ctx.polygons.as_ref().expect("the rows").rows;
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter().all(|row| row.area_mm2.is_none()),
        "no copper yet"
    );
    assert!(ctx.polygons_updating, "the rows say updating");

    land_jobs(&mut app);
    let ctx = &app.document_view.panel_ctx;
    let rows = &ctx.polygons.as_ref().expect("the rows").rows;
    assert!(
        rows.iter().all(|row| row.area_mm2.is_some()),
        "their copper"
    );
    assert!(!ctx.polygons_updating);
}

#[test]
fn a_repour_report_waits_for_the_job_and_is_said_when_it_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, board_of_pours(9));
    land_jobs(&mut app);
    let said = repour_line(&app, &path);
    let words = said.replace(['\u{2068}', '\u{2069}'], "");
    assert!(words.contains("9 polygon pours"), "{said}");
    assert_eq!(logged_count(&said), 0);

    // The report is said when the job lands through `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    app.repour_board_in_view(false);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.owes_report(&path), "owed to the job");
    assert!(ratsnest.job_in_flight(&path));
    assert_eq!(logged_count(&said), 0, "not said before the job lands");

    land_jobs(&mut app);
    assert!(!app.interaction_state.pcb_ratsnest.owes_report(&path));
    assert_eq!(caught.count(&said), 1, "said once the job landed");
}

/// [`poured_board`] with more net-2 pours below it, `pours` in all: a pour
/// count no other test's Repour report has, so the report line is this
/// test's own in the Messages ring every test shares.
pub(super) fn board_of_pours(pours: u128) -> PcbBoard {
    let mut board = poured_board();
    for n in 2..pours {
        let mut zone = board.zones[1].clone();
        zone.uuid = Uuid::from_u128(0x100 + n);
        let below = 30.0 + 20.0 * n as f64;
        for point in &mut zone.outline {
            point.y += below;
        }
        board.zones.push(zone);
    }
    board
}

/// The Messages line a Repour of the whole board at `path` says, for the
/// fills a full fill of it gives.
pub(super) fn repour_line(app: &Signex, path: &Path) -> String {
    let board = app.document_state.pcb_board(path).expect("the board");
    let fills = pcb_geom::zone_fills(board);
    let report = pour_report(board, &fills, None);
    let total = |key: &str| -> u64 { report.iter().filter_map(|p| p[key].as_u64()).sum() };
    t!(
        app.ui_state.i18n,
        ids::PCB_POUR_REPOURED,
        "pours" => report.len(),
        "pieces" => total("pieces"),
        "islands" => total("islands_removed")
    )
    .into_string()
}
