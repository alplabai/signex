//! How long the silk-to-pad check takes on two routing corpus boards whose
//! silkscreen carries large filled logos, with and without their fills
//! (review of #4369). A probe for a release run, `#[ignore]`d: it prints
//! the times and asserts nothing.

use std::path::Path;
use std::time::{Duration, Instant};

use signex_drc::{DrcRules, ViolationKind, run as run_drc};
use signex_types::format::SnxPcb;

fn rev4369_time(name: &str, filled: bool) -> Option<Duration> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/routing-corpus")
        .join(name);
    let mut board = SnxPcb::parse(&std::fs::read_to_string(path).expect("corpus"))
        .expect("parses")
        .board;
    if !filled {
        // Trunk does not measure a polygon drawn on the board.
        board.graphics.retain(|g| !g.layer.contains("Silk"));
        for g in board.footprints.iter_mut().flat_map(|f| &mut f.graphics) {
            if g.layer.contains("Silk") {
                g.fill = Default::default();
            }
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rule = signex_drc::UserRule {
            name: "silk".into(),
            severity: signex_types::violation::Severity::Warning,
            message: None,
            nets: signex_drc::NetScope::Board,
            layers: None,
            pair: None,
            limits: vec![signex_drc::Limit::MinSilkToPad(150_000)],
        };
        let rules = DrcRules::new(200_000).with_user_rules(&board, &[], vec![rule]);
        let started = Instant::now();
        let report = run_drc(&board, &rules);
        println!("silk to pad: {}", report.count(ViolationKind::SilkToPad));
        let _ = tx.send(started.elapsed());
    });
    rx.recv_timeout(Duration::from_secs(180)).ok()
}

#[test]
#[ignore]
fn rev4369_logo_time() {
    for name in [
        "ligra-back.snxpcb",
        "open64.snxpcb",
        "riscv-fpga-badge.snxpcb",
    ] {
        for filled in [false, true] {
            println!(
                "{name} filled={filled}: {:?} (None = over 180 s)",
                rev4369_time(name, filled)
            );
        }
    }
}
