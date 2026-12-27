//! The time of one check a route or drag answer makes (#4114): one
//! `hermetic::check_report_in_memory` run on the board `SIGNEX_TIMING_BOARD`
//! names (a `.snxpcb` with its `.snxprj` beside it), with the board's own
//! rules compiled as a hermetic run compiles them (the project's stored
//! rules, else the built-in defaults, and its net classes). Ignored: run it
//! in release, by hand. The board is named from outside, so this crate
//! reads no third-party test data (docs/LICENSING.md, "Third-party test
//! data"); with the variable unset the test says so and returns.
//!
//! It prints `ANSWER_DRC_ONE_RUN_MS`, the mean of `RUNS` timed runs. A Git
//! LFS pointer is skipped with a message.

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
fn answer_drc_one_run_on_a_named_board() {
    let Some(named) = std::env::var_os("SIGNEX_TIMING_BOARD") else {
        eprintln!("skipped: set SIGNEX_TIMING_BOARD to a .snxpcb with its .snxprj beside it");
        return;
    };
    let board_path = Path::new(&named).to_path_buf();
    let text = std::fs::read_to_string(&board_path).expect("read the board");
    if text.starts_with(LFS_POINTER) {
        eprintln!(
            "{}: skipped, a Git LFS pointer; run `git lfs pull`",
            board_path.display()
        );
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
        let report = check_report_in_memory(&board, &rules, &name, &*en_us, &signex_drc::OneWorker);
        assert!(report.is_ok(), "{:?}", report.err());
    }
    let one_ms = started.elapsed().as_secs_f64() * 1000.0 / f64::from(RUNS);
    println!(
        "board: {} footprints, {} tracks",
        board.footprints.len(),
        board.segments.len()
    );
    println!("ANSWER_DRC_ONE_RUN_MS={one_ms:.0}");
}
