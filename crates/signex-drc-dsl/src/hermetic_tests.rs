use signex_drc::BodyModels;
use signex_erc::rule_source;
use signex_i18n::{I18n, RenderTranslatable, ids};
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::*;
use crate::fixture::BaseRule;

const HEIGHT: &str = "rule tall on component require height <= 5mm then error";
const BODIES: &str = "rule bodies on component require clearance >= 1mm then error";
const WIDTH: &str = "rule widths on track require width >= 0.2mm then error";

fn dsl(text: &str) -> DrcRuleSet {
    DrcRuleSet {
        dsl: Some(text.into()),
        ..DrcRuleSet::default()
    }
}

fn stored(text: &str) -> ProjectRules {
    ProjectRules {
        drc: dsl(text),
        ..ProjectRules::default()
    }
}

fn compiled(text: &str) -> DrcRules {
    let board = BaseRule::Clearance.board(false);
    let layers = Layers {
        profile: None,
        project: Some(dsl(text)),
    };
    compile_rules(&board, &[], &layers).unwrap()
}

#[test]
fn a_project_that_stores_rules_uses_its_own_layer_alone() {
    let rules = stored(WIDTH);
    let machine = dsl(HEIGHT);
    let (profile, project) = drc_layers(Some(&rules), &machine);
    assert!(profile.is_none());
    assert_eq!(project, Some(&rules.drc));
    let (profile, project) = drc_layers(None, &machine);
    assert_eq!(profile, Some(&machine));
    assert!(project.is_none());
}

#[test]
fn stored_rules_win_in_the_rule_set() {
    let rules = stored(WIDTH);
    let set = hermetic_rule_set(Some(&rules), false, &*I18n::en_us());
    let map = &set.rule_set;
    assert_eq!(map["source"], "project");
    assert_eq!(map["rule_source"], RuleSource::Project.as_str());
    assert_eq!(map["sha256"], rules.drc.sha256_hex());
    assert!(map.get("rule_source_note").is_none(), "{map:?}");
    assert!(set.warnings.is_empty());
}

#[test]
fn no_stored_rules_run_the_built_in_defaults_and_say_so() {
    let set = hermetic_rule_set(None, false, &*I18n::en_us());
    let map = &set.rule_set;
    assert_eq!(map["source"], "machine");
    assert_eq!(map["rule_source"], "built_in_defaults");
    assert_eq!(
        map["rule_source_note"],
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
    );
    assert_eq!(map["sha256"], DrcRuleSet::default().sha256_hex());
    assert!(map["profile"].is_null());
    assert!(set.warnings.is_empty());
}

#[test]
fn unreadable_stored_rules_warn_with_the_hermetic_note() {
    let set = hermetic_rule_set(None, true, &*I18n::en_us());
    assert_eq!(
        set.warnings,
        [
            "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules)."
        ]
    );
    assert_eq!(set.rule_set["rule_source"], "built_in_defaults");
    assert_eq!(
        set.rule_set["rule_source_note"],
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
    );
}

/// #3681: what the rule text says reaches the run's notes as a catalog line,
/// not as legacy English, in the words it always had.
#[test]
fn the_rule_text_messages_reach_the_notes_as_catalog_lines() {
    let rules = compiled("rule a on via require drill >= 2in then error");
    let note = &rules.notes[0];
    assert_eq!(note.id(), Some(ids::DRC_DSL_RULE_SKIPPED), "{note:?}");
    assert_eq!(
        note.render_en_us(),
        "DRC DSL (project): line 1, column 33: rule 'a': unknown unit 'in' (mm, mil, um or nm); the rule is skipped"
    );
}

/// #3689: the hermetic rule set's notes are rendered with the renderer the
/// caller gives, from the shared rule-source catalog lines.
#[test]
fn the_hermetic_notes_render_with_the_renderer_given() {
    let pseudo = I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
    let set = hermetic_rule_set(None, true, &pseudo);
    assert_eq!(
        set.rule_set["rule_source_note"],
        rule_source::no_profile_named().render(&pseudo)
    );
    assert_ne!(
        set.rule_set["rule_source_note"],
        rule_source::no_profile_named().render_en_us()
    );
    assert_eq!(
        set.warnings,
        [rule_source::unreadable_rules_hermetic().render(&pseudo)]
    );
}

#[test]
fn body_rules_in_force_names_the_height_and_clearance_rules() {
    let text = format!("{HEIGHT}\n{BODIES}\n{WIDTH}");
    let rules = compiled(&text);
    assert!(rules.measures_bodies());
    assert_eq!(body_rules_in_force(&rules), ["tall", "bodies"]);
}

#[test]
fn body_rules_in_force_is_empty_without_a_body_rule() {
    let rules = compiled(WIDTH);
    assert!(!rules.measures_bodies());
    assert!(body_rules_in_force(&rules).is_empty());
    assert!(body_rules_in_force(&compiled("")).is_empty());
}

#[test]
fn a_run_with_no_bodies_equals_the_plain_run_when_no_body_rule_is_active() {
    let board = BaseRule::Clearance.board(true);
    let layers = Layers {
        profile: None,
        project: Some(dsl(WIDTH)),
    };
    let rules = compile_rules(&board, &[], &layers).unwrap();
    assert!(!rules.measures_bodies());
    let (report, _) = run_check(&board, &[], &layers, &BodyModels::new()).unwrap();
    assert_eq!(report, signex_drc::run(&board, &rules));
}

/// The bodies are read only for a run with a body rule, and what could not
/// be read is among the report's rule notes (#3663).
#[test]
fn bodies_are_read_only_when_a_rule_measures_them_and_their_notes_are_kept() {
    let board = BaseRule::Clearance.board(true);
    let note = "DRC: the 3D model of lib:U1 could not be read (gone); its stored height is used";
    let rules_of = |text: &str| {
        let layers = Layers {
            profile: None,
            project: Some(dsl(text)),
        };
        compile_rules(&board, &[], &layers).unwrap()
    };
    let read = |_: &PcbBoard| (BodyModels::new(), vec![note.to_string()]);
    let said = signex_drc::notes::english(note);

    let (report, _) = run_reading_bodies(&board, rules_of(HEIGHT), read).unwrap();
    assert!(
        report.rules.notes.contains(&said),
        "{:?}",
        report.rules.notes
    );

    let unread = |_: &PcbBoard| -> (BodyModels, Vec<String>) {
        panic!("no rule measures a body, so nothing is read")
    };
    let (report, _) = run_reading_bodies(&board, rules_of(WIDTH), unread).unwrap();
    assert!(!report.rules.notes.contains(&said));
}
