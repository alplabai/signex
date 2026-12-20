//! Step 0 of #4137: the reference of the unmodified DRC on one named board,
//! kept for every later phase of #4136 to compare with. Ignored: run it in
//! release, by hand, once per board.
//!
//! `SIGNEX_TIMING_BOARD` names a `.snxpcb`; `SIGNEX_STEP0_OUT` names the
//! folder the reference is written to. The board's `.snxprj` is read when
//! it is beside the board. The seven corpus boards made by the
//! binary-layout importer have none (#2481): for them the run says so and
//! uses no net classes, as the routing fixtures do; the rules are the
//! built-in defaults either way, since no corpus project stores rules.
//!
//! Written per board: `report.json` (the full report, its cautions apart
//! since they are not serialised), `route.json` and `move.json` (the
//! findings each scripted edit's answer lists, with the coverage of the
//! reports it was read from), `rules.txt` (the compiled rules). Printed:
//! the first check in this process, one warm-up and `TIMED` timed checks,
//! each sample, the median and the range. Every timed report must equal
//! the first one.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use signex_drc::edit_findings::added_on;
use signex_drc_dsl::hermetic::{Layers, check_report_in_memory, compile_rules, drc_layers};
use signex_types::check::{CheckReport, Finding};
use signex_types::format::SnxPcb;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::project::{DrcRuleSet, files_on_disk, parse_project_bytes};
use uuid::Uuid;

/// Timed checks after the first check and the warm-up.
const TIMED: usize = 7;

/// The first line of a Git LFS pointer.
const LFS_POINTER: &str = "version https://git-lfs.github.com/spec/v1";

/// The id of the track the scripted route adds.
const ROUTED_TRACK: u128 = 0x4137_0000_0000_0000_0000_0000_0000_0001;

/// How far the routed track lies from the track it copies, in mm.
const ROUTE_OFFSET_MM: f64 = 0.2;

/// How far the scripted move drags the moved track, in mm.
const MOVE_OFFSET_MM: f64 = 0.1;

#[test]
#[ignore = "a reference capture: run in release with --ignored --nocapture"]
fn step0_reference_of_a_named_board() {
    let (Some(named), Some(out)) = (
        std::env::var_os("SIGNEX_TIMING_BOARD"),
        std::env::var_os("SIGNEX_STEP0_OUT"),
    ) else {
        panic!("set SIGNEX_TIMING_BOARD to a .snxpcb and SIGNEX_STEP0_OUT to a folder");
    };
    let board_path = PathBuf::from(named);
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).expect("create the output folder");
    let text = std::fs::read_to_string(&board_path).expect("read the board");
    assert!(
        !text.starts_with(LFS_POINTER),
        "{}: a Git LFS pointer; run `git lfs pull`",
        board_path.display()
    );
    let board = SnxPcb::parse(&text).expect("parse the board").board;
    let classes = net_classes(&board_path);
    let machine = DrcRuleSet::default();
    let (profile, stored) = drc_layers(None, &machine);
    let layers = Layers {
        profile: profile.cloned(),
        project: stored.cloned(),
    };
    let rules = compile_rules(&board, &classes, &layers).expect("rules");
    write(&out, "rules.txt", &format!("{rules:#?}\n"));
    let name = board_path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    let check = |board: &PcbBoard| {
        check_report_in_memory(board, &rules, &name, &*en_us).expect("the check runs")
    };

    let started = Instant::now();
    let first = check(&board);
    println!("STEP0_FIRST_MS={:.1}", ms(started));
    let started = Instant::now();
    assert_eq!(check(&board), first, "the warm-up report differs");
    println!("STEP0_WARMUP_MS={:.1}", ms(started));
    let mut samples = Vec::with_capacity(TIMED);
    for _ in 0..TIMED {
        let started = Instant::now();
        let report = check(&board);
        samples.push(ms(started));
        assert_eq!(report, first, "a timed report differs from the first");
    }
    print_samples(&samples);
    write(&out, "report.json", &report_json(&first));

    let (routed, route_items) = routed(&board);
    let after_route = check(&routed);
    let route = added_on(None, &after_route, &route_items);
    write(
        &out,
        "route.json",
        &edit_json(&route_items, None, &after_route, &route),
    );
    let (moved, move_items) = moved(&board);
    let after_move = check(&moved);
    let reply = added_on(Some(&first), &after_move, &move_items);
    write(
        &out,
        "move.json",
        &edit_json(&move_items, Some(&first), &after_move, &reply),
    );
    println!(
        "STEP0_BOARD footprints={} tracks={} vias={} zones={} findings={} incomplete={} warnings={} route_reply={} move_reply={}",
        board.footprints.len(),
        board.segments.len(),
        board.vias.len(),
        board.zones.len(),
        first.findings.len(),
        first.incomplete,
        first.warnings.len(),
        route.len(),
        reply.len(),
    );
}

/// The net classes of the project beside `board`; none when it has no
/// project, which the run prints.
fn net_classes(board: &Path) -> Vec<NetClass> {
    let path = board.with_extension("snxprj");
    let Ok(bytes) = std::fs::read(&path) else {
        println!("STEP0_PROJECT=absent net_classes=0");
        return Vec::new();
    };
    let project =
        parse_project_bytes(&path, &bytes, files_on_disk(&path)).expect("parse the project");
    assert!(
        project.rules.is_none(),
        "a corpus project with stored rules"
    );
    println!(
        "STEP0_PROJECT=present net_classes={}",
        project.net_classes.len()
    );
    project.net_classes
}

/// The board with one more track: a copy of the middle track, moved
/// `ROUTE_OFFSET_MM` up, on the net of the first track of another net.
fn routed(board: &PcbBoard) -> (PcbBoard, BTreeSet<String>) {
    let mut routed = board.clone();
    let source = &board.segments[board.segments.len() / 2];
    let net = (board.segments.iter())
        .map(|segment| segment.net)
        .find(|net| *net != source.net)
        .unwrap_or(source.net);
    let mut track = source.clone();
    track.uuid = Uuid::from_u128(ROUTED_TRACK);
    track.net = net;
    track.start.y += ROUTE_OFFSET_MM;
    track.end.y += ROUTE_OFFSET_MM;
    let id = track.uuid.to_string();
    routed.segments.push(track);
    (routed, BTreeSet::from([id]))
}

/// The board with its middle track dragged `MOVE_OFFSET_MM` right.
fn moved(board: &PcbBoard) -> (PcbBoard, BTreeSet<String>) {
    let mut moved = board.clone();
    let index = moved.segments.len() / 2;
    let track = &mut moved.segments[index];
    track.start.x += MOVE_OFFSET_MM;
    track.end.x += MOVE_OFFSET_MM;
    let id = track.uuid.to_string();
    (moved, BTreeSet::from([id]))
}

fn report_json(report: &CheckReport) -> String {
    let full = json!({ "report": report, "cautions": report.cautions });
    serde_json::to_string_pretty(&full).expect("serialise the report") + "\n"
}

fn edit_json(
    items: &BTreeSet<String>,
    before: Option<&CheckReport>,
    after: &CheckReport,
    reply: &[Finding],
) -> String {
    let coverage = |report: &CheckReport| json!({ "incomplete": report.incomplete, "warnings": report.warnings });
    let full = json!({
        "items": items,
        "before": before.map_or(Value::Null, coverage),
        "after": coverage(after),
        "reply": reply,
    });
    serde_json::to_string_pretty(&full).expect("serialise the edit") + "\n"
}

fn print_samples(samples: &[f64]) {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let line: Vec<String> = samples.iter().map(|ms| format!("{ms:.1}")).collect();
    println!("STEP0_SAMPLES_MS={}", line.join(","));
    println!(
        "STEP0_MEDIAN_MS={:.1} STEP0_MIN_MS={:.1} STEP0_MAX_MS={:.1}",
        sorted[sorted.len() / 2],
        sorted[0],
        sorted[sorted.len() - 1]
    );
}

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn write(out: &Path, name: &str, text: &str) {
    std::fs::write(out.join(name), text).expect("write the reference");
}
