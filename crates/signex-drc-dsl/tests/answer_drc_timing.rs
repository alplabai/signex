//! The time of one check a route or drag answer makes (#4114): one
//! `hermetic::check_report_in_memory` run on the largest routing-corpus
//! board (`testdata/routing-corpus/riscv-fpga-badge.snxpcb`), with the
//! board's own rules compiled as a hermetic run compiles them (the
//! project's stored rules, else the built-in defaults, and its net classes).
//! Ignored: run it in release, by hand.
//!
//! It prints `ANSWER_DRC_ONE_RUN_MS`, the mean of `RUNS` timed runs, and
//! `ANSWER_DRC_PER_ITEM_2X50_MS`, what the per-item path the answers used
//! to take would cost for 50 edits of 2 runs each: that mean times 100,
//! not 100 runs made. The board is a Git LFS object: an unfetched pointer
//! is skipped with a message.

use std::path::Path;
use std::time::Instant;

use signex_drc_dsl::hermetic::{Layers, check_report_in_memory, compile_rules, drc_layers};
use signex_types::format::SnxPcb;
use signex_types::project::{DrcRuleSet, files_on_disk, parse_project_bytes};

/// How many runs the mean is taken over.
const RUNS: u32 = 3;

/// The first line of a Git LFS pointer.
const LFS_POINTER: &str = "version https://git-lfs.github.com/spec/v1";

#[test]
#[ignore = "a timing: run in release with --ignored --nocapture"]
fn answer_drc_one_run_on_the_largest_corpus_board() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/routing-corpus");
    let board_path = root.join("riscv-fpga-badge.snxpcb");
    let text = std::fs::read_to_string(&board_path).expect("read the board");
    if text.starts_with(LFS_POINTER) {
        eprintln!("riscv-fpga-badge: skipped, a Git LFS pointer; run `git lfs pull`");
        return;
    }
    let board = SnxPcb::parse(&text).expect("parse the board").board;
    let project_path = board_path.with_extension("snxprj");
    let bytes = std::fs::read(&project_path).expect("read the project");
    let project = parse_project_bytes(&project_path, &bytes, files_on_disk(&project_path))
        .expect("parse the project");
    let machine = DrcRuleSet::default();
    let (profile, stored) = drc_layers(project.rules.as_ref(), &machine);
    let layers = Layers {
        profile: profile.cloned(),
        project: stored.cloned(),
    };
    let rules = compile_rules(&board, &project.net_classes, &layers).expect("rules");
    let en_us = signex_i18n::I18n::en_us();
    let name = board_path.display().to_string();

    let started = Instant::now();
    for _ in 0..RUNS {
        let report = check_report_in_memory(&board, &rules, &name, &*en_us);
        assert!(report.is_ok(), "{:?}", report.err());
    }
    let one_ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(RUNS);
    println!(
        "board: {} footprints, {} tracks",
        board.footprints.len(),
        board.segments.len()
    );
    println!("ANSWER_DRC_ONE_RUN_MS={one_ms:.0}");
    println!(
        "ANSWER_DRC_PER_ITEM_2X50_MS={:.0} (the mean of {RUNS} runs x 100, not run 100 times)",
        one_ms * 100.0
    );
}
