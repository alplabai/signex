//! #3919: each DRC note's Validate level. A remark is info and passes
//! silently; a rule that lowers a clearance or asks below the fab floor is
//! a listed warning that does not fail; what the check did not cover still
//! fails it.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::{I18n, RenderTranslatable, Translatable};
use signex_types::check::CheckReport;
use signex_types::output_job::ValidateOutcome;
use signex_types::pcb::Point;

use super::findings::{NoteLevel, check_report, rule_notes, rule_warnings, run_notes};
use super::tests::{board, track};
use super::*;
use crate::notes;

const BOARD: &str = "/p/board.snxpcb";
const RULE: i64 = 200_000;

/// The report of a run with `rules` over an empty board (no finding), the
/// caller's `given` warnings first, and the Validate outcome of it alone.
fn validated(rules: &DrcRules, given: Vec<String>) -> (CheckReport, ValidateOutcome) {
    let b = board(vec![], vec![], vec![]);
    let report = check_report(
        &run(&b, rules),
        &b,
        &BTreeMap::new(),
        BOARD,
        given,
        Map::new(),
        &*I18n::en_us(),
    );
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", report.clone());
    outcome.finish();
    (report, outcome)
}

fn with_note(note: Translatable) -> DrcRules {
    let mut rules = DrcRules::new(RULE);
    rules.notes = vec![note];
    rules
}

/// A severity entry no rule has, so the run says it did not recognise it.
fn unrecognised(rules: &mut DrcRules) {
    rules.severities = resolve_severities(
        Some(&signex_types::project::DrcRuleSet {
            severity: BTreeMap::from([("builtin::nope".to_string(), "error".to_string())]),
            ..Default::default()
        }),
        None,
    );
}

fn with_remark(remark: Translatable) -> DrcRules {
    let mut rules = DrcRules::new(RULE);
    rules.remarks = vec![remark];
    rules
}

/// A rule scoped to a net or pattern the board lacks, or to a class with no
/// net on it, is not a warning: the
/// report has none, Validate passes with nothing listed, and the run still
/// says it (Messages info, `signex-batch`'s notes).
#[test]
fn a_remark_alone_passes_validate_silently() {
    for remark in [
        notes::no_such_net("usb", "USB_D+"),
        notes::no_matching_net("usb", "USB_*"),
        notes::class_without_nets("hv", "Hv"),
        notes::class_pair_without_nets("hv", "Hv", "Lv"),
    ] {
        let text = remark.render_en_us();
        let rules = with_remark(remark);
        let (report, outcome) = validated(&rules, Vec::new());
        assert!(report.warnings.is_empty(), "{text}: {:?}", report.warnings);
        assert!(!report.incomplete, "{text}");
        assert_eq!(outcome, ValidateOutcome::default(), "{text}");
        let b = board(vec![], vec![], vec![]);
        let said: Vec<String> = (run_notes(&run(&b, &rules)).iter())
            .map(RenderTranslatable::render_en_us)
            .collect();
        assert_eq!(said, [text]);
    }
}

/// A rule that lowers a class or the setup clearance, or asks below the
/// fab floor, is listed as a warning and does not fail the check.
#[test]
fn a_lowered_clearance_or_fab_floor_note_alone_is_a_listed_warning() {
    for note in [
        notes::lowers_class("tight", "Hv", "0.6", "0.2"),
        notes::lowers_setup("tight", "Hv", "0.3", "0.2"),
        notes::below_fab_floor("tiny", "min_clearance", 0.05, "fab::floor", 0.1),
    ] {
        let text = note.render_en_us();
        let (report, outcome) = validated(&with_note(note), Vec::new());
        assert_eq!(report.warnings, std::slice::from_ref(&text));
        assert_eq!(report.cautions, std::slice::from_ref(&text));
        // The check covered the design: cautions only is not incomplete.
        assert!(!report.incomplete, "{text}");
        assert!(report.gaps.is_empty(), "#4141: a caution is no gap: {text}");
        assert_eq!((outcome.errors, outcome.warnings), (0, 1), "{text}");
        assert!(outcome.failing.is_empty(), "{text}: {outcome:?}");
        assert_eq!(outcome.lines, [text]);
    }
}

/// What the check did not cover still fails it, one error each: a note
/// that is no caution (a class that does not exist), an unrecognised
/// entry, rule text or rules not applied, the default clearance, a skipped
/// item, and an unreadable rules source the caller gives.
#[test]
fn an_incomplete_note_alone_still_fails_validate() {
    let changed = |change: fn(&mut DrcRules)| {
        let mut rules = DrcRules::new(RULE);
        change(&mut rules);
        rules
    };
    let source = vec!["DRC rules: the stored rules could not be read".to_string()];
    let cases: [(&str, DrcRules, Vec<String>); 6] = [
        (
            "no class",
            with_note(notes::no_class("hv", "Hv")),
            Vec::new(),
        ),
        ("unrecognised entry", changed(unrecognised), Vec::new()),
        (
            "text not applied",
            changed(|rules| rules.texts_not_applied = 1),
            Vec::new(),
        ),
        (
            "rules not applied",
            changed(|rules| rules.rules_not_applied = 1),
            Vec::new(),
        ),
        (
            "default clearance",
            changed(|rules| rules.from_default = true),
            Vec::new(),
        ),
        ("rules source", DrcRules::new(RULE), source),
    ];
    for (what, rules, given) in cases {
        let (report, outcome) = validated(&rules, given);
        assert_eq!(report.warnings.len(), 1, "{what}: {:?}", report.warnings);
        assert!(report.cautions.is_empty(), "{what}");
        assert!(report.incomplete, "{what}");
        // #4141: each is a typed gap; the caller's warning has no id.
        assert_eq!(report.gaps.len(), 1, "{what}: {:?}", report.gaps);
        assert_eq!(report.gaps[0].message, report.warnings[0], "{what}");
        let unclassified = report.gaps[0].code == signex_types::check::UNCLASSIFIED_GAP;
        assert_eq!(
            unclassified,
            what == "rules source",
            "{what}: {:?}",
            report.gaps
        );
        assert_eq!((outcome.errors, outcome.warnings), (1, 0), "{what}");
        assert_eq!(outcome.failing, vec!["drc"], "{what}");
    }

    let mut bad = track(1, (0.0, 0.0), (1.0, 0.0), 1, "TopCopper");
    bad.start = Point::new(f64::NAN, 0.0);
    let b = board(vec![], vec![bad], vec![]);
    let rules = DrcRules::new(RULE);
    let report = check_report(
        &run(&b, &rules),
        &b,
        &BTreeMap::new(),
        BOARD,
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", report);
    assert_eq!((outcome.errors, outcome.warnings), (1, 0), "{outcome:?}");
    assert_eq!(outcome.failing, vec!["drc"]);
}

/// `rule_notes` keeps the three levels apart in Run DRC's order, and
/// `rule_warnings` leaves the remarks out.
#[test]
fn the_rule_notes_keep_their_levels_apart() {
    let mut rules = DrcRules::new(RULE);
    rules.notes = vec![
        notes::lowers_class("tight", "Hv", "0.6", "0.2"),
        notes::no_class("hv", "Hv"),
    ];
    rules.remarks = vec![notes::no_such_net("usb", "USB_D+")];
    let levels: Vec<NoteLevel> = rule_notes(&rules).into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        levels,
        [NoteLevel::Caution, NoteLevel::Incomplete, NoteLevel::Remark]
    );
    assert_eq!(rule_warnings(&rules), rules.notes);
}
