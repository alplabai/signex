//! One verdict per entry (#3066): each kind passes, fails or is not
//! checked; a waiver moves a measured shortfall to `waived`; a run of one
//! requirement checks that one alone.

use signex_types::check::{RequirementVerdict, VerdictStatus};

use super::*;

fn verdict<'r>(report: &'r CheckReport, rule: &str) -> &'r RequirementVerdict {
    report
        .verdicts
        .iter()
        .find(|v| v.rule == rule)
        .unwrap_or_else(|| panic!("no verdict for {rule}: {:?}", report.verdicts))
}

fn status(report: &CheckReport, rule: &str) -> VerdictStatus {
    verdict(report, rule).status
}

use VerdictStatus::{Fail, NotChecked, Pass};

#[test]
fn erc_and_drc_clean_pass_fail_or_are_not_checked() {
    let mut facts = facts(json!([
        {"id": "erc", "kind": "erc_clean"},
        {"id": "drc", "kind": "drc_clean"},
    ]));
    facts.erc = Some(Ok(run_report("erc", &[Severity::Info])));
    let report = check_report(&facts);
    assert_eq!(status(&report, "req::erc"), Pass);
    assert_eq!(status(&report, "req::drc"), NotChecked, "no board");
    let drc = verdict(&report, "req::drc");
    assert_eq!(
        drc.evidence[0]["message"],
        "The project lists no board, so there is no DRC to run"
    );

    facts.erc = Some(Err("no root sheet".into()));
    facts.board = read_board(board(10.0, 10.0, &[]));
    facts.drc = Some(Ok(run_report("drc", &[Severity::Error])));
    let report = check_report(&facts);
    assert_eq!(status(&report, "req::erc"), NotChecked, "unfinished run");
    assert_eq!(status(&report, "req::drc"), Fail);
    assert_eq!(
        verdict(&report, "req::drc").evidence[0]["evidence"]["errors"],
        1
    );
    assert_eq!(
        verdict(&report, "req::drc").kind.as_deref(),
        Some("drc_clean")
    );
}

#[test]
fn board_size_and_layer_count_pass_fail_or_are_not_checked() {
    let measured = board(100.0, 80.0, &[]);
    let count = signex_types::pcb_stack::board_copper_layers(&measured.layers).len();
    let list = json!([
        {"id": "fits", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "small", "kind": "board_size", "max_width_mm": 50, "max_height_mm": 80},
        {"id": "layers_fit", "kind": "layer_count", "max_layers": count},
        {"id": "too_many_layers", "kind": "layer_count", "max_layers": count - 1},
        {"id": "upside_down", "kind": "layer_count", "min_layers": 4, "max_layers": 2},
    ]);
    let mut facts = facts(list);
    facts.board = read_board(measured);
    let report = check_report(&facts);
    assert_eq!(status(&report, "req::fits"), Pass);
    assert_eq!(status(&report, "req::small"), Fail);
    let small = verdict(&report, "req::small");
    assert_eq!(small.evidence[0]["evidence"]["width_mm"], json!(100.0));
    assert_eq!(small.evidence[0]["sheet"], BOARD);
    assert_eq!(status(&report, "req::layers_fit"), Pass);
    assert_eq!(status(&report, "req::too_many_layers"), Fail);
    assert_eq!(status(&report, "req::upside_down"), NotChecked);

    facts.board = Board::NotListed;
    let report = check_report(&facts);
    for rule in [
        "req::fits",
        "req::small",
        "req::layers_fit",
        "req::too_many_layers",
    ] {
        assert_eq!(status(&report, rule), NotChecked, "{rule}");
    }
}

#[test]
fn net_class_fails_a_measured_net_and_is_not_checked_without_one() {
    let mut facts = facts(json!([
        {"id": "usb", "kind": "net_class", "nets": "USB_*", "class": "USB"},
        {"id": "can", "kind": "net_class", "nets": "CAN_*", "min_clearance_mm": 0.2},
        {"id": "gnd", "kind": "net_class", "nets": "GND", "class": "USB"},
    ]));
    facts.board = read_board(board(10.0, 10.0, &["USB_DP", "GND"]));
    let mut usb = NetClass::named("USB");
    usb.nets = vec!["USB_DP".into()];
    facts.classes = vec![usb];
    let report = check_report(&facts);
    assert_eq!(status(&report, "req::usb"), Pass);
    assert_eq!(status(&report, "req::can"), NotChecked, "no net matches");
    assert_eq!(status(&report, "req::gnd"), Fail);
}

#[test]
fn parts_state_fails_a_part_in_the_wrong_state_and_is_not_checked_without_states() {
    let make = |rows: Vec<BomRow>| {
        let mut facts = facts(json!([{"id": "parts", "kind": "parts_state"}]));
        facts.row_states = [
            (library_row_key("lib", "r1"), "released".to_string()),
            (library_row_key("lib", "r2"), "draft".to_string()),
        ]
        .into_iter()
        .collect();
        facts.parts = Some(Ok(BomTable {
            rows,
            ..BomTable::default()
        }));
        check_report(&facts)
    };
    let released = library_row_key("lib", "r1");
    let draft = library_row_key("lib", "r2");
    let pass = make(vec![row(&["R1"], 1, Some(released.as_str()), "A")]);
    assert_eq!(status(&pass, "req::parts"), Pass);
    let unplaced = make(vec![
        row(&["R1"], 1, Some(released.as_str()), "A"),
        row(&["R2"], 1, None, "B"),
    ]);
    assert_eq!(
        status(&unplaced, "req::parts"),
        NotChecked,
        "a part with no state"
    );
    let mixed = make(vec![
        row(&["R2"], 1, None, "B"),
        row(&["U1"], 1, Some(draft.as_str()), "C"),
    ]);
    assert_eq!(status(&mixed, "req::parts"), Fail, "a measured miss wins");
    assert_eq!(verdict(&mixed, "req::parts").evidence.len(), 2);
}

#[test]
fn bom_cost_passes_fails_or_is_not_checked_without_a_price() {
    let make = |max: f64, currency: &str| {
        let mut facts = facts(json!([
            {"id": "cost", "kind": "bom_cost", "quantity": 100, "currency": "USD",
             "max_unit_cost": max},
        ]));
        facts.bom = Some(Ok(BomTable {
            rows: vec![row(&["R1", "R2"], 2, None, "RC0603")],
            metadata: Default::default(),
        }));
        facts.prices.by_mpn.insert(
            "RC0603".into(),
            vec![quote(currency, &[(1, 0.10), (100, 0.02)])],
        );
        check_report(&facts)
    };
    assert_eq!(status(&make(0.04, "USD"), "req::cost"), Pass);
    assert_eq!(status(&make(0.03, "USD"), "req::cost"), Fail);
    assert_eq!(status(&make(0.04, "EUR"), "req::cost"), NotChecked);
}

#[test]
fn rail_budget_passes_fails_or_is_not_checked_without_a_rail() {
    let make = |net: &str, load: &str| {
        let mut facts = facts(json!([
            {"id": "core", "kind": "rail_budget", "net": net, "margin_percent": 20},
        ]));
        facts.rails = Ok(std::collections::BTreeMap::from([(
            "+1V8".to_string(),
            signex_types::project::RailSpec {
                voltage: 1.8,
                tolerance_percent: None,
                current_limit_a: None,
            },
        )]));
        let mut source = row(&["U1"], 1, None, "LDO");
        source
            .custom
            .insert("Rail Supply +1V8".into(), "500mA".into());
        let mut sink = row(&["U2"], 1, None, "MCU");
        sink.custom.insert("Rail Load +1V8".into(), load.into());
        facts.parts = Some(Ok(BomTable {
            rows: vec![source, sink],
            ..BomTable::default()
        }));
        check_report(&facts)
    };
    assert_eq!(status(&make("+1V8", "0.3"), "req::core"), Pass);
    let over = make("+1V8", "450mA");
    assert_eq!(status(&over, "req::core"), Fail);
    assert_eq!(
        verdict(&over, "req::core").evidence[0]["evidence"]["rail"]["net"],
        "+1V8"
    );
    assert_eq!(status(&make("+3V3", "0.3"), "req::core"), NotChecked);
}

#[test]
fn unreadable_turned_off_and_repeated_entries_are_not_checked_with_a_reason() {
    let facts = facts(json!([
        {"id": "thermal", "kind": "thermal_budget", "max_c": 85},
        {"id": "off", "kind": "erc_clean", "enabled": false},
        {"id": "size", "kind": "board_size", "max_width_mm": 1, "max_height_mm": 1},
        {"id": "size", "kind": "erc_clean"},
    ]));
    let report = check_report(&facts);
    assert_eq!(report.verdicts.len(), 4, "one per entry");
    let unknown = &report.verdicts[0];
    assert_eq!(unknown.status, NotChecked);
    assert_eq!(unknown.kind.as_deref(), Some("thermal_budget"));
    assert!(
        unknown
            .reason
            .as_deref()
            .unwrap()
            .contains("could not be read")
    );
    let off = &report.verdicts[1];
    assert_eq!(off.status, NotChecked);
    assert!(off.reason.as_deref().unwrap().contains("turned off"));
    assert!(off.evidence.is_empty());
    assert_eq!(report.verdicts[2].status, NotChecked, "no board");
    let repeated = &report.verdicts[3];
    assert_eq!((repeated.index, repeated.status), (3, NotChecked));
    assert!(
        repeated
            .reason
            .as_deref()
            .unwrap()
            .contains("earlier requirement")
    );
}

#[test]
fn a_waiver_moves_a_measured_shortfall_to_waived_and_says_why() {
    let mut facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 50, "max_height_mm": 80,
         "waiver": {"reason": "Enclosure grew", "approved_by": "QA"}},
        {"id": "fits", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80,
         "waiver": {"reason": "Not needed"}},
    ]));
    facts.board = read_board(board(100.0, 80.0, &[]));
    let report = check_report(&facts);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.waived.len(), 1);
    let waived = &report.waived[0];
    assert_eq!(waived.finding.rule, "req::size");
    assert_eq!(
        waived.waiver,
        json!({"kind": "requirement", "rule_id": "req::size",
               "reason": "Enclosure grew", "approved_by": "QA"})
    );
    let size = verdict(&report, "req::size");
    assert_eq!(size.status, Fail, "a waiver does not make it pass");
    assert!(size.is_waived());
    assert_eq!(size.waiver.as_ref().unwrap()["reason"], "Enclosure grew");
    assert_eq!(size.evidence.len(), 1, "the waived finding's evidence");
    assert_eq!(report.passed, ["req::fits"], "waived is never passed");
    let fits = verdict(&report, "req::fits");
    assert_eq!(fits.status, Pass);
    assert!(fits.waiver.is_none(), "nothing to waive");
}

#[test]
fn a_waiver_never_hides_what_could_not_be_checked_nor_waives_without_a_reason() {
    let facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 50, "max_height_mm": 80,
         "waiver": {"reason": "Enclosure grew"}},
        {"id": "erc", "kind": "erc_clean", "waiver": {"reason": "  "}},
    ]));
    let mut facts = facts;
    facts.erc = Some(Ok(run_report("erc", &[Severity::Error])));
    let report = check_report(&facts);
    assert!(report.waived.is_empty());
    assert_eq!(rules(&report), ["req::erc", "req::size"]);
    let size = verdict(&report, "req::size");
    assert_eq!(size.status, NotChecked);
    assert!(size.waiver.is_none());
    let erc = verdict(&report, "req::erc");
    assert_eq!(erc.status, Fail);
    assert!(!erc.is_waived());
    assert!(
        report
            .warnings
            .contains(&"Requirement erc's waiver gives no reason, so it waives nothing".into()),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_run_of_one_requirement_checks_it_alone_and_needs_only_what_it_needs() {
    let mut facts = facts(json!([
        {"id": "erc", "kind": "erc_clean"},
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "erc", "kind": "drc_clean"},
    ]));
    assert_eq!(
        Needs::of_run(&facts.requirements, Some(" size ")),
        Needs {
            board: true,
            ..Needs::default()
        }
    );
    facts.only = Some("size".into());
    facts.board = read_board(board(100.0, 80.0, &[]));
    let report = check_report(&facts);
    assert_eq!(report.verdicts.len(), 1);
    assert_eq!(
        (report.verdicts[0].index, report.verdicts[0].status),
        (1, Pass)
    );
    assert_eq!(report.passed, ["req::size"]);
    assert!(report.findings.is_empty());
    assert_eq!(report.rule_set.as_ref().unwrap()["only"], "size");
    assert_eq!(report.rule_set.as_ref().unwrap()["requirements"], 3);

    // The repeat of the id it names is still found.
    facts.only = Some("erc".into());
    facts.erc = Some(Ok(run_report("erc", &[])));
    let report = check_report(&facts);
    let statuses: Vec<_> = report
        .verdicts
        .iter()
        .map(|v| (v.index, v.status))
        .collect();
    assert_eq!(statuses, [(0, Pass), (2, NotChecked)]);
    assert!(report.passed.is_empty(), "a repeated id is never passed");
}

/// An `only` that is all blank names no requirement: the run checks the
/// whole list, as with no `only`.
#[test]
fn a_blank_only_runs_every_requirement() {
    let mut facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
    ]));
    assert_eq!(
        Needs::of_run(&facts.requirements, Some("   ")),
        Needs::of(&facts.requirements)
    );
    facts.board = read_board(board(100.0, 80.0, &[]));
    facts.only = Some("   ".into());
    let report = check_report(&facts);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.passed, ["req::size"]);
    assert!(report.rule_set.as_ref().unwrap().get("only").is_none());
}

/// A run of one requirement whose id no entry has checked nothing, so it
/// does not pass.
#[test]
fn a_run_of_an_id_no_entry_has_is_a_finding() {
    let mut facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
    ]));
    facts.board = read_board(board(100.0, 80.0, &[]));
    facts.only = Some("sise".into());
    let report = check_report(&facts);
    assert!(report.verdicts.is_empty());
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        ["No requirement has the id sise, so none was checked"]
    );
    assert_eq!(report.findings[0].severity, Severity::Error);
}

#[test]
fn verdicts_serialise_as_pass_fail_and_not_checked() {
    let mut facts = facts(json!([
        {"id": "fits", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "small", "kind": "board_size", "max_width_mm": 50, "max_height_mm": 80},
        {"id": "off", "kind": "erc_clean", "enabled": false},
    ]));
    facts.board = read_board(board(100.0, 80.0, &[]));
    let value = serde_json::to_value(check_report(&facts)).unwrap();
    let statuses: Vec<&str> = value["verdicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["pass", "fail", "not_checked"]);
    assert_eq!(value["verdicts"][0]["id"], "fits");
    assert!(
        value["verdicts"][0].get("evidence").is_none(),
        "empty is left out"
    );
}
