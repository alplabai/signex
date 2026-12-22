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
    let read = |_: &PcbBoard| (BodyModels::new(), vec![unread_model("lib:U1", "gone")]);
    let says = |report: &DrcReport| {
        let mut notes = report.rules.notes.iter();
        notes.any(|said| said.render_en_us() == note)
    };

    let (report, _) = run_reading_bodies(&board, rules_of(HEIGHT), read).unwrap();
    assert!(says(&report), "{:?}", report.rules.notes);

    let unread = |_: &PcbBoard| -> (BodyModels, Vec<Translatable>) {
        panic!("no rule measures a body, so nothing is read")
    };
    let (report, _) = run_reading_bodies(&board, rules_of(WIDTH), unread).unwrap();
    assert!(!says(&report));
}

/// The note of a model that could not be read, as
/// `signex_library::footprint_model::unread_model_note` makes it.
fn unread_model(source: &str, why: &str) -> Translatable {
    Translatable::new(ids::DRC_MODEL_UNREAD)
        .arg("source", source)
        .arg("why", why)
}

/// #3681: a model that could not be read is a catalog note of the run, one
/// line per model in the order read; its en-US text is the English it always
/// was, and another language gets its own.
#[test]
fn unread_models_reach_the_notes_as_catalog_lines() {
    let board = BaseRule::Clearance.board(true);
    let said = |unread: Vec<Translatable>, i18n: &I18n| -> Vec<String> {
        let read = |_: &PcbBoard| (BodyModels::new(), unread);
        let (report, _) = run_reading_bodies(&board, compiled(HEIGHT), read).unwrap();
        signex_drc::findings::run_notes(&report)
            .iter()
            .filter(|note| note.id() == Some(ids::DRC_MODEL_UNREAD))
            .map(|note| note.render(i18n))
            .collect()
    };
    let en = I18n::en_us();
    let en = en.as_ref();

    let one = vec![unread_model("lib:U1", "gone")];
    let one_text =
        ["DRC: the 3D model of lib:U1 could not be read (gone); its stored height is used"];
    assert_eq!(said(one.clone(), en), one_text);

    let several = vec![
        unread_model("lib:U1", "gone"),
        unread_model("lib:R1200", "line 1200: { $why } is not a number"),
    ];
    assert_eq!(
        said(several, en),
        [
            "DRC: the 3D model of lib:U1 could not be read (gone); its stored height is used",
            "DRC: the 3D model of lib:R1200 could not be read (line 1200: { $why } is not a number); its stored height is used",
        ]
    );

    assert!(said(Vec::new(), en).is_empty());
    let pseudo = I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
    assert_ne!(said(one, &pseudo), one_text);
}

/// #4095: the run Run DRC, `check_drc` and Validate share, on a board with
/// parts, a real short and an edge rule but no outline, keeps the short,
/// adds the missing-outline finding and names the edge rules it left
/// unchecked; with the outline back, both go and the short stays.
#[test]
fn a_whole_board_run_without_an_outline_keeps_its_findings_and_names_the_unchecked_edge_rules() {
    let mut board = BaseRule::Short.board(true);
    board.footprints = BaseRule::Courtyard.board(false).footprints;
    let outline = std::mem::take(&mut board.outline);
    let layers = Layers {
        profile: None,
        project: Some(dsl(
            "rule edge on edge require clearance >= 0.5mm then error",
        )),
    };
    let rules = compile_rules(&board, &[], &layers).unwrap();
    let unread = |_: &PcbBoard| -> (BodyModels, Vec<Translatable>) {
        panic!("no rule measures a body, so nothing is read")
    };
    let kinds = |report: &DrcReport| -> Vec<&'static str> {
        (report.violations.iter())
            .map(|v| v.kind.rule_id())
            .collect()
    };

    let (report, _) = run_reading_bodies(&board, rules.clone(), unread).unwrap();
    assert!(kinds(&report).contains(&"builtin::short"), "{report:?}");
    assert!(
        kinds(&report).contains(&"builtin::missing_board_outline"),
        "{report:?}"
    );
    assert_eq!(
        report.edge_rules_unchecked,
        ["builtin::part_outside_board", "user::edge"]
    );
    let (checked, _) = run_check(&board, &[], &layers, &BodyModels::new()).unwrap();
    assert_eq!(checked, report, "both whole-board runs note it");

    board.outline = outline;
    let (report, _) = run_reading_bodies(&board, rules, unread).unwrap();
    assert!(kinds(&report).contains(&"builtin::short"), "{report:?}");
    assert!(
        !kinds(&report).contains(&"builtin::missing_board_outline"),
        "{report:?}"
    );
    assert!(report.edge_rules_unchecked.is_empty(), "{report:?}");
}
