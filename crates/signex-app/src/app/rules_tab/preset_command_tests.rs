//! #2326: `rules_preset_diff` and `rules_preset_apply` say the same refusals
//! in the same order, give the same answers and record the same steps as
//! before they moved into the core, and the tab applies a preset as the
//! command does. What a preset changes is in `matrix_tests.rs`.

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::project::{DrcRuleSet, FabProfileInfo, RuleProfile};

use super::RulesTabMsg;
use super::matrix_tests::{answer, app_with_board, command, dsl, open, run, send, undo_steps};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::handlers::menu::export::tests::{open_with, sheet_with_net};
use crate::keymap::AppCommandId;
use crate::rule_profiles::{ListedProfile, ProfileKind};

const BOTH: [&str; 2] = ["rules_preset_diff", "rules_preset_apply"];
const FAB_ONLY: &str = "rule fab_only on track require width >= 0.2mm then error\n";
const NOT_READ: &str = "the rule profiles are not read yet; they are being read, ask again";

/// Run `id` with `operands` alone, its background work kept.
fn run_whole(app: &mut Signex, id: &str, operands: &[&str]) -> Ran {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    run_args(app, id, &args)
}

fn run_args(app: &mut Signex, id: &str, args: &CommandArgs) -> Ran {
    let command = AppCommandId::new(id).expect("a catalog id");
    match app.run_query(&command, args) {
        Some(ran) => ran,
        None => app.run_operands(&command, args),
    }
}

fn words(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    words(run(app, id, operands))
}

fn project_operand(app: &Signex) -> String {
    let path = &app.document_state.projects[0].path;
    format!("document={}", path.display())
}

fn profile(name: &str, dsl: Option<&str>, fab: Option<FabProfileInfo>) -> RuleProfile {
    RuleProfile {
        schema: None,
        name: name.into(),
        version: "1".into(),
        erc: Default::default(),
        drc: DrcRuleSet {
            dsl: dsl.map(Into::into),
            ..DrcRuleSet::default()
        },
        fab,
        layout: None,
        unknown: Default::default(),
    }
}

/// The profile library as read: these profiles.
fn library_holds(app: &mut Signex, profiles: Vec<RuleProfile>) {
    let manager = &mut app.ui_state.profile_manager;
    manager.listing.profiles = (profiles.into_iter())
        .map(|profile| ListedProfile {
            profile,
            kind: ProfileKind::User,
        })
        .collect();
    manager.loaded = true;
}

fn router_tool(app: &Signex) -> Option<f64> {
    app.document_state.projects[0].data.router_tool_diameter()
}

fn min_slot(app: &Signex) -> Option<f64> {
    let rules = app.document_state.projects[0].data.rules.as_ref();
    rules.and_then(|rules| rules.min_slot())
}

/// The project is named before the preset, and a preset before the library is
/// asked for it.
#[test]
fn a_refused_preset_command_says_why_and_records_no_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let before = dsl(&app);

    // A script or an agent is refused when its operands are read, before
    // either command is asked.
    let project = project_operand(&app);
    let cases: [(&[&str], &str); 3] = [
        (&[], "document"),
        (&["preset=tier:nope"], "document"),
        (&[project.as_str()], "preset"),
    ];
    for id in BOTH {
        let command = AppCommandId::new(id).expect("a catalog id");
        for (given, missing) in cases {
            let refused = (app.parse_operands(&command, given)).expect_err("an operand is missing");
            let why = format!("`{id}` needs the operand `{missing}`");
            assert_eq!(refused.render_en_us(), why, "{given:?}");
        }
    }
    // A call that gives none at all is refused by the command itself.
    let none = CommandArgs::none();
    for (id, why) in [
        (
            "rules_preset_diff",
            "`rules_preset_diff` needs the operand `document`",
        ),
        (
            "rules_preset_apply",
            "needs the operand `document`: the project or one of its documents",
        ),
    ] {
        let (outcome, _) = run_args(&mut app, id, &none);
        assert_eq!(words(outcome), why, "{id}");
    }
    for id in BOTH {
        let gone = format!("document={}", dir.path().join("gone.snxsch").display());
        let (outcome, _) = run_whole(&mut app, id, &[&gone, "preset=tier:nope"]);
        let why = words(outcome);
        assert!(
            why.starts_with("not an open or referenced document: "),
            "{id}: {why}"
        );
        // No profile is asked for, so the library is not needed.
        assert_eq!(
            refusal(&mut app, id, &["preset= tier:nope "]),
            "no preset is called 'tier:nope' \
             (tier:standard, tier:advanced, tier:hdi or profile:<name>)",
            "{id}"
        );
    }
    assert_eq!(dsl(&app), before);
    assert_eq!(undo_steps(&app, id), 0);
}

/// Only a preset that may be a profile waits for the library, and that one
/// has it read.
#[test]
fn a_profile_asked_for_before_the_library_was_read_starts_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let document = project_operand(&app);
    for command in BOTH {
        for preset in ["preset=profile:Fab", "preset=Fab"] {
            let (outcome, task) = run_whole(&mut app, command, &[&document, preset]);
            assert_eq!(words(outcome), NOT_READ, "{command} {preset}");
            assert!(task.units() > 0, "{command} {preset} starts the read");
        }
    }
    assert_eq!(undo_steps(&app, id), 0);

    library_holds(&mut app, vec![profile("Erc only", None, None)]);
    for command in BOTH {
        // A profile without DRC rules is no preset.
        for name in ["Fab", "Erc only"] {
            let preset = format!("preset=profile:{name}");
            let (outcome, task) = run_whole(&mut app, command, &[&document, &preset]);
            assert_eq!(
                words(outcome),
                format!(
                    "no preset is called 'profile:{name}' \
                     (tier:standard, tier:advanced, tier:hdi or profile:<name>)"
                ),
                "{command}"
            );
            assert_eq!(task.units(), 0, "{command}");
        }
    }
}

/// A tier needs no library, read or not.
#[test]
fn a_tier_is_answered_before_the_library_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let document = project_operand(&app);
    for command in BOTH {
        let (outcome, task) = run_whole(&mut app, command, &[&document, "preset=hdi"]);
        assert!(matches!(outcome, CommandOutcome::Answered(_)), "{command}");
        assert_eq!(task.units(), 0, "{command}");
    }
}

/// The two commands answer the same, whole; applied again there is nothing
/// left to change and no step is recorded.
#[test]
fn a_profile_is_answered_whole_and_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    library_holds(&mut app, vec![profile("Fab", Some(FAB_ONLY), None)]);
    let expected = json!({
        "preset": "profile:Fab",
        "label": "Fab",
        "mode": "replace",
        "added": 1,
        "changed": 0,
        "removed": 1,
        "changes": [
            { "rule": "base", "change": "removed", "from": dsl(&app).trim_end(), "to": null },
            { "rule": "fab_only", "change": "added", "from": null, "to": FAB_ONLY.trim_end() },
        ],
        "other": [],
        "fab": null,
    });
    for command in BOTH {
        assert_eq!(answer(&mut app, command, &["preset=Fab"]), expected);
    }
    assert_eq!(dsl(&app), FAB_ONLY);
    assert_eq!(undo_steps(&app, id), 1);

    let again = answer(&mut app, "rules_preset_apply", &["preset=profile:Fab"]);
    assert_eq!(again["changes"], json!([]));
    assert_eq!(undo_steps(&app, id), 1, "nothing changed, no step");
}

/// A profile that names a router tool and a min slot sets them in its step;
/// one that names none leaves them.
#[test]
fn a_profile_sets_only_the_fab_limits_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let limits = FabProfileInfo {
        router_tool_diameter: Some(1.2),
        min_slot: Some(0.7),
        ..FabProfileInfo::default()
    };
    let other = "rule other on track require width >= 0.3mm then error\n";
    library_holds(
        &mut app,
        vec![
            profile("Named", Some(FAB_ONLY), Some(limits)),
            profile("Silent", Some(other), Some(FabProfileInfo::default())),
        ],
    );
    let _ = answer(&mut app, "rules_preset_apply", &["preset=Named"]);
    assert_eq!((router_tool(&app), min_slot(&app)), (Some(1.2), Some(0.7)));
    assert_eq!(undo_steps(&app, id), 1);
    let _ = answer(&mut app, "rules_preset_apply", &["preset=Silent"]);
    assert_eq!(dsl(&app), other);
    assert_eq!((router_tool(&app), min_slot(&app)), (Some(1.2), Some(0.7)));
    assert_eq!(undo_steps(&app, id), 2);
}

/// A project that stores no rules is compared with this machine's and has
/// them stored in the step of the command.
#[test]
fn a_preset_on_a_project_without_rules_starts_from_the_machine_rules() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let machine = "rule base on clearance require clearance >= 0.2mm then error\n";
    app.document_state.projects[0].data.rules = None;
    app.document_state.machine_rules.drc.dsl = Some(machine.into());
    open(&mut app);

    let diff = answer(&mut app, "rules_preset_diff", &["preset=tier:standard"]);
    assert_eq!((&diff["removed"], &diff["added"]), (&json!(0), &json!(7)));
    assert!(app.document_state.projects[0].data.rules.is_none());

    let applied = answer(&mut app, "rules_preset_apply", &["preset=tier:standard"]);
    assert_eq!(applied, diff);
    let text = dsl(&app);
    assert!(text.starts_with(machine), "{text}");
    assert!(text.contains("rule fab_via"), "{text}");
    assert_eq!(undo_steps(&app, id), 1);
    command(&mut app, "undo");
    assert!(app.document_state.projects[0].data.rules.is_none());
}

/// A tier cannot be merged into a text with a syntax error; a profile
/// replaces it.
#[test]
fn a_tier_is_refused_on_a_rule_text_with_a_syntax_error() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    library_holds(&mut app, vec![profile("Fab", Some(FAB_ONLY), None)]);
    let rules = app.document_state.projects[0].data.rules.as_mut();
    rules.expect("rules").drc.dsl = Some("rule broken".into());
    for command in BOTH {
        assert_eq!(
            refusal(&mut app, command, &["preset=tier:hdi"]),
            "the rule text has a syntax error; fix it in the text view first",
            "{command}"
        );
    }
    assert_eq!(undo_steps(&app, id), 0);
    let _ = answer(&mut app, "rules_preset_apply", &["preset=Fab"]);
    assert_eq!(dsl(&app), FAB_ONLY);
}

/// Rules from a newer build are never replaced; what a preset would change
/// is still answered.
#[test]
fn a_preset_does_not_replace_rules_from_a_newer_build() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let project = &mut app.document_state.projects[0];
    let reread = crate::app::project_open_notes::tests::reread;
    project.data = reread(&project.data, &project.path, |v: &mut Value| {
        v["rules"]["schema"] = json!(999);
    });
    assert!(project.data.has_unreadable_rules());
    let diff = answer(&mut app, "rules_preset_diff", &["preset=tier:hdi"]);
    assert_eq!(diff["preset"], "tier:hdi");
    let why = refusal(&mut app, "rules_preset_apply", &["preset=tier:hdi"]);
    assert!(why.contains("a rule set from a newer Signex"), "{why}");
    assert_eq!(undo_steps(&app, id), 0);
}

/// The tab's Apply and the command make the same edit, for a tier and for a
/// profile.
#[test]
fn the_tab_and_the_command_apply_a_preset_alike() {
    for preset in ["tier:hdi", "profile:Fab"] {
        let applied = |by_command: bool| {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, id) = app_with_board(&dir);
            library_holds(&mut app, vec![profile("Fab", Some(FAB_ONLY), None)]);
            open(&mut app);
            if by_command {
                let operand = format!("preset={preset}");
                let _ = answer(&mut app, "rules_preset_apply", &[&operand]);
            } else {
                let preset = preset.to_string();
                let picked = RulesTabMsg::PresetPicked {
                    project_id: id,
                    preset,
                };
                send(&mut app, picked);
                send(&mut app, RulesTabMsg::PresetApplied { project_id: id });
            }
            let rules = app.document_state.projects[0].data.rules.clone();
            (rules, router_tool(&app), undo_steps(&app, id))
        };
        let by_command = applied(true);
        assert_eq!(by_command.2, 1, "{preset} is one step");
        assert_eq!(applied(false), by_command, "{preset}");
    }
}

/// The sheet only names the project: what a person types there before and
/// after a preset, applied or refused, is one undo step.
#[test]
fn a_preset_leaves_the_typing_run_on_the_sheet_that_names_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let sheet = dir.path().join("top.snxsch");
    open_with(
        &mut app.document_state,
        &sheet,
        sheet_with_net("R1", "X", &[]),
    );
    let typed = |app: &mut Signex, value: &str| {
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        let command = signex_engine::Command::SetSymbolField {
            symbol_id: engine.document().symbols[0].uuid,
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).expect("it is typed").changed);
        engine.undo_position()
    };
    let document = format!("document={}", sheet.display());

    let begun = typed(&mut app, "R");
    for (preset, is_refused) in [("preset=tier:hdi", false), ("preset=tier:nope", true)] {
        let (outcome, _) = run_whole(&mut app, "rules_preset_apply", &[&document, preset]);
        let refused = matches!(outcome, CommandOutcome::Disabled { .. });
        assert_eq!(refused, is_refused, "{preset}: {outcome:?}");
        assert_eq!(typed(&mut app, preset), begun, "{preset}: one undo step");
    }
}

/// The tab says why a profile cannot be picked yet; it asks for the library
/// itself when its panel opens, so the pick starts no read.
#[test]
fn a_profile_picked_in_the_tab_before_the_library_was_read_is_refused_there() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    open(&mut app);
    let picked = RulesTabMsg::PresetPicked {
        project_id: id,
        preset: "profile:Fab".into(),
    };
    send(&mut app, picked);
    let tab = &app.document_view.project_tabs[&id].rules;
    assert_eq!(tab.refused.as_deref(), Some(NOT_READ));
    assert!(tab.preview.is_none());
}
