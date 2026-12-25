use signex_types::agent_journal::{AgentJournalSettings, MIN_JOURNAL_MAX_LINES};
use signex_types::designator::DesignatorStandard;
use signex_types::project::ProjectData;

use super::*;

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"Oscar","dir":"","schematic_root":null,"pcb_file":null}"#)
        .unwrap()
}

fn set_description(text: &str) -> ProjectGeneralCommand {
    ProjectGeneralCommand::SetDescription(text.to_string())
}

#[test]
fn a_run_of_edits_is_one_undo_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for text in ["M", "Mo", "Motor"] {
        assert!(history.apply(&mut data, set_description(text)));
    }
    assert!(history.undo(&mut data));
    assert_eq!(data.description, None, "one undo takes the whole run back");
    assert!(!history.can_undo());
    assert!(history.redo(&mut data));
    assert_eq!(data.description.as_deref(), Some("Motor"));
}

#[test]
fn closing_the_run_or_undoing_starts_a_new_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history.apply(&mut data, set_description("a"));
    history.close_run();
    history.apply(&mut data, set_description("ab"));
    assert!(history.undo(&mut data));
    assert_eq!(data.description.as_deref(), Some("a"));
    // A new edit after an undo starts a new step and drops the redo.
    history.apply(&mut data, set_description("ac"));
    assert!(!history.can_redo());
    assert!(history.undo(&mut data));
    assert_eq!(data.description.as_deref(), Some("a"));
}

#[test]
fn an_empty_description_is_stored_as_none() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history.apply(&mut data, set_description("x"));
    history.apply(&mut data, set_description(""));
    assert_eq!(data.description, None);
}

#[test]
fn an_edit_that_changes_nothing_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert!(!history.apply(&mut data, set_description("")));
    assert!(!history.can_undo());
}

#[test]
fn undo_restores_only_the_general_fields() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history.apply(&mut data, set_description("mine"));
    // Other writers change fields this history does not own. Variants are
    // its own since the Project tab's Variants section (#1690); the net
    // classes have their own history.
    data.name = "Renamed".to_string();
    data.net_classes.push(signex_types::net_class::NetClass {
        name: "HV".to_string(),
        ..Default::default()
    });
    assert!(history.undo(&mut data));
    assert_eq!(data.description, None);
    assert_eq!(data.name, "Renamed");
    assert_eq!(data.net_classes.len(), 1);
    assert_eq!(data.net_classes[0].name, "HV");
    assert!(history.redo(&mut data));
    assert_eq!(data.description.as_deref(), Some("mine"));
    assert_eq!(data.name, "Renamed");
}

#[test]
fn history_is_capped() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for i in 0..(HISTORY_LIMIT + 10) {
        history.close_run();
        history.apply(&mut data, set_description(&format!("d{i}")));
    }
    let mut steps = 0;
    while history.undo(&mut data) {
        steps += 1;
    }
    assert_eq!(steps, HISTORY_LIMIT);
}

fn set_parameter(name: &str, value: &str) -> ProjectGeneralCommand {
    ProjectGeneralCommand::SetParameter {
        name: name.to_string(),
        value: value.to_string(),
    }
}

#[test]
fn parameters_are_set_cleared_removed_and_undone() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert!(history.apply(&mut data, set_parameter("rev", "B")));
    history.close_run();
    assert!(history.apply(&mut data, set_parameter("Voltage", "")));
    assert_eq!(data.parameters.get("Voltage").map(String::as_str), Some(""));
    history.close_run();
    // Clearing a title-block key drops it; a user key stays until removed.
    assert!(history.apply(&mut data, set_parameter("rev", "")));
    assert!(!data.parameters.contains_key("rev"));
    history.close_run();
    assert!(history.apply(
        &mut data,
        ProjectGeneralCommand::RemoveParameter("Voltage".into())
    ));
    assert!(data.parameters.is_empty());
    assert!(!history.apply(
        &mut data,
        ProjectGeneralCommand::RemoveParameter("Voltage".into())
    ));
    assert!(history.undo(&mut data));
    assert!(data.parameters.contains_key("Voltage"));
    assert!(history.undo(&mut data));
    assert_eq!(data.parameters.get("rev").map(String::as_str), Some("B"));
    assert!(history.redo(&mut data));
    assert!(!data.parameters.contains_key("rev"));
}

fn rename_parameter(from: &str, to: &str) -> ProjectGeneralCommand {
    ProjectGeneralCommand::RenameParameter {
        from: from.to_string(),
        to: to.to_string(),
    }
}

#[test]
fn a_rename_moves_the_value_as_one_step_and_undo_restores_the_old_key() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert!(history.apply(&mut data, set_parameter("VIN", "12V")));
    // The rename does not join the open typing run of the value.
    assert!(history.apply(&mut data, rename_parameter("VIN", "VSUPPLY")));
    assert_eq!(
        data.parameters.get("VSUPPLY").map(String::as_str),
        Some("12V")
    );
    assert!(!data.parameters.contains_key("VIN"));
    // Typing after the rename is a step of its own too.
    assert!(history.apply(&mut data, set_parameter("VSUPPLY", "24V")));

    assert!(history.undo(&mut data));
    assert_eq!(
        data.parameters.get("VSUPPLY").map(String::as_str),
        Some("12V")
    );
    assert!(history.undo(&mut data), "the rename is one step");
    assert_eq!(data.parameters.get("VIN").map(String::as_str), Some("12V"));
    assert!(!data.parameters.contains_key("VSUPPLY"));
    assert!(history.undo(&mut data));
    assert!(data.parameters.is_empty());
    assert!(!history.can_undo());

    assert!(history.redo(&mut data));
    assert!(history.redo(&mut data));
    assert_eq!(
        data.parameters.get("VSUPPLY").map(String::as_str),
        Some("12V")
    );
}

#[test]
fn a_rename_that_changes_nothing_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    // One typing run: one step.
    history.apply(&mut data, set_parameter("VIN", "12V"));
    history.apply(&mut data, set_parameter("VOUT", "3V3"));
    let before = data.parameters.clone();
    for (from, to) in [
        ("VIN", "VIN"),
        ("MISSING", "OTHER"),
        ("VIN", ""),
        ("VIN", "VOUT"),
    ] {
        assert!(
            !history.apply(&mut data, rename_parameter(from, to)),
            "{from} -> {to}"
        );
    }
    assert_eq!(data.parameters, before, "the values are untouched");
    let mut n = 0;
    while history.undo(&mut data) {
        n += 1;
    }
    assert_eq!(n, 1, "no step was recorded");
}

fn pick(standard: Option<DesignatorStandard>) -> ProjectGeneralCommand {
    ProjectGeneralCommand::SetDesignatorStandard(standard)
}

#[test]
fn picks_description_and_parameters_undo_and_redo_in_order() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history.apply(&mut data, set_description("Motor"));
    assert!(history.apply(&mut data, pick(Some(DesignatorStandard::Iec81346_2))));
    assert!(history.apply(&mut data, set_parameter("rev", "B")));
    assert!(history.undo(&mut data));
    assert!(data.parameters.is_empty());
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Iec81346_2)
    );
    assert!(history.undo(&mut data));
    assert_eq!(data.designator_standard(), None);
    assert_eq!(
        data.annotation, None,
        "a project that never had one saves as before"
    );
    assert_eq!(data.description.as_deref(), Some("Motor"));
    assert!(history.undo(&mut data));
    assert_eq!(data.description, None);
    assert!(!history.undo(&mut data));
    assert!(history.redo(&mut data));
    assert!(history.redo(&mut data));
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Iec81346_2)
    );
    assert!(history.redo(&mut data));
    assert_eq!(data.parameters.get("rev").map(String::as_str), Some("B"));
}

#[test]
fn a_pick_closes_the_typing_run_on_both_sides() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history.apply(&mut data, set_description("a"));
    history.apply(&mut data, pick(Some(DesignatorStandard::Ieee315)));
    history.apply(&mut data, set_description("ab"));
    history.apply(&mut data, set_description("abc"));
    assert!(history.undo(&mut data));
    assert_eq!(data.description.as_deref(), Some("a"));
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Ieee315)
    );
    assert!(history.undo(&mut data));
    assert_eq!(data.designator_standard(), None);
    assert_eq!(data.description.as_deref(), Some("a"));
}

#[test]
fn re_picking_the_same_standard_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert!(!history.apply(&mut data, pick(None)));
    assert!(history.apply(&mut data, pick(Some(DesignatorStandard::Ieee315))));
    assert!(!history.apply(&mut data, pick(Some(DesignatorStandard::Ieee315))));
}

#[test]
fn undoing_a_pick_over_an_unreadable_standard_restores_it_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.snxprj");
    std::fs::write(
        &path,
        r#"{"name":"p","dir":"","schematic_root":null,"pcb_file":null,
            "annotation":{"designator_standard":"from_the_future","future":[1]}}"#,
    )
    .unwrap();
    let mut data = signex_types::project::parse_project(&path).unwrap();
    assert!(data.has_unreadable_annotation());
    let kept = data.annotation_state();
    let mut history = ProjectGeneralHistory::default();
    assert!(!history.apply(&mut data, pick(None)), "the guard keeps it");
    assert_eq!(data.annotation_state(), kept);
    assert!(history.apply(&mut data, pick(Some(DesignatorStandard::Din40719_2))));
    assert!(!data.has_unreadable_annotation());
    assert!(history.undo(&mut data));
    assert!(data.has_unreadable_annotation());
    assert_eq!(data.annotation_state(), kept);
    assert!(history.redo(&mut data));
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Din40719_2)
    );
    assert!(history.undo(&mut data));
    assert_eq!(data.annotation_state(), kept);
}

/// #2026: a schematic default is a General-history edit: it lands in the
/// project data, a typing run is one undo step, and undo restores it.
#[test]
fn a_schematic_default_edit_undoes_and_redoes() {
    use signex_types::project::SchematicDefaultField;
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for value in [Some(0.0), Some(0.3)] {
        history.apply(
            &mut data,
            ProjectGeneralCommand::SetSchematicDefault {
                field: SchematicDefaultField::WireWidth,
                value,
            },
        );
    }
    assert_eq!(data.schematic_defaults.wire_width_mm, Some(0.3));
    assert_eq!(data.schematic_defaults.resolve().wire_width_mm, 0.3);
    assert!(history.undo(&mut data));
    assert!(
        data.schematic_defaults.is_empty(),
        "one step per typing run"
    );
    assert!(history.redo(&mut data));
    assert_eq!(data.schematic_defaults.wire_width_mm, Some(0.3));

    history.close_run();
    assert!(history.apply(
        &mut data,
        ProjectGeneralCommand::SetSchematicDefaultFont(Some("Roboto".into()))
    ));
    assert_eq!(data.schematic_defaults.font_family(), "Roboto");
    assert!(history.undo(&mut data));
    assert_eq!(data.schematic_defaults.font_family(), "Iosevka");
}

/// Review of #2026: edits of two different defaults are two undo steps;
/// typing in one field stays one.
#[test]
fn edits_of_two_defaults_are_two_undo_steps() {
    use signex_types::project::SchematicDefaultField as F;
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let set = |field, value| ProjectGeneralCommand::SetSchematicDefault {
        field,
        value: Some(value),
    };
    history.apply(&mut data, set(F::WireWidth, 0.3));
    history.apply(&mut data, set(F::BusWidth, 0.9));
    assert!(history.undo(&mut data));
    assert_eq!(
        data.schematic_defaults.wire_width_mm,
        Some(0.3),
        "wire stays"
    );
    assert_eq!(data.schematic_defaults.bus_width_mm, None);

    history.apply(&mut data, set(F::BusWidth, 0.5));
    history.apply(&mut data, set(F::BusWidth, 0.55));
    assert!(history.undo(&mut data));
    assert_eq!(data.schematic_defaults.bus_width_mm, None, "one typing run");
    assert_eq!(data.schematic_defaults.wire_width_mm, Some(0.3));
}

#[test]
fn a_capped_history_keeps_the_newest_steps_and_still_coalesces_runs() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for i in 0..(HISTORY_LIMIT + 10) {
        history.close_run();
        history.apply(&mut data, set_description(&format!("d{i}")));
        // A second keystroke of the same run joins the step, even at the cap.
        history.apply(&mut data, set_description(&format!("d{i}x")));
    }
    let mut steps = 0;
    while history.undo(&mut data) {
        steps += 1;
    }
    assert_eq!(
        steps, HISTORY_LIMIT,
        "runs are steps, the oldest 10 are gone"
    );
    assert_eq!(
        data.description.as_deref(),
        Some("d9x"),
        "undo stops at the state before the oldest kept run"
    );
    assert!(history.redo(&mut data));
    assert_eq!(data.description.as_deref(), Some("d10x"));
}

#[test]
fn an_edit_after_undo_clears_redo_at_the_cap() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for i in 0..(HISTORY_LIMIT + 2) {
        history.close_run();
        history.apply(&mut data, set_description(&format!("d{i}")));
    }
    assert!(history.undo(&mut data));
    assert!(history.can_redo());
    history.close_run();
    history.apply(&mut data, set_description("fresh"));
    assert!(!history.can_redo());
}

#[test]
fn the_depth_is_a_parameter_and_lowering_it_trims_the_oldest() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::with_depth(3);
    for i in 0..5 {
        history.close_run();
        history.apply(&mut data, set_description(&format!("d{i}")));
    }
    history.set_undo_depth(2);
    let mut steps = 0;
    while history.undo(&mut data) {
        steps += 1;
    }
    assert_eq!(steps, 2);
    assert_eq!(data.description.as_deref(), Some("d2"));
}

#[test]
fn depth_one_and_a_thousand_are_honoured() {
    for depth in [1, 1000] {
        let mut data = project();
        let mut history = ProjectGeneralHistory::with_depth(depth);
        for i in 0..depth + 2 {
            history.close_run();
            history.apply(&mut data, set_description(&format!("d{i}")));
        }
        let mut steps = 0;
        while history.undo(&mut data) {
            steps += 1;
        }
        assert_eq!(steps, depth);
    }
}

#[test]
fn each_project_setup_pick_is_its_own_step_and_typing_one_field_is_one() {
    use signex_types::project::{PcbField, ProjectSetup, SetupProfile};
    let pick = |setup: &ProjectSetup| ProjectGeneralCommand::SetProjectDefaults {
        defaults: setup.defaults(),
        designators: None,
        typing: None,
    };
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let advanced = ProjectSetup::from_profile(SetupProfile::Advanced);
    let hdi = ProjectSetup::from_profile(SetupProfile::Hdi);
    assert!(history.apply(&mut data, pick(&advanced)));
    assert!(history.apply(&mut data, pick(&hdi)));
    assert!(history.undo(&mut data));
    assert_eq!(
        data.project_defaults,
        advanced.defaults(),
        "Ctrl+Z returns Advanced"
    );

    // Typing in one rule field is one step; a pick after it is another.
    let mut typed = advanced.clone();
    for clearance in [0.3, 0.31, 0.315] {
        typed.pcb.clearance_mm = clearance;
        history.apply(
            &mut data,
            ProjectGeneralCommand::SetProjectDefaults {
                defaults: typed.defaults(),
                designators: None,
                typing: Some(PcbField::Clearance),
            },
        );
    }
    assert!(history.apply(&mut data, pick(&hdi)));
    assert!(history.undo(&mut data));
    assert_eq!(data.project_defaults, typed.defaults());
    assert!(history.undo(&mut data));
    assert_eq!(
        data.project_defaults,
        advanced.defaults(),
        "the typing was one step"
    );
}

fn journal(settings: AgentJournalSettings, typing: bool) -> ProjectGeneralCommand {
    ProjectGeneralCommand::SetAgentJournal { settings, typing }
}

/// #2253: the agent journal settings are a General-history step that undoes;
/// a checkbox is a step of its own and the line cap typed is one run.
#[test]
fn the_agent_journal_settings_are_steps_that_undo_and_the_cap_typed_is_one_run() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let off = AgentJournalSettings {
        keep_in_git: false,
        ..data.agent_journal
    };
    assert!(history.apply(&mut data, journal(off, false)));
    let summary = AgentJournalSettings {
        summarise_in_commit: true,
        ..off
    };
    assert!(history.apply(&mut data, journal(summary, false)));
    for lines in [200, 2_000, 20_000] {
        let typed = AgentJournalSettings {
            max_lines: lines,
            ..summary
        };
        assert!(history.apply(&mut data, journal(typed, true)));
    }
    assert_eq!(data.agent_journal.max_lines, 20_000);

    assert!(history.undo(&mut data));
    assert_eq!(data.agent_journal, summary, "the typing was one step");
    assert!(history.undo(&mut data));
    assert_eq!(data.agent_journal, off, "a checkbox is a step of its own");
    assert!(history.undo(&mut data));
    assert!(data.agent_journal.is_default());
}

#[test]
fn the_agent_journal_line_cap_is_kept_in_range_and_an_unchanged_pick_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let tiny = AgentJournalSettings {
        max_lines: 3,
        ..data.agent_journal
    };
    assert!(history.apply(&mut data, journal(tiny, true)));
    assert_eq!(data.agent_journal.max_lines, MIN_JOURNAL_MAX_LINES);
    let unchanged = data.agent_journal;
    assert!(!history.apply(&mut data, journal(unchanged, false)));
}

/// #2311: a fab tier pick is one step over the defaults and the rules; an
/// undo of any other step leaves the rules as another writer left them.
#[test]
fn a_fab_tier_step_undoes_its_rules_and_no_other_step_touches_them() {
    use signex_types::project::{DrcRuleSet, ProjectRules, ProjectSetup, SetupProfile};
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let hdi = ProjectSetup::from_profile(SetupProfile::Hdi);
    let seeded = ProjectRules {
        drc: DrcRuleSet {
            dsl: Some("rule fab_track on track require width >= 0.075mm then error\n".into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    };
    assert!(history.apply(
        &mut data,
        ProjectGeneralCommand::SetFabTier {
            defaults: hdi.defaults(),
            rules: Box::new(seeded.clone()),
        },
    ));
    assert_eq!(data.rules.as_ref(), Some(&seeded));
    assert!(history.apply(&mut data, set_description("after")));

    // Another writer (the Rules tab) edits the rules.
    let mut other = seeded.clone();
    other.drc.dsl = Some("rule mine on track require width >= 0.3mm then error\n".into());
    data.rules = Some(other.clone());

    assert!(history.undo(&mut data), "the description step");
    assert_eq!(data.rules.as_ref(), Some(&other), "untouched by that undo");
    assert!(history.undo(&mut data), "the tier step");
    assert_eq!(data.rules, None);
    assert_eq!(data.project_defaults, Default::default());
    assert!(history.redo(&mut data));
    assert_eq!(
        data.rules.as_ref(),
        Some(&other),
        "redo restores what undo found"
    );
    assert_eq!(data.project_defaults, hdi.defaults());

    // The same tier with the same rules again is no step.
    assert!(!history.apply(
        &mut data,
        ProjectGeneralCommand::SetFabTier {
            defaults: hdi.defaults(),
            rules: Box::new(other),
        },
    ));
}

/// #2489: a Fabrication Outputs tick is a step of its own that undoes, and
/// the same kinds again record nothing.
#[test]
fn the_fabrication_output_kinds_are_steps_that_undo() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let step = FabOutputKinds {
        step: true,
        ..FabOutputKinds::default()
    };
    let both = FabOutputKinds {
        assembly_svg: true,
        ..step
    };
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetFabOutputs(Some(step))));
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetFabOutputs(Some(both))));
    assert!(!history.apply(&mut data, ProjectGeneralCommand::SetFabOutputs(Some(both))));
    assert!(history.undo(&mut data));
    assert_eq!(data.fab_outputs, Some(step), "each tick is its own step");
    assert!(history.undo(&mut data));
    assert_eq!(data.fab_outputs, None);
    assert!(history.redo(&mut data));
    assert_eq!(data.fab_outputs, Some(step));
}

/// #4210, Caner (2026-12-22): a tick replaces a stored `fab_outputs` this
/// build could not read, even a tick back to the defaults, and its undo
/// brings the unread value back.
#[test]
fn a_tick_replaces_an_unread_fab_outputs_and_undo_brings_it_back() {
    let json = r#"{"name": "P", "dir": "", "schematic_root": null, "pcb_file": null,
        "fab_outputs": {"step": "yes"}}"#;
    let path = std::path::Path::new("P.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(path, json.as_bytes(), |_| false).unwrap();
    let unread = data.unread(UnreadSetting::FabOutputs).cloned();
    assert!(unread.is_some(), "the value is kept unread");
    let mut history = ProjectGeneralHistory::default();

    // The defaults again store `None`, as before, yet it is a change.
    let defaults = FabOutputKinds::default().stored();
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetFabOutputs(defaults)));
    assert_eq!(data.unread(UnreadSetting::FabOutputs), None);
    let saved = signex_types::project::encode_project(&data).unwrap();
    assert!(!String::from_utf8(saved).unwrap().contains("fab_outputs"));

    assert!(history.undo(&mut data));
    assert_eq!(data.fab_outputs, None);
    assert_eq!(data.unread(UnreadSetting::FabOutputs).cloned(), unread);
    assert!(history.redo(&mut data));
    assert_eq!(data.unread(UnreadSetting::FabOutputs), None);
}

/// #4210: the step that replaces an unread `fab_outputs` with the defaults
/// names `fab_outputs` among what it changed, though the kinds stay `None`.
#[test]
fn replacing_an_unread_fab_outputs_is_a_change_of_fab_outputs() {
    let json = r#"{"name": "P", "dir": "", "schematic_root": null, "pcb_file": null,
        "fab_outputs": {"step": "yes"}}"#;
    let path = std::path::Path::new("P.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(path, json.as_bytes(), |_| false).unwrap();
    let mut history = ProjectGeneralHistory::default();
    let defaults = FabOutputKinds::default().stored();
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetFabOutputs(defaults)));
    assert_eq!(data.fab_outputs, None, "the kinds did not move");
    let steps = history.applied_steps_since(&data, 0);
    assert_eq!(steps.len(), 1);
    let named = crate::provenance::ObjectRef::new("setting", "fab_outputs");
    assert!(
        steps[0].changes.changed.contains(&named),
        "{:?}",
        steps[0].changes
    );
}
