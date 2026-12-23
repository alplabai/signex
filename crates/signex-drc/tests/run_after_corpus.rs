//! #4139 on real boards: after each of a run of edits, the check started
//! from the check before it is the report a check in full gives. Per PR one
//! small board; the `#[ignore]`d test takes every routing corpus board and
//! is run in release.

use std::path::{Path, PathBuf};

use signex_drc::{
    BodyModels, CheckScope, Drawn, DrcRules, Earlier, Known, OneWorker, run_after, run_known,
    run_on,
};
use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

/// How far an edit moves an item: enough to reach its neighbours.
const STEP_MM: f64 = 0.3;

/// The track the edits add and take back.
const ADDED: Uuid = Uuid::from_u128(4139);

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/routing-corpus")
}

fn board_of(path: &Path) -> PcbBoard {
    let text = std::fs::read_to_string(path).expect("the board file");
    SnxPcb::parse(&text).expect("the board parses").board
}

type Edit = (&'static str, fn(&mut PcbBoard));

/// The edits the app's commands make, on items from the middle of each list.
const EDITS: [Edit; 6] = [
    ("a track moves", |board| {
        let middle = board.segments.len() / 2;
        if let Some(track) = board.segments.get_mut(middle) {
            track.start.x += STEP_MM;
            track.end.x += STEP_MM;
        }
    }),
    ("a track of another net is added beside one", |board| {
        let Some(mut track) = board.segments.get(board.segments.len() / 3).cloned() else {
            return;
        };
        let mut nets = board.segments.iter().map(|other| other.net);
        track.net = nets.find(|&net| net != track.net).unwrap_or(track.net);
        track.uuid = ADDED;
        track.start.y += STEP_MM;
        track.end.y += STEP_MM;
        board.segments.push(track);
    }),
    ("a via moves", |board| {
        let middle = board.vias.len() / 2;
        if let Some(via) = board.vias.get_mut(middle) {
            via.position.y += STEP_MM;
        }
    }),
    // Not one with a cutout: every pour reads it, so its check runs in full.
    ("a part moves", |board| {
        let middle = board.footprints.len() / 2;
        let mut parts = board.footprints.iter_mut().skip(middle);
        if let Some(part) = parts.find(|part| part.cutouts.is_empty()) {
            part.position.x += STEP_MM;
        }
    }),
    ("a track is deleted", |board| {
        if !board.segments.is_empty() {
            board.segments.remove(board.segments.len() / 4);
        }
    }),
    ("the added track is taken back", |board| {
        board.segments.retain(|track| track.uuid != ADDED);
    }),
];

/// Checks `board` after each of [`EDITS`], and says how many of the checks
/// started from the one before.
fn local_checks(name: &str, mut before: PcbBoard) -> usize {
    let models = BodyModels::new();
    let rules = DrcRules::for_board(&before, &[]).expect("rules");
    let check = |earlier: Option<Earlier<'_>>, board: &PcbBoard| {
        run_after(earlier, board, &rules, &models, &OneWorker).expect("every pour part ran")
    };
    let mut parts = check(None, &before).parts;
    let mut local = 0;
    for (edit, apply) in EDITS {
        let mut after = before.clone();
        apply(&mut after);
        let earlier = Earlier {
            board: &before,
            rules: &rules,
            parts: &parts,
        };
        let checked = check(Some(earlier), &after);
        let full = run_on(&after, &rules, &models, &OneWorker).expect("every pour part ran");
        assert!(checked.report == full, "{name}: {edit}");
        let view = pcb_geom::fills_and_rats(&after, None);
        let known = Known {
            earlier: Some(earlier),
            drawn: Some(Drawn {
                fills: &view.fills,
                lines: &view.lines,
            }),
        };
        let from_view = run_known(known, &after, &rules, &models, &OneWorker).expect("a check");
        assert!(from_view.report == full, "{name}: {edit}, the view's fills");
        assert_eq!(from_view.scope, checked.scope, "{name}: {edit}");
        local += usize::from(checked.scope == CheckScope::Local);
        (before, parts) = (after, checked.parts);
    }
    local
}

#[test]
fn edits_of_a_real_board_are_checked_as_in_full() {
    let board = board_of(&corpus().join("microwave-probe.snxpcb"));
    assert!(!board.zones.is_empty(), "a board with pours");
    assert_eq!(local_checks("microwave-probe", board), EDITS.len());
}

#[test]
#[ignore = "every routing corpus board: run in release"]
fn edits_of_every_routing_corpus_board_are_checked_as_in_full() {
    let files = std::fs::read_dir(corpus()).expect("the corpus");
    let mut boards: Vec<PathBuf> = files
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "snxpcb"))
        .collect();
    boards.sort();
    assert!(!boards.is_empty(), "the corpus is there");
    for path in boards {
        let name = path.file_stem().expect("a name").to_string_lossy();
        let local = local_checks(&name, board_of(&path));
        println!("{name}: {local} of {} checks were local", EDITS.len());
    }
}
