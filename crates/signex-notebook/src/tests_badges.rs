//! Notebook badges (mockup row 197): one badge per part or net, the block
//! count, the colour of the worst status.

use crate::{
    AnnotationKind, BadgeTarget, BadgeTone, BlockMention, Status, Verdict, badge_of, badges, scan,
    worst_tone,
};

fn mention(kind: AnnotationKind, status: Option<Status>, verdict: Option<Verdict>) -> BlockMention {
    BlockMention {
        kind,
        id: None,
        title: String::new(),
        status,
        date: None,
        file: "design.snxnbk".into(),
        line: 1,
        failing: verdict == Some(Verdict::Fail),
        verdict,
        superseded: false,
        owner: None,
        result: None,
    }
}

#[test]
fn the_tone_is_the_worst_status_of_the_blocks() {
    use AnnotationKind::*;
    let note = mention(Note, None, None);
    let calc = mention(Calculation, Some(Status::Current), None);
    let passed = mention(Measurement, Some(Status::Done), Some(Verdict::Pass));
    let planned = mention(Measurement, Some(Status::Planned), None);
    let failed = mention(Measurement, Some(Status::Done), Some(Verdict::Fail));
    let open = mention(Issue, Some(Status::Open), None);
    let resolved = mention(Issue, Some(Status::Resolved), None);
    assert_eq!(worst_tone(&[note.clone(), calc.clone()]), BadgeTone::Notes);
    assert_eq!(worst_tone(&[note.clone(), passed.clone()]), BadgeTone::Pass);
    assert_eq!(
        worst_tone(&[passed.clone(), planned]),
        BadgeTone::Notes,
        "green only when every measurement passes"
    );
    assert_eq!(
        worst_tone(&[passed.clone(), open.clone()]),
        BadgeTone::OpenIssue
    );
    assert_eq!(worst_tone(&[open, failed]), BadgeTone::Failing);
    assert_eq!(worst_tone(&[resolved, passed]), BadgeTone::Pass);
    assert!(BadgeTone::Notes < BadgeTone::Pass);
    assert!(BadgeTone::OpenIssue < BadgeTone::Failing);
}

#[test]
fn a_block_puts_one_badge_on_each_part_and_net_it_names() {
    let (design, _) = scan(
        "#annotation(kind: \"issue\", status: \"open\", title: \"Warm\")[#component(\"U3\") and #pin(\"U3\", \"3\") on #net(\"VBUS\")]\n\
         #annotation(kind: \"measurement\", status: \"done\", title: \"Ripple\")[#component(\"C15\")]\n",
    );
    let (chapter, _) = scan("#annotation(kind: \"note\")[#component(\"C15\")]\n");
    let found = badges([
        ("design.snxnbk", design.as_slice()),
        ("chapters/power.snxnbk", chapter.as_slice()),
    ]);
    let targets: Vec<_> = found.iter().map(|b| b.target.clone()).collect();
    assert_eq!(
        targets,
        [
            BadgeTarget::Part("C15".into()),
            BadgeTarget::Part("U3".into()),
            BadgeTarget::Net("VBUS".into()),
        ]
    );
    let u3 = badge_of(&found, &BadgeTarget::Part("U3".into())).expect("U3");
    assert_eq!(u3.count(), 1, "a part named twice in one block counts once");
    assert_eq!(u3.tone, BadgeTone::OpenIssue);
    let c15 = badge_of(&found, &BadgeTarget::Part("C15".into())).expect("C15");
    assert_eq!(c15.count(), 2);
    assert_eq!(
        c15.tone,
        BadgeTone::Notes,
        "a measurement written with no reading is unchecked (#3089)"
    );
    assert_eq!(c15.blocks[0].title, "Ripple", "notebook order");
    assert_eq!(c15.blocks[1].file, "chapters/power.snxnbk");
    assert!(badges([("design.snxnbk", &[][..])]).is_empty());
}

#[test]
fn a_badge_reads_as_json_with_its_target_tone_and_blocks() {
    let (blocks, _) = scan(
        "#annotation(kind: \"measurement\", status: \"done\", date: \"2026-11-24\", title: \"Ripple\")[#component(\"C15\")]\n",
    );
    let found = badges([("design.snxnbk", blocks.as_slice())]);
    let json = serde_json::to_value(&found[0]).expect("json");
    assert_eq!(json["target"]["kind"], "part");
    assert_eq!(json["target"]["name"], "C15");
    assert_eq!(json["tone"], "notes", "no reading: unchecked (#3089)");
    assert_eq!(json["blocks"][0]["kind"], "measurement");
    assert_eq!(json["blocks"][0]["verdict"], serde_json::Value::Null);
    assert_eq!(json["blocks"][0]["superseded"], false);
    assert_eq!(json["blocks"][0]["status"], "done");
    assert_eq!(json["blocks"][0]["date"], "2026-11-24");
}

/// #3021: a measurement whose result fails its limits turns its badge red
/// (the 2026-11-25 badge row).
#[test]
fn a_failing_measurement_turns_its_badge_red() {
    let (blocks, problems) = scan(
        "#measurement(id: \"MEAS-001\", status: \"done\", target: net(\"VBUS\"), value: 4.5, nominal: 5.0, tolerance: 5%)\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    let found = badges([("design.snxnbk", blocks.as_slice())]);
    let vbus = badge_of(&found, &BadgeTarget::Net("VBUS".into())).expect("VBUS");
    assert!(vbus.blocks[0].failing);
    assert_eq!(vbus.tone, BadgeTone::Failing);
}

/// #3021: a decision copied into the generated report under its own id
/// counts once on the badge.
#[test]
fn a_block_copied_under_its_id_counts_once() {
    let text = "#decision(id: \"DEC-001\", title: [Use 4.7 µH], status: \"accepted\", target: component(\"R7\"))[x]\n";
    let (hand, _) = scan(text);
    let (copy, _) = scan(text);
    let found = badges([
        ("design.snxnbk", hand.as_slice()),
        ("generated/design-report.snxnbk", copy.as_slice()),
    ]);
    let r7 = badge_of(&found, &BadgeTarget::Part("R7".into())).expect("R7");
    assert_eq!(r7.blocks.len(), 1);
    assert_eq!(r7.blocks[0].file, "design.snxnbk");
}

/// The badge of `target` over one design file.
fn tone_of(text: &str, target: BadgeTarget) -> BadgeTone {
    let (blocks, problems) = scan(text);
    assert!(problems.is_empty(), "{problems:?}");
    let found = badges([("design.snxnbk", blocks.as_slice())]);
    badge_of(&found, &target).expect("a badge").tone
}

/// #3089: a measurement whose verdict is Pass turns its badge green
/// whatever its status (mockup row 197: green = all measurements pass).
#[test]
fn a_pass_verdict_is_green_whatever_the_status() {
    let c2 = || BadgeTarget::Part("C2".into());
    for status in ["status: \"planned\", ", "status: \"done\", ", ""] {
        let text = format!(
            "#measurement(id: \"MEAS-001\", {status}target: component(\"C2\"), value: 18, unit: \"mV\", limit: (max: 30))\n"
        );
        assert_eq!(tone_of(&text, c2()), BadgeTone::Pass, "{status}");
    }
    let (blocks, _) = scan(
        "#measurement(id: \"MEAS-001\", status: \"planned\", target: component(\"C2\"), value: 18, limit: (max: 30))\n",
    );
    let found = badges([("design.snxnbk", blocks.as_slice())]);
    let json = serde_json::to_value(&found[0]).expect("json");
    assert_eq!(json["tone"], "pass");
    assert_eq!(json["blocks"][0]["verdict"], "pass");
}

/// #3089: a Warn verdict and an unchecked measurement (no limit) keep the
/// badge blue, done or not.
#[test]
fn a_warn_or_unchecked_measurement_is_not_green() {
    let c2 = || BadgeTarget::Part("C2".into());
    let warn = "#measurement(id: \"MEAS-001\", status: \"done\", target: component(\"C2\"), value: 29.9, limit: (max: 30))\n";
    assert_eq!(tone_of(warn, c2()), BadgeTone::Notes);
    let unchecked =
        "#measurement(id: \"MEAS-001\", status: \"done\", target: component(\"C2\"), value: 18)\n";
    assert_eq!(tone_of(unchecked, c2()), BadgeTone::Notes);
}

/// #3089: green when every measurement passes, red as soon as one fails.
#[test]
fn every_measurement_passing_is_green_and_one_failing_is_red() {
    let vbus = || BadgeTarget::Net("VBUS".into());
    let pass = "#measurement(id: \"MEAS-001\", target: net(\"VBUS\"), value: 5.0, nominal: 5.0, tolerance: 5%)\n";
    let pass_too = "#measurement(id: \"MEAS-002\", target: net(\"VBUS\"), value: 5.05, nominal: 5.0, tolerance: 5%)\n";
    let fail = "#measurement(id: \"MEAS-003\", target: net(\"VBUS\"), value: 4.5, nominal: 5.0, tolerance: 5%)\n";
    assert_eq!(
        tone_of(&format!("{pass}{pass_too}"), vbus()),
        BadgeTone::Pass
    );
    assert_eq!(
        tone_of(&format!("{pass}{pass_too}{fail}"), vbus()),
        BadgeTone::Failing
    );
}

/// Q4 (a): a failing measurement a later one `supersedes:` no longer
/// counts for the colour; it stays listed on the badge.
#[test]
fn a_superseded_failing_measurement_leaves_the_colour() {
    let (design, _) = scan(
        "#measurement(id: \"MEAS-001\", target: net(\"VBUS\"), value: 4.5, nominal: 5.0, tolerance: 5%)\n",
    );
    let (chapter, problems) = scan(
        "#measurement(id: \"MEAS-002\", supersedes: \"MEAS-001\", target: net(\"VBUS\"), value: 5.0, nominal: 5.0, tolerance: 5%)\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    let found = badges([
        ("design.snxnbk", design.as_slice()),
        ("chapters/power.snxnbk", chapter.as_slice()),
    ]);
    let vbus = badge_of(&found, &BadgeTarget::Net("VBUS".into())).expect("VBUS");
    assert_eq!(vbus.count(), 2, "the superseded reading is still listed");
    assert!(vbus.blocks[0].failing && vbus.blocks[0].superseded);
    assert!(!vbus.blocks[1].superseded);
    assert_eq!(vbus.tone, BadgeTone::Pass);
    let alone = badges([("design.snxnbk", design.as_slice())]);
    assert_eq!(alone[0].tone, BadgeTone::Failing, "not superseded: red");
}

/// #3082: a second block under the same id that fails is not hidden by a
/// passing one read first: the badge counts one block and turns red.
#[test]
fn a_failing_copy_under_the_same_id_is_not_hidden_by_a_passing_one() {
    let passing = "#measurement(id: \"MEAS-001\", status: \"done\", target: net(\"VBUS\"), value: 5.0, nominal: 5.0, tolerance: 5%)\n";
    let failing = "#measurement(id: \"MEAS-001\", status: \"done\", target: net(\"VBUS\"), value: 4.5, nominal: 5.0, tolerance: 5%)\n";
    let (first, _) = scan(passing);
    let (second, _) = scan(failing);
    let found = badges([
        ("design.snxnbk", first.as_slice()),
        ("chapters/bench.snxnbk", second.as_slice()),
    ]);
    let vbus = badge_of(&found, &BadgeTarget::Net("VBUS".into())).expect("VBUS");
    assert_eq!(vbus.count(), 1, "one block under one id");
    assert_eq!(vbus.tone, BadgeTone::Failing);
    assert_eq!(vbus.blocks[0].file, "chapters/bench.snxnbk");
}

/// Decision 2026-12-01: a measurement is marked superseded before the
/// duplicate-id rule (#3082) runs, so a superseded failing copy is a Note
/// and never replaces the copy kept under its id. `supersedes:` names an
/// id, so the kept copy is superseded too; the superseding reading keeps
/// the badge green.
#[test]
fn a_superseded_failing_copy_does_not_replace_the_kept_one() {
    let passing = "#measurement(id: \"MEAS-001\", status: \"done\", target: net(\"VBUS\"), value: 5.0, nominal: 5.0, tolerance: 5%)\n";
    let failing = "#measurement(id: \"MEAS-001\", status: \"done\", target: net(\"VBUS\"), value: 4.5, nominal: 5.0, tolerance: 5%)\n";
    let newer = "#measurement(id: \"MEAS-002\", supersedes: \"MEAS-001\", target: net(\"VBUS\"), value: 5.0, nominal: 5.0, tolerance: 5%)\n";
    let (first, _) = scan(passing);
    let (second, _) = scan(failing);
    let (third, problems) = scan(newer);
    assert!(problems.is_empty(), "{problems:?}");
    let found = badges([
        ("design.snxnbk", first.as_slice()),
        ("chapters/bench.snxnbk", second.as_slice()),
        ("chapters/power.snxnbk", third.as_slice()),
    ]);
    let vbus = badge_of(&found, &BadgeTarget::Net("VBUS".into())).expect("VBUS");
    assert_eq!(vbus.count(), 2, "MEAS-001 once, MEAS-002 once");
    assert_eq!(vbus.blocks[0].file, "design.snxnbk", "the kept copy stays");
    assert!(!vbus.blocks[0].failing && vbus.blocks[0].superseded);
    assert_eq!(vbus.blocks[0].tone(), BadgeTone::Notes);
    assert_eq!(vbus.tone, BadgeTone::Pass);
}

/// One measurement of C2 under `id` with `reading` (a value and, for a
/// checked one, a limit).
fn c2_meas(id: &str, reading: &str) -> String {
    format!("#measurement(id: \"{id}\", target: component(\"C2\"), {reading})\n")
}

/// A measurement of C2 that supersedes `MEAS-001`.
fn c2_newer(reading: &str) -> String {
    format!(
        "#measurement(id: \"MEAS-002\", supersedes: \"MEAS-001\", target: component(\"C2\"), {reading})\n"
    )
}

const PASS: &str = "value: 18, limit: (max: 30)";
const WARN: &str = "value: 29.9, limit: (max: 30)";
const UNCHECKED: &str = "value: 18";
const FAIL: &str = "value: 45, limit: (max: 30)";

/// The C2 badge over `texts`, one notebook file each, in order.
fn c2_badge(texts: &[String]) -> crate::Badge {
    let scanned: Vec<_> = texts.iter().map(|text| scan(text).0).collect();
    let names = ["design.snxnbk", "chapters/a.snxnbk", "chapters/b.snxnbk"];
    let found = badges(
        names
            .into_iter()
            .zip(&scanned)
            .map(|(n, b)| (n, b.as_slice())),
    );
    badge_of(&found, &BadgeTarget::Part("C2".into()))
        .expect("C2")
        .clone()
}

/// Decision 2026-12-01: of two copies under one id, a Warn or unchecked
/// one outranks a passing one in either file order, so the badge stays
/// blue until every copy passes.
#[test]
fn a_warn_or_unchecked_copy_outranks_a_passing_one_in_either_order() {
    for (other, verdict) in [(WARN, Some(Verdict::Warn)), (UNCHECKED, None)] {
        for order in [[PASS, other], [other, PASS]] {
            let badge = c2_badge(&order.map(|r| c2_meas("MEAS-001", r)));
            assert_eq!(badge.count(), 1, "{order:?}");
            assert_eq!(badge.blocks[0].verdict, verdict, "{order:?}");
            assert_eq!(badge.tone, BadgeTone::Notes, "{order:?}");
        }
    }
    let both_pass = c2_badge(&[PASS, PASS].map(|r| c2_meas("MEAS-001", r)));
    assert_eq!(both_pass.tone, BadgeTone::Pass, "every copy passes");
}

/// Decision 2026-12-01: `supersedes:` is marked before the duplicate-id
/// rule. Superseded copies rank lowest, so the first is kept and the
/// superseding reading sets the colour; a superseding id with a Warn copy
/// keeps the badge blue.
#[test]
fn supersedes_with_a_duplicate_id_marks_first_then_keeps_the_worse_copy() {
    let old_copies = c2_badge(&[
        c2_meas("MEAS-001", PASS),
        c2_meas("MEAS-001", FAIL),
        c2_newer(PASS),
    ]);
    assert_eq!(old_copies.count(), 2, "MEAS-001 once, MEAS-002 once");
    assert_eq!(old_copies.blocks[0].file, "design.snxnbk");
    assert!(old_copies.blocks[0].superseded && !old_copies.blocks[0].failing);
    assert_eq!(old_copies.tone, BadgeTone::Pass);

    let new_copies = c2_badge(&[c2_meas("MEAS-001", FAIL), c2_newer(PASS), c2_newer(WARN)]);
    assert_eq!(new_copies.count(), 2, "MEAS-001 once, MEAS-002 once");
    assert!(new_copies.blocks[0].superseded && new_copies.blocks[0].failing);
    assert_eq!(new_copies.blocks[1].verdict, Some(Verdict::Warn));
    assert_eq!(
        new_copies.tone,
        BadgeTone::Notes,
        "the Warn copy keeps it blue"
    );
}

/// #3470 (mockup row 197): a block mention carries what a calculation or
/// a one-reading measurement gave, with its verdict, and who owns an
/// issue, for the hover card and Properties ▸ Design notes.
#[test]
fn a_mention_carries_its_result_and_owner() {
    let source = "#calculation(id: \"CALC-2.1\", title: [Output voltage], target: (3.30, 10%), result: 3.332, unit: \"V\")[#component(\"R7\")]\n\
#measurement(id: \"MEAS-007\", target: component(\"R7\"), value: 3.31, unit: \"V\", limit: (min: 1, max: 10))\n\
#issue(id: \"ISS-004\", title: [Worst-case output], status: \"open\", owner: \"j.berg\")[#component(\"R7\")]\n";
    let (found, problems) = scan(source);
    assert!(problems.is_empty(), "{problems:?}");
    let all = badges([("design.snxnbk", found.as_slice())]);
    let badge = badge_of(&all, &BadgeTarget::Part("R7".into())).expect("R7");
    let [calc, meas, issue] = badge.blocks.as_slice() else {
        panic!("three blocks: {:?}", badge.blocks);
    };
    let result = |b: &BlockMention| {
        b.result
            .as_ref()
            .map(|r| (r.value.clone().unwrap_or_default(), r.verdict))
    };
    assert_eq!(
        result(calc),
        Some(("3.332\u{2009}V".into(), Some(Verdict::Pass)))
    );
    assert_eq!(
        result(meas),
        Some(("3.31\u{2009}V".into(), Some(Verdict::Pass)))
    );
    assert_eq!(result(issue), None);
    assert_eq!(issue.owner.as_deref(), Some("j.berg"));
    assert_eq!(calc.owner, None);
}

/// #3470: a `compute:` Calculation prints its computed result on the page
/// (#3219), so its mention carries no written `result` the card would show
/// in place of it, until #4004 decides what it shows.
#[test]
fn a_computed_calculation_carries_no_written_result() {
    let source = "#calculation(id: \"CALC-1.1\", title: [Output voltage], target: (3.00, 5%), result: 9.99, unit: \"V\", inputs: (($R_1$, [Upper], (part: \"R3\")),), compute: \"R_1\")[#component(\"R7\")]\n";
    let (found, problems) = scan(source);
    assert!(problems.is_empty(), "{problems:?}");
    let all = badges([("design.snxnbk", found.as_slice())]);
    let badge = badge_of(&all, &BadgeTarget::Part("R7".into())).expect("R7");
    let [calc] = badge.blocks.as_slice() else {
        panic!("one block: {:?}", badge.blocks);
    };
    assert_eq!(calc.result, None, "9.99 V is not what the page prints");
}
