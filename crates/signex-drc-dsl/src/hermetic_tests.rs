use signex_drc::{BodyModels, OneWorker};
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

    let (report, _) = run_reading_bodies(&board, rules_of(HEIGHT), read, &OneWorker).unwrap();
    assert!(says(&report), "{:?}", report.rules.notes);

    let unread = |_: &PcbBoard| -> (BodyModels, Vec<Translatable>) {
        panic!("no rule measures a body, so nothing is read")
    };
    let (report, _) = run_reading_bodies(&board, rules_of(WIDTH), unread, &OneWorker).unwrap();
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
        let (report, _) = run_reading_bodies(&board, compiled(HEIGHT), read, &OneWorker).unwrap();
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

/// #4303: a rule set limit no limit field knows is listed by the DRC report
/// as not checked: one incomplete note of the run, so Validate does not pass
/// the board as checked against it. Without it the run says nothing new.
/// A known board-wide limit in a set is listed the same way (#4305).
#[test]
fn an_unknown_rule_set_limit_is_a_not_checked_note_of_the_run() {
    use signex_drc::findings::{NoteLevel, run_notes_by_level};
    let board = BaseRule::Clearance.board(false);
    let run = |limits: &[(&str, &str)]| {
        let mut project = dsl(WIDTH);
        let set = signex_types::project::NamedRuleSet {
            limits: (limits.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            uses: vec![signex_types::project::RuleSetUse {
                scope: "class == \"HV\"".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        project.sets.insert("HV".into(), set);
        let layers = Layers {
            profile: None,
            project: Some(project),
        };
        run_check(&board, &[], &layers, &BodyModels::new())
            .unwrap()
            .0
    };
    let of_sets = |report: &DrcReport| -> Vec<NoteLevel> {
        (run_notes_by_level(report).into_iter())
            .filter(|(_, note)| note.id() == Some(ids::DRC_DSL_SET_LIMIT_NOT_CHECKED))
            .map(|(level, _)| level)
            .collect()
    };
    let unknown = run(&[("min_width", "0.2mm"), ("creepage_min", "2.0mm")]);
    assert_eq!(of_sets(&unknown), [NoteLevel::Incomplete]);
    let known = run(&[("min_width", "0.2mm")]);
    assert!(of_sets(&known).is_empty());
    assert_eq!(
        signex_drc::findings::run_notes(&known).len() + 1,
        signex_drc::findings::run_notes(&unknown).len()
    );
    // #4305: a known board-wide limit in the set is the same kind of gap,
    // on the same path: one incomplete note of the run.
    let board_wide = run(&[("min_width", "0.2mm"), ("min_silk_pad", "0.1mm")]);
    let of_board_wide: Vec<NoteLevel> = (run_notes_by_level(&board_wide).into_iter())
        .filter(|(_, note)| note.id() == Some(ids::DRC_DSL_SET_LIMIT_BOARD_WIDE))
        .map(|(level, _)| level)
        .collect();
    assert_eq!(of_board_wide, [NoteLevel::Incomplete]);
    assert_eq!(
        signex_drc::findings::run_notes(&known).len() + 1,
        signex_drc::findings::run_notes(&board_wide).len()
    );
}

/// #4310: a set's track limit, used between two classes, is a not-checked
/// note of the run: one incomplete note, on the #4303 path.
#[test]
fn a_pair_use_track_limit_is_a_not_checked_note_of_the_run() {
    use signex_drc::findings::{NoteLevel, run_notes_by_level};
    let board = BaseRule::Clearance.board(false);
    let run = |limits: &[(&str, &str)]| {
        let mut project = dsl(WIDTH);
        let set = signex_types::project::NamedRuleSet {
            limits: (limits.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            uses: vec![signex_types::project::RuleSetUse {
                scope: "class == \"HV\" and other_class == \"LV\"".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        project.sets.insert("HV".into(), set);
        let layers = Layers {
            profile: None,
            project: Some(project),
        };
        run_check(&board, &[], &layers, &BodyModels::new())
            .unwrap()
            .0
    };
    let both = run(&[("min_clearance", "0.8mm"), ("min_width", "0.2mm")]);
    let of_pairs: Vec<NoteLevel> = (run_notes_by_level(&both).into_iter())
        .filter(|(_, note)| note.id() == Some(ids::DRC_DSL_SET_LIMIT_NOT_BETWEEN))
        .map(|(level, _)| level)
        .collect();
    assert_eq!(of_pairs, [NoteLevel::Incomplete]);
    let clearance = run(&[("min_clearance", "0.8mm")]);
    assert_eq!(
        signex_drc::findings::run_notes(&clearance).len() + 1,
        signex_drc::findings::run_notes(&both).len()
    );
}
