//! #3332 — the placing tools place the end cap picked in their form: the
//! Track tool's tracks (a run being drawn takes a new pick from its next
//! leg), the Arc tool's arcs and the Line tool's lines. Every tool starts
//! Round; Esc in a pause puts the previous cap back.

use std::path::Path;

use signex_engine::pcb::draw::ArcMode;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use super::form_tests::{form, panel, tab};
use super::tests::{app_with_board, board_of, click, escape, grid_only, run};
use crate::app::Signex;
use crate::panels::PcbPrimitiveMsg;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, PrimitiveTarget};

fn pick(app: &mut Signex, path: &Path, cap: EndCap) {
    panel(
        app,
        PcbPrimitiveMsg::EndCapPicked {
            target: PrimitiveTarget::placement(path.to_path_buf()),
            cap,
        },
    );
}

/// The cap the form of the armed tool shows.
fn shown(app: &Signex) -> Option<EndCap> {
    match form(app) {
        PcbPrimitiveFacts::Track(f) => f.end_cap,
        PcbPrimitiveFacts::Arc(f) => f.end_cap,
        PcbPrimitiveFacts::Graphic(f) => f.end_cap,
        other => panic!("a form with an Ends row, not {other:?}"),
    }
}

fn track_caps(app: &Signex, path: &Path) -> Vec<EndCap> {
    board_of(app, path)
        .segments
        .iter()
        .map(|s| s.attributes.end_cap)
        .collect()
}

#[test]
fn the_track_tool_places_the_picked_cap_and_a_run_takes_a_new_pick() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    grid_only(&mut app);
    run(&mut app, "place_board_track");
    assert_eq!(shown(&app), Some(EndCap::Round), "a tool starts Round");

    pick(&mut app, &path, EndCap::Square);
    assert_eq!(shown(&app), Some(EndCap::Square), "the form shows the pick");
    click(&mut app, 2.0, 5.0);
    click(&mut app, 6.0, 5.0);
    let first = track_caps(&app, &path).len();
    assert!(first > 1, "the first leg is placed");
    assert!(
        track_caps(&app, &path)[1..]
            .iter()
            .all(|c| *c == EndCap::Square),
        "{:?}",
        track_caps(&app, &path)
    );

    pick(&mut app, &path, EndCap::Flat);
    click(&mut app, 6.0, 8.0);
    let caps = track_caps(&app, &path);
    assert!(caps.len() > first, "the next leg is placed: {caps:?}");
    assert!(
        caps[first..].iter().all(|c| *c == EndCap::Flat),
        "the run goes on Flat: {caps:?}"
    );
    assert_eq!(caps[0], EndCap::Round, "the board's track is untouched");
}

#[test]
fn esc_in_the_pause_puts_the_previous_cap_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "place_board_track");
    tab(&mut app);
    pick(&mut app, &path, EndCap::Flat);
    assert_eq!(shown(&app), Some(EndCap::Flat));
    escape(&mut app);
    assert_eq!(shown(&app), Some(EndCap::Round), "Esc reverts the pick");
}

#[test]
fn the_arc_tool_places_the_picked_cap() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    grid_only(&mut app);
    run(&mut app, "place_board_arc");
    assert_eq!(shown(&app), Some(EndCap::Round));
    panel(&mut app, PcbPrimitiveMsg::ArcModePicked(ArcMode::Edge));
    pick(&mut app, &path, EndCap::Square);
    assert_eq!(shown(&app), Some(EndCap::Square));
    click(&mut app, 20.0, 20.0);
    click(&mut app, 24.0, 20.0);
    let arcs = &board_of(&app, &path).free.arcs;
    assert_eq!(arcs.len(), 1, "two clicks make an arc by edge");
    assert_eq!(arcs[0].end_cap, EndCap::Square);
}

#[test]
fn the_line_tool_places_the_picked_cap() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    grid_only(&mut app);
    run(&mut app, "place_board_line");
    panel(
        &mut app,
        PcbPrimitiveMsg::AreaLayerPicked {
            target: PrimitiveTarget::placement(path.clone()),
            layer: PcbLayer::Technical(TechnicalLayer::FabTop),
        },
    );
    assert_eq!(shown(&app), Some(EndCap::Round));
    pick(&mut app, &path, EndCap::Flat);
    assert_eq!(shown(&app), Some(EndCap::Flat));
    click(&mut app, 1.0, 3.0);
    click(&mut app, 4.0, 3.0);
    let lines = &board_of(&app, &path).graphics;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].end_cap, EndCap::Flat);
}
