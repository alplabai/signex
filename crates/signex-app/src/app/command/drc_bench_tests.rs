//! Design rule check bench (#4300), run by hand, never in CI: on one board
//! file, a check of the whole board, the answers to a seeded list of edits
//! that reach copper, and two edit checks started at the same time on the
//! check workers. Prints one table and one `DRC-BENCH-JSON` line; asserts no
//! time. Method and the proposed budgets: `docs/architecture/pcb-drc.md`,
//! "Bench".
//!
//! ```text
//! bash scripts/bench_drc.sh <board.snxpcb> [out-file]
//! ```
//!
//! `SIGNEX_DRC_BENCH_BOARD` is the board, `SIGNEX_DRC_BENCH_RUNS` the whole
//! board checks (default 10), `SIGNEX_DRC_BENCH_EDITS` the edits (default
//! 60), `SIGNEX_DRC_BENCH_SEED` their seed (default `0x4300`).
//! `SIGNEX_DRC_WORKERS` sets the workers, as for every check.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use signex_drc::{BodyModels, DrcRules, Earlier, Known};
use signex_drc_dsl::hermetic::check_report_after;
use signex_types::pcb::{PcbBoard, Point};

use super::drc_answer_tests::{board, open, track};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::io_ports::cores;
use crate::keymap::AppCommandId;

/// What one run of the bench does.
struct BenchPlan {
    runs: usize,
    edits: usize,
    seed: u64,
}

/// A small fixed generator, so the same seed gives the same edits.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// A number in `-1.0..1.0`.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

fn ms(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

/// The median and the least of `times`, in ms; zeros for none.
fn median_min(times: &mut [Duration]) -> (f64, f64) {
    if times.is_empty() {
        return (0.0, 0.0);
    }
    times.sort_unstable();
    let mid = times.len() / 2;
    let median = match times.len() % 2 {
        0 => (times[mid - 1] + times[mid]) / 2,
        _ => times[mid],
    };
    (ms(median), ms(times[0]))
}

/// The edit number `n`: a footprint with a netted pad moved by up to 1 mm,
/// or a via of a net on the board; `None` when the board has neither.
fn edit_operands(
    board: &PcbBoard,
    path: &Path,
    n: usize,
    seeded: &mut Seeded,
) -> Option<(&'static str, Vec<String>)> {
    let parts: Vec<_> = (board.footprints.iter())
        .filter(|f| {
            f.pads
                .iter()
                .any(|pad| pad.net.as_ref().is_some_and(|net| net.number != 0))
        })
        .collect();
    let nets: Vec<_> = (board.nets.iter()).filter(|net| net.number != 0).collect();
    let document = format!("document={}", path.display());
    let origin = board.options.origin;
    let part = (!parts.is_empty()).then(|| parts[seeded.below(parts.len())]);
    if n.is_multiple_of(2) || nets.is_empty() {
        let part = part?;
        let to = Point::new(
            part.position.x + seeded.unit(),
            part.position.y + seeded.unit(),
        );
        let at = origin.to_user(to);
        let operands = vec![
            document,
            format!("id={}", part.uuid),
            format!("at={},{}", at.x, at.y),
        ];
        return Some(("set_footprint_position", operands));
    }
    let near = part.map_or(Point::new(0.0, 0.0), |part| part.position);
    let at = origin.to_user(Point::new(
        near.x + 2.0 * seeded.unit(),
        near.y + 2.0 * seeded.unit(),
    ));
    let net = &nets[seeded.below(nets.len())].name;
    let operands = vec![
        document,
        format!("at={},{}", at.x, at.y),
        format!("net={net}"),
    ];
    Some(("place_board_via", operands))
}

/// Whether `answer` waited for a check: a via's, or a move that dragged
/// copper.
fn was_checked(answer: &Value) -> bool {
    answer.get("drc_summary").is_some() || answer.get("dragged").is_some()
}

/// The check of `board` at `path` with `rules`, from `earlier` when given,
/// on the app's check workers.
fn check(path: &Path, rules: &DrcRules, board: &PcbBoard, earlier: Option<Earlier<'_>>) {
    let known = Known {
        earlier,
        drawn: None,
    };
    let en_us = signex_i18n::I18n::en_us();
    let name = path.display().to_string();
    check_report_after(known, board, rules, &name, &*en_us, cores::checks()).expect("a check");
}

/// Two edit checks of `after`, each started from the check of `base`: how
/// long each takes alone, and from a common start when both run at once.
fn at_once(path: &Path, rules: &DrcRules, base: &PcbBoard, after: &[PcbBoard]) -> Vec<Value> {
    let workers = cores::checks();
    let base_checked = signex_drc::run_after(None, base, rules, &BodyModels::new(), workers)
        .expect("the board before");
    let earlier = || {
        Some(Earlier {
            board: base,
            rules,
            parts: &base_checked.parts,
        })
    };
    let alone: Vec<Duration> = (after.iter())
        .map(|board| {
            let started = Instant::now();
            check(path, rules, board, earlier());
            started.elapsed()
        })
        .collect();
    let gate = std::sync::Barrier::new(after.len());
    let together: Vec<Duration> = std::thread::scope(|scope| {
        let runs: Vec<_> = (after.iter())
            .map(|board| {
                let (gate, earlier) = (&gate, earlier());
                scope.spawn(move || {
                    gate.wait();
                    let started = Instant::now();
                    check(path, rules, board, earlier);
                    started.elapsed()
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("a check"))
            .collect()
    });
    (alone.iter().zip(&together).enumerate())
        .map(|(n, (alone, together))| {
            json!({"check": n + 1, "alone_ms": ms(*alone), "together_ms": ms(*together)})
        })
        .collect()
}

/// The bench on the board file at `file`: the table's lines and the JSON.
fn bench(file: &Path, plan: &BenchPlan) -> (Vec<String>, Value) {
    let text = std::fs::read_to_string(file).expect("the board file");
    let parsed = signex_types::format::SnxPcb::parse(&text)
        .expect("a board")
        .board;
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = open(dir.path(), serde_json::to_value(&parsed).expect("a board"));
    let base = app.document_state.pcb_board(&path).expect("open").clone();
    let (rules, _) = app
        .board_design_rules(&path, &base)
        .expect("the board's rules");

    let mut full: Vec<Duration> = (0..plan.runs)
        .map(|_| {
            let started = Instant::now();
            check(&path, &rules, &base, None);
            started.elapsed()
        })
        .collect();
    let (mut edit_times, skipped, after) = edit_answers(&mut app, &path, plan);
    let concurrent = at_once(&path, &rules, &base, &after);

    let name = file
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let (nproc, workers) = (cores::machine(), cores::checks().helpers() + 1);
    let (full_median, full_min) = median_min(&mut full);
    let (edit_median, edit_min) = median_min(&mut edit_times);
    let mut table = vec![
        format!(
            "DRC-BENCH board={name} nproc={nproc} workers={workers} seed={:#x}",
            plan.seed
        ),
        format!(
            "{:<14} {:>6} {:>10} {:>10}",
            "measure", "runs", "median_ms", "min_ms"
        ),
        format!(
            "{:<14} {:>6} {:>10} {:>10}",
            "full_check",
            full.len(),
            full_median,
            full_min
        ),
        format!(
            "{:<14} {:>6} {:>10} {:>10}",
            "edit_answer",
            edit_times.len(),
            edit_median,
            edit_min
        ),
    ];
    for run in &concurrent {
        let label = format!("at_once_{}", run["check"]);
        let (alone, together) = (&run["alone_ms"], &run["together_ms"]);
        table.push(format!(
            "{label:<14} {:>6} alone_ms={alone} together_ms={together}",
            1
        ));
    }
    let json = json!({
        "board": name, "nproc": nproc, "workers": workers, "seed": plan.seed,
        "full_check": {"runs": full.len(), "median_ms": full_median, "min_ms": full_min},
        "edit_answer": {
            "edits": edit_times.len(), "skipped": skipped,
            "median_ms": edit_median, "min_ms": edit_min
        },
        "at_once": concurrent,
    });
    (table, json)
}

/// The answers to `plan.edits` seeded edits that wait for a check, each
/// undone after it, timed from the command to its answer; how many tries
/// were not such an edit; the boards the first two left.
fn edit_answers(
    app: &mut Signex,
    path: &Path,
    plan: &BenchPlan,
) -> (Vec<Duration>, usize, Vec<PcbBoard>) {
    let mut seeded = Seeded(plan.seed);
    let (mut times, mut skipped, mut after) = (Vec::new(), 0, Vec::new());
    for n in 0..plan.edits.saturating_mul(10) {
        if times.len() == plan.edits {
            break;
        }
        let board = app.document_state.pcb_board(path).expect("open").clone();
        let Some((id, operands)) = edit_operands(&board, path, n, &mut seeded) else {
            break;
        };
        let started = Instant::now();
        let answer = answered_or_refused(app, id, &operands);
        let took = started.elapsed();
        match answer {
            Some(answer) if was_checked(&answer) => {
                times.push(took);
                if after.len() < 2 {
                    after.push(app.document_state.pcb_board(path).expect("open").clone());
                }
            }
            _ => skipped += 1,
        }
        if app.document_state.pcb_board(path) != Some(&board) {
            app.document_state.undo_board(path).expect("undoes");
        }
    }
    (times, skipped, after)
}

/// The answer of `id`, through to its check, or `None` when it was refused.
fn answered_or_refused(app: &mut Signex, id: &str, operands: &[String]) -> Option<Value> {
    let command = AppCommandId::new(id).expect("a catalog id");
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).ok()?;
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => Some(answer),
        _ => None,
    }
}

fn env_number(name: &str, default: u64) -> u64 {
    let read = std::env::var(name).ok().filter(|text| !text.is_empty());
    read.and_then(|text| match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    })
    .unwrap_or(default)
}

#[test]
#[ignore = "a bench run by hand: bash scripts/bench_drc.sh <board.snxpcb>"]
fn drc_bench() {
    let Some(file) = std::env::var_os("SIGNEX_DRC_BENCH_BOARD").filter(|f| !f.is_empty()) else {
        println!("DRC-BENCH skipped: set SIGNEX_DRC_BENCH_BOARD to a .snxpcb file");
        return;
    };
    let plan = BenchPlan {
        runs: env_number("SIGNEX_DRC_BENCH_RUNS", 10) as usize,
        edits: env_number("SIGNEX_DRC_BENCH_EDITS", 60) as usize,
        seed: env_number("SIGNEX_DRC_BENCH_SEED", 0x4300),
    };
    let (table, json) = bench(Path::new(&file), &plan);
    for line in table {
        println!("{line}");
    }
    println!("DRC-BENCH-JSON {json}");
}

/// The bench's own path, once, on a small board: every measure is there.
#[test]
fn the_bench_runs_once_on_a_small_board() {
    let dir = tempfile::tempdir().expect("a folder");
    let small = board(vec![
        track(10, (0.0, 0.0), (10.0, 0.0), 1),
        track(11, (5.0, -3.0), (5.0, 3.0), 2),
    ]);
    let small: PcbBoard = serde_json::from_value(small).expect("a board");
    let file = dir.path().join("small.snxpcb");
    let text = signex_types::format::SnxPcb::new(small)
        .write_string()
        .expect("encodes");
    std::fs::write(&file, text).expect("written");
    let plan = BenchPlan {
        runs: 1,
        edits: 2,
        seed: 0x4300,
    };

    let (table, json) = bench(&file, &plan);
    assert!(table[0].starts_with("DRC-BENCH board=small"), "{table:?}");
    assert_eq!(json["board"], "small");
    assert_eq!(json["full_check"]["runs"], 1);
    let edits = json["edit_answer"]["edits"].as_u64().expect("a count");
    assert!(edits >= 1, "{json}");
    assert!(
        json["at_once"]
            .as_array()
            .is_some_and(|runs| !runs.is_empty()),
        "{json}"
    );
    let line = format!("DRC-BENCH-JSON {json}");
    let read: Value =
        serde_json::from_str(line.trim_start_matches("DRC-BENCH-JSON ")).expect("JSON");
    assert_eq!(read, json);
}
