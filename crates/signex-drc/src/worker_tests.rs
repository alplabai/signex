//! #4138: a check's report does not depend on how many workers ran it, on
//! the order their jobs ended in, or on a job they left out.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Map, json};
use signex_i18n::I18n;
use signex_types::check::CheckReport;
use signex_types::pcb::{ComponentType, PadType, PcbBoard, Point, Zone};
use signex_types::pcb_options::DrcWaiver;

use super::findings::check_report;
use super::run_after_tests::{Numbers, crowded_board, edit};
use super::tests::{board, footprint, id, pad, track};
use super::*;

const RULE: i64 = 200_000;
const TOP: &str = "TopCopper";

/// This many threads, each taking the next job when it is free.
struct Threads(usize);

impl Workers for Threads {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        let next = AtomicUsize::new(0);
        let work = || {
            while let Some(at) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|&at| at < count)
            {
                job(at);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..self.0 {
                scope.spawn(work);
            }
            work();
        });
    }
}

/// Runs the last job first, and leaves out each one whose number is a
/// multiple of `skipped`; counts the most jobs it was given at once.
struct LastFirst {
    skipped: Option<usize>,
    most: AtomicUsize,
}

impl LastFirst {
    fn new(skipped: Option<usize>) -> Self {
        Self {
            skipped,
            most: AtomicUsize::new(0),
        }
    }
}

impl Workers for LastFirst {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        self.most.fetch_max(count, Ordering::Relaxed);
        // The board's pours fill as one job; only work that was split is lost.
        let left_out =
            |at: usize| count > 1 && self.skipped.is_some_and(|by| at.is_multiple_of(by));
        (0..count).rev().filter(|&at| !left_out(at)).for_each(job);
    }
}

fn zone(n: u128, net: u32, rect: (f64, f64, f64, f64), hatch: Option<f64>) -> Zone {
    let (x0, y0, x1, y1) = rect;
    let mut zone = json!({
        "uuid": id(4000 + n), "net": net, "layer": TOP, "fill_type": "pour", "clearance": 0.3,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    });
    if let Some(width) = hatch {
        zone["fill_mode"] = json!("hatched");
        zone["hatch_width"] = json!(width);
        zone["hatch_gap"] = json!(width);
    }
    serde_json::from_value(zone).expect("a zone")
}

/// The crowded board of the edit tests (two pours, vias wider inside, parts,
/// tracks) with what else a check reads: a net tie, a copper arc, a pour
/// whose fill fails, a track that cannot be converted, and 600 tracks in and
/// beside a third pour, more copper than one job takes. Each second one is
/// equally near its two neighbours, and to the pour along its whole length.
fn full_board() -> PcbBoard {
    let mut full = crowded_board(&mut Numbers(1));
    let pads = vec![
        pad(91, (0.0, 0.0), 1, PadType::Smd, TOP),
        pad(92, (0.8, 0.0), 2, PadType::Smd, TOP),
    ];
    let mut tie = footprint(9, pads);
    tie.component.component_type = ComponentType::NetTie;
    tie.position = Point::new(-10.0, 0.0);
    full.footprints.push(tie);
    let arcs = json!([{
        "uuid": id(6000), "start": {"x": 0.0, "y": 0.0}, "mid": {"x": 2.0, "y": 2.0},
        "end": {"x": 4.0, "y": 0.0}, "width": 0.25, "layer": TOP, "net": 3
    }]);
    full.free.arcs = serde_json::from_value(arcs).expect("an arc");
    let rows = (0..600u32).map(|n| {
        let y = 0.35 * f64::from(n);
        track(100 + u128::from(n), (20.0, y), (30.0, y), 1 + n % 3, TOP)
    });
    full.segments.extend(rows);
    let too_far = track(900, (1.0e9, 0.0), (1.0, 0.0), 1, TOP);
    full.segments.push(too_far);
    full.zones.extend([
        zone(3, 4, (19.0, -1.0, 31.0, 211.0), None),
        zone(4, 1, (40.0, 0.0, 50.0, 10.0), Some(0.000_001)),
    ]);
    full
}

fn on(board: &PcbBoard, workers: &dyn Workers) -> DrcReport {
    let rules = DrcRules::new(RULE);
    run_on(board, &rules, &BodyModels::new(), workers).expect("every pour part ran")
}

#[test]
fn the_whole_report_is_the_same_with_any_number_of_workers() {
    let full = full_board();
    let one = on(&full, &OneWorker);
    for kind in [
        ViolationKind::Short,
        ViolationKind::Clearance,
        ViolationKind::Unconnected,
    ] {
        assert!(one.count(kind) > 0, "{kind:?}");
    }
    assert_eq!(one.failed_fills.len(), 1, "the hatched pour");
    assert!(one.items_not_checked() > 1, "and the track with no place");

    for workers in [2, 4, 8] {
        assert!(on(&full, &Threads(workers)) == one, "{workers} workers");
    }
    let last_first = LastFirst::new(None);
    assert!(on(&full, &last_first) == one, "the last job first");
    assert!(last_first.most.into_inner() > 2, "the copper was split");
}

/// A lost job is run again, never read as a clean part. (A lost pour fill
/// fails the check: `pcb-geom`'s `zone_fill/plan_tests.rs`.)
#[test]
fn a_job_the_workers_left_out_is_not_missing_from_the_report() {
    let full = full_board();
    let one = on(&full, &OneWorker);
    for by in [1, 2, 3] {
        assert!(on(&full, &LastFirst::new(Some(by))) == one, "each {by}th");
    }
}

/// `board` as the report a client reads, with its waivers applied.
fn as_read(board: &PcbBoard, workers: &dyn Workers) -> CheckReport {
    check_report(
        &on(board, workers),
        board,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    )
}

/// Every third finding waived, and every sixth by a waiver whose objects
/// changed since: the same are hidden, and the same lapse, on any workers.
#[test]
fn waivers_hide_and_lapse_the_same_findings_with_any_number_of_workers() {
    let mut full = full_board();
    let found = on(&full, &OneWorker).violations;
    let waivers = (found.iter().step_by(3).enumerate()).map(|(n, v)| DrcWaiver {
        key: waiver_key(v),
        rule: rule_id(v).into(),
        note: format!("accepted {n}"),
        fingerprint: match n % 2 {
            0 => fingerprint(v, &full),
            _ => "of the objects before they changed".into(),
        },
        author: String::new(),
    });
    let waivers: Vec<DrcWaiver> = waivers.collect();
    full.options.drc_waivers = waivers;

    let one = as_read(&full, &OneWorker);
    assert!(!one.findings.is_empty(), "some are not waived");
    assert!(!one.waived.is_empty(), "some are hidden");
    assert!(!one.lapsed.is_empty(), "some waivers lapsed");
    for workers in [2, 4, 8] {
        assert!(as_read(&full, &Threads(workers)) == one, "{workers}");
    }
    let last_first = LastFirst::new(None);
    assert!(as_read(&full, &last_first) == one, "the last job first");
}

/// The check of an edit, started from the one before it, on several workers.
#[test]
fn an_edits_check_is_the_same_with_any_number_of_workers() {
    let rules = DrcRules::new(RULE);
    let models = BodyModels::new();
    let mut numbers = Numbers(2);
    let mut before = full_board();
    let mut parts = run_after(None, &before, &rules, &models, &OneWorker)
        .expect("a check")
        .parts;
    for step in 0..6 {
        let after = edit(&before, &mut numbers, step);
        let check = |workers: &dyn Workers| {
            let earlier = Earlier {
                board: &before,
                rules: &rules,
                parts: &parts,
            };
            run_after(Some(earlier), &after, &rules, &models, workers).expect("a check")
        };
        let one = check(&OneWorker);
        for workers in [2, 8] {
            let many = check(&Threads(workers));
            assert!(many.report == one.report, "step {step}, {workers} workers");
            assert_eq!(many.scope, one.scope, "step {step}");
        }
        assert!(one.report == on(&after, &OneWorker), "step {step} in full");
        let next = one.parts;
        (before, parts) = (after, next);
    }
}

/// Two pads joined by a track: taken away, the check of the edit says the
/// pads are no longer connected, and put back, that they are.
#[test]
fn taking_a_bridge_away_leaves_its_pads_unconnected() {
    let part = |n: u128, x: f64| {
        let pads = vec![pad(10 * n, (0.0, 0.0), 1, PadType::Smd, TOP)];
        let mut part = footprint(n, pads);
        part.position = Point::new(x, 0.0);
        part
    };
    let bridge = track(1, (0.0, 0.0), (10.0, 0.0), 1, TOP);
    let joined = board(vec![part(1, 0.0), part(2, 10.0)], vec![bridge], vec![]);
    let mut open = joined.clone();
    open.segments.clear();

    let (rules, models) = (DrcRules::new(RULE), BodyModels::new());
    for (before, after, missing) in [(&joined, &open, 1), (&open, &joined, 0)] {
        let parts = (run_after(None, before, &rules, &models, &OneWorker))
            .expect("a check")
            .parts;
        let earlier = Earlier {
            board: before,
            rules: &rules,
            parts: &parts,
        };
        let checked =
            run_after(Some(earlier), after, &rules, &models, &OneWorker).expect("a check");
        assert_eq!(checked.scope, CheckScope::Local);
        assert_eq!(checked.report.count(ViolationKind::Unconnected), missing);
    }
}
