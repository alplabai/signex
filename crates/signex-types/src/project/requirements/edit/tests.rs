//! Editing the requirements list (#2339): each edit keeps the untouched
//! fields as written, refuses what the check could not read, and saves and
//! reads back the same list.

use serde_json::{Value, json};

use super::*;
use crate::project::{RequirementKind, parse_project, write_project};

fn project(list: Value) -> ProjectData {
    let mut data: ProjectData = serde_json::from_value(
        json!({"name": "P", "dir": "", "schematic_root": null, "pcb_file": null}),
    )
    .expect("a project");
    data.requirements = serde_json::from_value(list).expect("a list");
    data
}

fn raw(data: &ProjectData, index: usize) -> &Value {
    data.requirements[index].raw()
}

#[test]
fn a_new_requirement_starts_from_its_kind_and_takes_a_free_id() {
    let mut data = project(json!([{"id": "board_size", "kind": "erc_clean"}]));
    assert_eq!(data.add_requirement("board_size", None), Ok(1));
    assert_eq!(
        raw(&data, 1),
        &json!({"id": "board_size_2", "kind": "board_size",
                "max_width_mm": 100, "max_height_mm": 100})
    );
    for kind in REQUIREMENT_KINDS {
        let index = data.add_requirement(kind, None).expect(kind);
        let entry = &data.requirements[index];
        let requirement = entry.requirement().expect("readable");
        assert_eq!(requirement.kind.name(), kind);
        assert!(requirement.enabled);
    }
    assert_eq!(
        data.add_requirement("no_such_kind", None),
        Err(RequirementProblem::UnknownKind("no_such_kind".into()))
    );
    assert_eq!(
        data.add_requirement("erc_clean", Some("board_size")),
        Err(RequirementProblem::IdTaken("board_size".into()))
    );
}

#[test]
fn a_field_is_set_from_typed_text_and_the_rest_stays_as_written() {
    let mut data = project(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
    ]));
    data.set_requirement_field(0, RequirementField::MaxHeightMm, " 75.5 ")
        .unwrap();
    assert_eq!(
        raw(&data, 0),
        &json!({"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 75.5})
    );
    data.set_requirement_field(0, RequirementField::Severity, "Warning")
        .unwrap();
    data.set_requirement_field(0, RequirementField::Id, "outline")
        .unwrap();
    let requirement = data.requirements[0].requirement().unwrap();
    assert_eq!(requirement.id, "outline");
    assert_eq!(requirement.severity, crate::violation::Severity::Warning);
    assert_eq!(
        requirement.kind,
        RequirementKind::BoardSize {
            max_width_mm: 100.0,
            max_height_mm: 75.5
        }
    );
}

#[test]
fn a_refused_edit_changes_nothing_and_says_why() {
    let list = json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "usb", "kind": "net_class", "nets": "USB_*", "class": "USB"},
        {"id": "cost", "kind": "bom_cost", "quantity": 10, "currency": "USD", "max_unit_cost": 5},
        {"id": "parts", "kind": "parts_state"},
        {"id": "rails", "kind": "rail_budget"},
    ]);
    let mut data = project(list.clone());
    let field = RequirementField::MaxWidthMm;
    for typed in ["", "0", "-3", "wide", "inf", "NaN"] {
        assert!(
            data.set_requirement_field(0, field, typed).is_err(),
            "{typed}"
        );
    }
    assert_eq!(
        data.set_requirement_field(0, RequirementField::Id, "usb"),
        Err(RequirementProblem::IdTaken("usb".into()))
    );
    assert_eq!(
        data.set_requirement_field(0, RequirementField::Id, "  "),
        Err(RequirementProblem::IdEmpty)
    );
    assert_eq!(
        data.set_requirement_field(0, RequirementField::Nets, "*"),
        Err(RequirementProblem::NotAField {
            kind: "board_size".into(),
            field: "nets".into()
        })
    );
    assert_eq!(
        data.set_requirement_field(1, RequirementField::Class, ""),
        Err(RequirementProblem::NetClassAsksNothing)
    );
    assert_eq!(
        data.set_requirement_field(2, RequirementField::Quantity, "2.5"),
        Err(RequirementProblem::NotACount("2.5".into()))
    );
    assert_eq!(
        data.set_requirement_field(3, RequirementField::States, "released, shipped"),
        Err(RequirementProblem::UnknownState("shipped".into()))
    );
    assert_eq!(
        data.set_requirement_field(4, RequirementField::Id, "rail"),
        Err(RequirementProblem::EntryUnreadable("rails".into()))
    );
    assert_eq!(
        data.set_requirement_enabled(9, false),
        Err(RequirementProblem::NoEntry(9))
    );
    assert_eq!(data.requirements, project(list).requirements);
}

#[test]
fn turning_off_writes_the_flag_and_turning_on_leaves_it_out() {
    let mut data = project(json!([{"id": "erc", "kind": "erc_clean"}]));
    data.set_requirement_enabled(0, false).unwrap();
    assert_eq!(
        raw(&data, 0),
        &json!({"id": "erc", "kind": "erc_clean", "enabled": false})
    );
    assert!(!data.requirements[0].requirement().unwrap().enabled);
    data.set_requirement_enabled(0, true).unwrap();
    assert_eq!(raw(&data, 0), &json!({"id": "erc", "kind": "erc_clean"}));
}

#[test]
fn an_unreadable_entry_can_be_removed_and_an_unreadable_list_is_not_edited() {
    let mut data = project(json!([{"id": "rails", "kind": "rail_budget"}]));
    data.remove_requirement(0).unwrap();
    assert!(data.requirements.is_empty());
    data.unknown
        .insert(super::super::REQUIREMENTS_KEY.into(), json!({"id": "x"}));
    assert_eq!(
        data.add_requirement("erc_clean", None),
        Err(RequirementProblem::ListUnreadable)
    );
}

#[test]
fn an_id_names_one_entry() {
    let data = project(json!([
        {"id": "a", "kind": "erc_clean"},
        {"id": "b", "kind": "erc_clean"},
        {"id": "b", "kind": "drc_clean"},
    ]));
    assert_eq!(data.requirement_index(" a "), Ok(0));
    assert_eq!(
        data.requirement_index("b"),
        Err(RequirementProblem::AmbiguousId("b".into()))
    );
    assert_eq!(
        data.requirement_index("c"),
        Err(RequirementProblem::UnknownId("c".into()))
    );
}

#[test]
fn an_edited_list_saves_and_reads_back_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
    ]));
    data.add_requirement("parts_state", None).unwrap();
    data.set_requirement_field(1, RequirementField::States, "released,in_review")
        .unwrap();
    data.set_requirement_enabled(0, false).unwrap();
    write_project(&path, &data).unwrap();
    let again = parse_project(&path).unwrap();
    assert_eq!(again.requirements, data.requirements);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("100.0"), "{text}");
    assert_eq!(
        again.requirements[1].requirement().unwrap().kind,
        RequirementKind::PartsState {
            states: vec!["released".into(), "in_review".into()],
            variant: None,
            fitted_only: true,
        }
    );
}

/// #2686: Variant names Base or one of the project's variants, stored in
/// its own spelling; empty clears it (the active variant); a name the
/// project does not have is refused and changes nothing.
#[test]
fn the_variant_field_names_base_or_a_project_variant() {
    let mut data = project(json!([{"id": "parts", "kind": "parts_state"}]));
    data.variant_definitions = vec!["Proto".into()];
    let field = RequirementField::Variant;
    data.set_requirement_field(0, field, " proto ").unwrap();
    assert_eq!(raw(&data, 0)["variant"], json!("Proto"));
    data.set_requirement_field(0, field, "base").unwrap();
    assert_eq!(raw(&data, 0)["variant"], json!("Base"));
    assert_eq!(
        data.set_requirement_field(0, field, "Lite"),
        Err(RequirementProblem::UnknownVariant("Lite".into()))
    );
    assert_eq!(raw(&data, 0)["variant"], json!("Base"), "unchanged");
    data.set_requirement_field(0, field, "").unwrap();
    assert_eq!(
        raw(&data, 0),
        &json!({"id": "parts", "kind": "parts_state"})
    );
    let mut other = project(json!([{"id": "erc", "kind": "erc_clean"}]));
    assert!(matches!(
        other.set_requirement_field(0, field, "Base"),
        Err(RequirementProblem::NotAField { .. })
    ));
}

/// #2686: Fitted parts only is a yes/no field, on by default (the parts the
/// BOM buys, as before); only off is written.
#[test]
fn fitted_parts_only_is_on_by_default_and_stored_only_while_off() {
    let mut data = project(json!([{"id": "parts", "kind": "parts_state"}]));
    let fitted_only = |data: &ProjectData| match &data.requirements[0].requirement().unwrap().kind {
        RequirementKind::PartsState { fitted_only, .. } => *fitted_only,
        _ => panic!("a parts_state"),
    };
    assert!(fitted_only(&data), "on when the file leaves it out");
    let field = RequirementField::FittedOnly;
    data.set_requirement_field(0, field, "false").unwrap();
    assert_eq!(raw(&data, 0)["fitted_only"], json!(false));
    assert!(!fitted_only(&data));
    assert_eq!(
        data.set_requirement_field(0, field, "maybe"),
        Err(RequirementProblem::NotYesNo("maybe".into()))
    );
    data.set_requirement_field(0, field, "true").unwrap();
    assert_eq!(
        raw(&data, 0),
        &json!({"id": "parts", "kind": "parts_state"})
    );
    data.set_requirement_field(0, field, "false").unwrap();
    data.set_requirement_field(0, field, "").unwrap();
    assert_eq!(
        raw(&data, 0),
        &json!({"id": "parts", "kind": "parts_state"}),
        "empty is the default"
    );
    assert_eq!(
        RequirementField::of_kind("parts_state"),
        &[
            RequirementField::States,
            RequirementField::Variant,
            RequirementField::FittedOnly
        ]
    );
    assert_eq!(RequirementField::parse("fitted_only"), Some(field));
    assert_eq!(
        RequirementField::parse("variant"),
        Some(RequirementField::Variant)
    );
}

/// #2686: both fields save and read back; a Part lifecycle requirement
/// without them writes neither key.
#[test]
fn variant_and_fitted_only_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project(json!([
        {"id": "plain", "kind": "parts_state"},
        {"id": "lite", "kind": "parts_state"},
    ]));
    data.variant_definitions = vec!["Lite".into()];
    data.set_requirement_field(1, RequirementField::Variant, "lite")
        .unwrap();
    data.set_requirement_field(1, RequirementField::FittedOnly, "false")
        .unwrap();
    write_project(&path, &data).unwrap();
    let again = parse_project(&path).unwrap();
    assert_eq!(again.requirements, data.requirements);
    assert_eq!(
        again.requirements[1].requirement().unwrap().kind,
        RequirementKind::PartsState {
            states: vec!["released".into()],
            variant: Some("Lite".into()),
            fitted_only: false,
        }
    );
    assert_eq!(
        again.requirements[0].raw(),
        &json!({"id": "plain", "kind": "parts_state"})
    );
}

/// #2686: renaming a variant carries the Part lifecycle requirements that
/// check it to the new name; one checking another variant is untouched.
#[test]
fn a_variant_rename_follows_into_part_lifecycle_requirements() {
    let mut data = project(json!([
        {"id": "a", "kind": "parts_state", "variant": "proto"},
        {"id": "b", "kind": "parts_state", "variant": "Base"},
        {"id": "c", "kind": "erc_clean"},
    ]));
    data.variant_definitions = vec!["Proto".into()];
    data.rename_variant("Proto", "Pilot").unwrap();
    assert_eq!(raw(&data, 0)["variant"], json!("Pilot"));
    assert_eq!(raw(&data, 1)["variant"], json!("Base"));
    assert_eq!(raw(&data, 2), &json!({"id": "c", "kind": "erc_clean"}));
}

#[test]
fn a_rail_budget_and_a_layer_count_take_their_fields_as_typed() {
    let mut data = project(json!([]));
    let rail = data.add_requirement("rail_budget", None).unwrap();
    assert_eq!(
        raw(&data, rail),
        &json!({"id": "rail_budget", "kind": "rail_budget", "net": "*"})
    );
    let set =
        |data: &mut ProjectData, field, text: &str| data.set_requirement_field(rail, field, text);
    set(&mut data, RequirementField::Net, "+3V3").unwrap();
    set(&mut data, RequirementField::Voltage, "-12").unwrap();
    set(&mut data, RequirementField::TolerancePercent, "5").unwrap();
    set(&mut data, RequirementField::MaxCurrentA, "1.5").unwrap();
    set(&mut data, RequirementField::MarginPercent, "0").unwrap();
    assert_eq!(
        raw(&data, rail),
        &json!({"id": "rail_budget", "kind": "rail_budget", "net": "+3V3", "voltage": -12,
                "tolerance_percent": 5, "max_current_a": 1.5, "margin_percent": 0})
    );
    for (field, typed, problem) in [
        (
            RequirementField::Voltage,
            "0",
            RequirementProblem::NotAVoltage("0".into()),
        ),
        (
            RequirementField::MarginPercent,
            "100",
            RequirementProblem::NotAPercent("100".into()),
        ),
        (
            RequirementField::TolerancePercent,
            "-1",
            RequirementProblem::NotAPercent("-1".into()),
        ),
        (
            RequirementField::MaxCurrentA,
            "0",
            RequirementProblem::NotPositive("0".into()),
        ),
        (RequirementField::Net, "", RequirementProblem::Empty("net")),
    ] {
        assert_eq!(set(&mut data, field, typed), Err(problem), "{typed}");
    }
    set(&mut data, RequirementField::Voltage, "").unwrap();
    assert!(
        raw(&data, rail).get("voltage").is_none(),
        "an optional field clears"
    );

    let layers = data.add_requirement("layer_count", None).unwrap();
    assert_eq!(raw(&data, layers)["max_layers"], json!(4));
    data.set_requirement_field(layers, RequirementField::MinLayers, "2")
        .unwrap();
    data.set_requirement_field(layers, RequirementField::MaxLayers, "")
        .unwrap();
    assert_eq!(
        data.set_requirement_field(layers, RequirementField::MinLayers, ""),
        Err(RequirementProblem::LayerCountAsksNothing)
    );
    assert_eq!(
        data.set_requirement_field(layers, RequirementField::MaxLayers, "0"),
        Err(RequirementProblem::NotACount("0".into()))
    );
    assert_eq!(
        data.requirements[layers].requirement().unwrap().kind,
        RequirementKind::LayerCount {
            min_layers: Some(2),
            max_layers: None
        }
    );
}

#[test]
fn a_waiver_is_set_on_any_kind_kept_beside_its_other_keys_and_cleared() {
    let mut data = project(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "erc", "kind": "erc_clean",
         "waiver": {"reason": "old", "approved_by": "QA"}},
    ]));
    assert_eq!(
        RequirementField::parse("waiver"),
        Some(RequirementField::Waiver)
    );
    data.set_requirement_field(0, RequirementField::Waiver, "  Enclosure grew  ")
        .expect("every kind takes a waiver");
    assert_eq!(raw(&data, 0)["waiver"], json!({"reason": "Enclosure grew"}));
    let requirement = data.requirements[0].requirement().expect("still readable");
    assert_eq!(
        requirement.waiver.as_ref().map(|w| w.reason.as_str()),
        Some("Enclosure grew")
    );
    assert_eq!(raw(&data, 0)["max_width_mm"], json!(100), "untouched");

    // A new reason keeps the keys this build does not know.
    data.set_requirement_field(1, RequirementField::Waiver, "new")
        .expect("set");
    assert_eq!(
        raw(&data, 1)["waiver"],
        json!({"reason": "new", "approved_by": "QA"})
    );

    // Empty text removes the waiver.
    data.set_requirement_field(0, RequirementField::Waiver, " ")
        .expect("cleared");
    assert!(raw(&data, 0).get("waiver").is_none());
    assert!(!data.requirements[0].has_waiver());
    assert!(data.requirements[1].has_waiver());
}

/// #2182: a field that takes a decimal reads `0.5` and refuses `0,5`, so
/// the editor's numeric keypad types its point there.
#[test]
fn a_decimal_field_takes_a_point_and_refuses_a_comma() {
    let decimal: Vec<RequirementField> = RequirementField::ALL
        .into_iter()
        .filter(|field| field.takes_decimal())
        .collect();
    assert_eq!(decimal.len(), 9, "{decimal:?}");
    for field in decimal {
        assert!(field_value(field, "0.5").is_ok(), "{field:?} takes 0.5");
        assert!(field_value(field, "0,5").is_err(), "{field:?} refuses 0,5");
    }
}
