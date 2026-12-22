//! #4165: a fix is verified only by a check of its trial board that left
//! nothing unchecked. A through via whose inner-layer size does not convert
//! is listed as skipped (#3764): no check measures its copper, though its
//! top copper is plain to see.

use pcb_geom::ItemRef;
use serde_json::{Value, json};
use signex_drc::ViolationKind;
use signex_types::pcb::{LayerSizes, PcbBoard};
use uuid::Uuid;

use super::tests::{
    assert_clean_fix, assert_left, board, fix, fix_every, part, rules, smd_pad, track, via,
};
use super::*;

/// `board`'s first via with an inner-layer size that does not convert.
fn unreadable_via(mut board: PcbBoard) -> PcbBoard {
    board.vias[0].layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 0.6,
        middle: f64::NAN,
        bottom: 0.6,
    });
    board
}

/// A (net A) 0.1 mm from B (net B) under the 0.2 mm clearance, and a net C
/// via 0.225 mm below A: clear of A as it is, too near once A moves down.
fn a_between_b_and_a_via() -> PcbBoard {
    board(json!({
        "segments": [
            track(11, (0.0, 0.0), (10.0, 0.0), 1),
            track(12, (0.0, 0.35), (10.0, 0.35), 2),
        ],
        "vias": [via(31, (5.0, -0.65), 3)],
    }))
}

/// Case 1 of #4165: moving A down makes a clearance finding with the via,
/// and a check that cannot read the via does not see it. The fix is left,
/// not taken as making nothing new.
#[test]
fn a_fix_whose_check_cannot_read_a_via_it_moves_toward_is_not_made() {
    let read = a_between_b_and_a_via();
    let rules = rules(&read, Vec::new());
    // The move A's fix makes, 0.101 mm down, is 0.124 mm from the via.
    let mut moved = read.clone();
    let a = &mut moved.segments[0];
    (a.start.y, a.end.y) = (-0.101, -0.101);
    let near_via = |v: &signex_drc::Violation| {
        v.kind == ViolationKind::Clearance
            && v.items.contains(&ItemRef::Track(Uuid::from_u128(11)))
            && v.items.contains(&ItemRef::Via(Uuid::from_u128(31)))
    };
    let found = signex_drc::run(&moved, &rules);
    assert!(found.violations.iter().any(near_via), "{found:?}");

    let before = unreadable_via(read);
    let baseline = signex_drc::run(&before, &rules);
    assert_eq!(baseline.skipped.len(), 1, "the via is not checked");
    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_left(&before, &run, ViolationKind::Clearance, "not_verified");
    let why = run.left[0].reason.message(&en_us);
    assert!(why.contains("could not be verified"), "{why}");
}

/// A note in en-US, as an answer says it.
fn en_us(note: &Translatable) -> String {
    signex_i18n::RenderTranslatable::render_en_us(note)
}

/// The ruling on #4165: the refusal names what the check left unchecked,
/// in the check's own words (the note Run DRC and `check_drc` say), the
/// first of them and how many more.
#[test]
fn a_refusal_names_the_part_the_check_left_unchecked_and_counts_the_rest() {
    let mut before = unreadable_via(a_between_b_and_a_via());
    let rules = rules(&before, Vec::new());
    let notes = signex_drc::findings::unchecked_notes(&signex_drc::run(&before, &rules));
    let named = en_us(&notes[0]);
    assert!(named.contains(&Uuid::from_u128(31).to_string()), "{named}");
    let run = fix_every(&before, &rules, FixRule::Clearance);
    let why = run.left[0].reason.message(&en_us);
    assert!(why.contains(&named), "{why}");
    assert!(!why.contains("more)"), "{why}");

    // A second via of no net, far off, that does not convert either.
    let mut far = before.vias[0].clone();
    far.uuid = Uuid::from_u128(32);
    far.net = 0;
    far.position.y = -5.0;
    before.vias.push(far);
    let run = fix_every(&before, &rules, FixRule::Clearance);
    let why = run.left[0].reason.message(&en_us);
    assert!(why.contains(&named), "{why}");
    assert!(why.ends_with(" (and 1 more)"), "{why}");
}

/// The ruling on #4165: a gap in the rules (rule text not applied, the
/// clearance taken from the default) is the same for every trial; the fix
/// is made as on a complete check.
#[test]
fn a_gap_in_the_rules_alone_does_not_leave_a_fix_unverified() {
    let before = board(json!({"segments": [
        track(11, (0.0, 0.0), (10.0, 0.0), 1),
        track(12, (0.0, 0.35), (10.0, 0.35), 2),
    ]}));
    let mut rules = rules(&before, Vec::new());
    rules.texts_not_applied = 1;
    rules.from_default = true;
    let incomplete = signex_drc::findings::rule_notes(&rules)
        .into_iter()
        .filter(|(level, _)| *level == signex_drc::findings::NoteLevel::Incomplete)
        .count();
    assert!(incomplete >= 2, "both are gaps of the rules: {incomplete}");
    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_clean_fix(&before, &rules, &run);
}

/// The ruling on #4165: a part whose 3D model was not read is judged on its
/// stored height (the caller says so in `remaining`); the fix is made.
#[test]
fn a_part_judged_on_its_stored_height_does_not_leave_a_fix_unverified() {
    let mut before = board(json!({
        "segments": [
            track(11, (-3.0, 0.0), (10.0, 0.0), 1),
            track(12, (0.0, 0.35), (10.0, 0.35), 2),
        ],
        "footprints": [part(31, (-3.0, 0.0), smd_pad(32))],
    }));
    before.footprints[0].library_ref = Some(signex_types::part::FootprintSourceRef {
        library: Uuid::from_u128(7),
        footprint: Uuid::from_u128(8),
        version: "1".into(),
    });
    before.footprints[0].component.height_mm = 1.0;
    let rules = rules(
        &before,
        vec![signex_drc::Limit::MinBodyClearance(1_000_000)],
    );
    assert!(rules.measures_bodies());
    // No model given: U31 is judged on its stored height.
    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_clean_fix(&before, &rules, &run);
}

/// The control: with the via read, the check is complete and the fix is
/// judged as before. A's move makes a finding with the via, so B moves.
#[test]
fn the_same_fix_with_the_via_read_moves_the_other_track() {
    let before = a_between_b_and_a_via();
    let rules = rules(&before, Vec::new());
    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_clean_fix(&before, &rules, &run);
    assert_eq!(run.fixed[0].changed, [Uuid::from_u128(12).to_string()]);
    assert_eq!(run.board.segments[0].start.y, 0.0, "A stays");
}

/// Where A lies: 0.05 mm inside the 1 km from the origin the geometry
/// holds, so A's fix, 0.101 mm down, takes it past that.
const NEAR_THE_LIMIT: f64 = -999_999.95;

/// A (net A) 0.1 mm below B (net B), under the 0.2 mm clearance, at
/// [`NEAR_THE_LIMIT`], and `vias`. The board's own check reads A and B.
fn a_near_the_geometry_limit(vias: Value) -> PcbBoard {
    let (a, b) = (NEAR_THE_LIMIT, NEAR_THE_LIMIT + 0.35);
    board(json!({
        "segments": [
            track(11, (0.0, a), (10.0, a), 1),
            track(12, (0.0, b), (10.0, b), 2),
        ],
        "vias": vias,
    }))
}

/// The ruling on #4165 (2026-12-22, batch 16): a gap the way made itself
/// leaves that way unverified and the next way is tried. A's move takes it
/// beyond what the check reads; B's move is checked whole and kept.
#[test]
fn a_way_whose_trial_cannot_read_what_it_moved_gives_way_to_the_next() {
    let before = a_near_the_geometry_limit(json!([]));
    let rules = rules(&before, Vec::new());
    let own = signex_drc::run(&before, &rules);
    assert!(signex_drc::findings::unchecked_notes(&own).is_empty());
    // A's way alone: its trial cannot read A.
    let mut moved = before.clone();
    let a = &mut moved.segments[0];
    (a.start.y, a.end.y) = (NEAR_THE_LIMIT - 0.101, NEAR_THE_LIMIT - 0.101);
    let notes = signex_drc::findings::unchecked_notes(&signex_drc::run(&moved, &rules));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(en_us(&notes[0]).contains(&Uuid::from_u128(11).to_string()));

    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_clean_fix(&before, &rules, &run);
    assert_eq!(run.fixed[0].changed, [Uuid::from_u128(12).to_string()]);
    assert_eq!(run.board.segments[0].start.y, NEAR_THE_LIMIT, "A stays");
}

/// The same ruling: A's trial has the board's own gap (a far via whose
/// inner size does not convert) and one it made, so B is tried; B's trial
/// has the board's own gap alone, which ends the fix as before. The
/// refusal names that gap, not A's.
#[test]
fn a_way_left_with_only_the_boards_own_gap_ends_the_fix() {
    let before = unreadable_via(a_near_the_geometry_limit(json!([via(
        31,
        (5.0, NEAR_THE_LIMIT + 5.0),
        0
    )])));
    let rules = rules(&before, Vec::new());
    let own = signex_drc::findings::unchecked_notes(&signex_drc::run(&before, &rules));
    assert_eq!(own.len(), 1, "{own:?}");
    let run = fix_every(&before, &rules, FixRule::Clearance);
    assert_left(&before, &run, ViolationKind::Clearance, "not_verified");
    assert_eq!(run.left[0].reason, LeftReason::NotVerified(own));
}

/// A gap is matched whole: the same note on another item is a new gap,
/// and each of the board's own gaps matches one gap of the trial.
#[test]
fn a_gap_on_another_item_is_a_new_gap() {
    let note = |n: u128| {
        let item = format!("via {}", Uuid::from_u128(n));
        signex_drc::notes::item_not_checked(&item, "via.middle is not a finite length")
    };
    assert!(gaps_made(&[note(31)], vec![note(31)]).is_empty());
    assert_eq!(gaps_made(&[note(31)], vec![note(32)]), [note(32)]);
    assert_eq!(gaps_made(&[note(31)], vec![note(31), note(31)]), [note(31)]);
    assert_eq!(
        gaps_made(&[note(31), note(32)], vec![note(33), note(32)]),
        [note(33)]
    );
}

/// One move of A would clear both findings (as in
/// `a_finding_cleared_by_an_earlier_fix_names_it`), but a via of no net far
/// off is not checked: no fix is verified, so none is made and nothing is
/// recorded as cleared alongside.
#[test]
fn a_check_that_left_an_item_unchecked_clears_nothing_alongside() {
    let before = unreadable_via(board(json!({
        "segments": [
            track(11, (0.0, 0.0), (10.0, 0.0), 1),
            track(12, (0.0, 0.35), (4.0, 0.35), 2),
            track(13, (6.0, 0.35), (10.0, 0.35), 3),
        ],
        "vias": [via(31, (5.0, -5.0), 0)],
    })));
    let rules = rules(&before, Vec::new());
    let run = fix(&before, &rules, FixScope::Every(None));
    assert!(run.fixed.is_empty(), "fixed: {:?}", run.fixed);
    let reasons: Vec<&str> = run.left.iter().map(|l| l.reason.code()).collect();
    assert_eq!(reasons, ["not_verified", "not_verified"], "{:?}", run.left);
    assert!(run.commands.is_empty());
    assert_eq!(super::tests::text(&run.board), super::tests::text(&before));
}
