//! #4313 review: what a rule text leaves unchecked, as every front end
//! counts it (`signex_drc::findings::rule_gaps`). A valid rule that only
//! asks about its unit leaves nothing unchecked, a disabled rule asks
//! nothing, and a rule not applied is one gap, not two.

use signex_drc::DrcRules;
use signex_drc::findings::{
    NoteLevel, default_clearance_note, rule_gaps, rule_notes, rule_notes_not_checked,
};
use signex_i18n_ids::ids;
use signex_types::project::DrcRuleSet;

use crate::fixture::BaseRule;
use crate::hermetic::{Layers, compile_rules};

/// The rules a run compiles from a project whose rule text is `dsl`.
fn compiled(dsl: &str) -> DrcRules {
    let layers = Layers {
        profile: None,
        project: Some(DrcRuleSet {
            dsl: Some(dsl.into()),
            ..DrcRuleSet::default()
        }),
    };
    compile_rules(&BaseRule::Clearance.board(false), &[], &layers).expect("compiled")
}

const HV: &str = "rule hv on clearance require clearance >= 12mm then error";
const EDGE: &str =
    "rule e on clearance between track and edge require clearance >= 0.3mm then error";

/// Each row of the review's table: (rule text, rules not applied, rule
/// notes counted, gaps in total).
#[test]
fn each_rule_text_counts_what_it_leaves_unchecked_once() {
    let disabled_hv = format!("disabled {HV}");
    let disabled_edge = format!("disabled {EDGE}");
    let rows: [(&str, usize, usize, usize); 4] = [
        (HV, 0, 0, 0),
        (&disabled_hv, 0, 0, 0),
        (&disabled_edge, 0, 0, 0),
        (EDGE, 1, 0, 1),
    ];
    for (text, not_applied, notes, gaps) in rows {
        let rules = compiled(text);
        assert_eq!(rules.rules_not_applied, not_applied, "{text}");
        assert_eq!(rule_notes_not_checked(&rules), notes, "{text}");
        assert_eq!(rule_gaps(&rules), gaps, "{text}");
    }
}

/// The unit question of an applied rule and a disabled rule's warning are
/// still said, as cautions: listed, never a gap.
#[test]
fn a_unit_question_and_a_disabled_rules_warning_are_cautions() {
    for text in [HV.to_string(), format!("disabled {EDGE}")] {
        let rules = compiled(&text);
        // The board's own clearance note, if any, is not the text's.
        let setup = default_clearance_note(&rules);
        let said: Vec<_> = (rule_notes(&rules).into_iter())
            .filter(|(_, note)| Some(note) != setup.as_ref())
            .collect();
        let cautions: Vec<_> = (said.iter())
            .filter(|(level, _)| *level == NoteLevel::Caution)
            .map(|(_, note)| note.id())
            .collect();
        assert_eq!(cautions, [Some(ids::DRC_DSL_CAUTION)], "{text}: {said:?}");
        assert!(
            !said
                .iter()
                .any(|(level, _)| *level == NoteLevel::Incomplete),
            "{text}: {said:?}"
        );
    }
}

/// A rule not applied is said with its own warning, which is not counted
/// beside the rule; an applied rule's warning that something is not
/// checked (a zero limit) still is a gap.
#[test]
fn a_rule_not_applied_and_a_zero_limit_are_gaps() {
    let edge = compiled(EDGE);
    let ids: Vec<_> = edge.notes.iter().map(|note| note.id()).collect();
    assert_eq!(ids, [Some(ids::DRC_DSL_WARNING_NOT_APPLIED)]);
    let zero = compiled("rule z on track require width >= 0mm then error");
    assert_eq!(zero.rules_not_applied, 0);
    assert_eq!(rule_notes_not_checked(&zero), 1);
    assert_eq!(rule_gaps(&zero), 1);
}
