use std::collections::HashMap;

use serde_json::json;
use signex_bom::{BomRow, BomTable, PriceBook, PriceQuote, library_row_key};
use signex_types::check::{CheckReport, ERC_RUN, Finding, RequirementNote, Severity};
use signex_types::net_class::NetClass;
use signex_types::pcb::{NetDef, PcbBoard, Point};
use signex_types::project::{
    ChecklistLink, LinkResult, ProjectData, RequirementEntry, SetupProfile, merge_link_run,
    parse_project_bytes,
};

use super::*;

const PROJECT: &str = "/p/demo.snxprj";
const BOARD: &str = "/p/demo.snxpcb";

fn entries(list: serde_json::Value) -> Vec<RequirementEntry> {
    serde_json::from_value(list).expect("a list")
}

fn board(width: f64, height: f64, nets: &[&str]) -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.outline = vec![
        Point::new(10.0, 10.0),
        Point::new(10.0 + width, 10.0),
        Point::new(10.0 + width, 10.0 + height),
        Point::new(10.0, 10.0 + height),
    ];
    board.nets = nets
        .iter()
        .enumerate()
        .map(|(i, name)| NetDef {
            number: i as u32 + 1,
            name: name.to_string(),
        })
        .collect();
    board
}

fn facts(list: serde_json::Value) -> Facts {
    Facts {
        project: PROJECT.into(),
        requirements: entries(list),
        unreadable_list: false,
        erc: None,
        drc: None,
        board: Board::NotListed,
        classes: Vec::new(),
        parts: None,
        variant_parts: HashMap::new(),
        row_states: HashMap::new(),
        bom: None,
        prices: PriceBook::default(),
        rails: Ok(std::collections::BTreeMap::new()),
        warnings: Vec::new(),
        bom_warnings: Vec::new(),
        only: None,
    }
}

fn read_board(board: PcbBoard) -> Board {
    Board::Read {
        path: BOARD.into(),
        board: Box::new(board),
    }
}

fn run_report(check: &str, severities: &[Severity]) -> CheckReport {
    let findings = severities
        .iter()
        .enumerate()
        .map(|(i, severity)| Finding {
            rule: "builtin::x".into(),
            severity: *severity,
            message: format!("finding {i}"),
            evidence: json!({}),
            items: Vec::new(),
            sheet: "/p/top.snxsch".into(),
            key: format!("k{i}"),
        })
        .collect();
    CheckReport::new(
        check,
        findings,
        Vec::new(),
        Vec::new(),
        vec!["a sheet was not read".into()],
    )
}

fn row(references: &[&str], fitted: u32, library_row: Option<&str>, mpn: &str) -> BomRow {
    BomRow {
        references: references.iter().map(|r| r.to_string()).collect(),
        qty: fitted,
        fitted_qty: fitted,
        library_row: library_row.map(str::to_string),
        custom: [("MPN".to_string(), mpn.to_string())].into_iter().collect(),
        ..BomRow::default()
    }
}

fn rules(report: &CheckReport) -> Vec<&str> {
    report.findings.iter().map(|f| f.rule.as_str()).collect()
}

#[test]
fn needs_follow_the_kinds_listed() {
    let list = entries(json!([
        {"id": "a", "kind": "erc_clean"},
        {"id": "b", "kind": "board_size", "max_width_mm": 1, "max_height_mm": 1},
        {"id": "c", "kind": "rail_budget"},
    ]));
    assert_eq!(
        Needs::of(&list),
        Needs {
            erc: true,
            board: true,
            ..Needs::default()
        }
    );
}

#[test]
fn a_met_requirement_is_listed_as_passed_and_raises_nothing() {
    let mut facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
    ]));
    facts.board = read_board(board(100.0, 80.0, &[]));
    let report = check_report(&facts);
    assert_eq!(report.check, "requirements");
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.passed, ["req::size"]);
    assert_eq!(report.rule_set.as_ref().unwrap()["requirements"], 1);
}

#[test]
fn a_board_over_the_limit_fails_with_its_size_under_the_board() {
    let mut facts = facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80,
         "severity": "warning"},
    ]));
    facts.board = read_board(board(100.5, 60.0, &[]));
    let report = check_report(&facts);
    let finding = &report.findings[0];
    assert_eq!(finding.rule, "req::size");
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.sheet, BOARD);
    assert_eq!(
        finding.message,
        "The board is 100.5 x 60 mm, over the limit of 100 x 80 mm"
    );
    assert_eq!(finding.evidence["width_mm"], 100.5);
    assert_eq!(finding.evidence["kind"], "board_size");
    assert!(report.passed.is_empty());
}

#[test]
fn the_board_extent_is_the_size_board_size_measures() {
    assert_eq!(
        board_extent_mm(&read_board(board(48.5, 36.0, &[]))),
        Some((48.5, 36.0))
    );
    assert_eq!(board_extent_mm(&Board::NotListed), None);
    let mut open = board(10.0, 10.0, &[]);
    open.outline.truncate(2);
    assert_eq!(board_extent_mm(&read_board(open)), None, "no outline");
}

#[test]
fn a_board_requirement_with_no_board_is_a_finding_not_a_pass() {
    let report = check_report(&facts(json!([
        {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
        {"id": "drc", "kind": "drc_clean"},
    ])));
    assert_eq!(rules(&report), ["req::drc", "req::size"]);
    assert!(report.passed.is_empty());
}

#[test]
fn erc_clean_counts_errors_and_warnings_unless_warnings_are_allowed() {
    let mut facts = facts(json!([
        {"id": "strict", "kind": "erc_clean"},
        {"id": "loose", "kind": "erc_clean", "allow_warnings": true},
    ]));
    facts.erc = Some(Ok(run_report("erc", &[Severity::Warning, Severity::Info])));
    let report = check_report(&facts);
    assert_eq!(rules(&report), ["req::strict"]);
    assert_eq!(report.findings[0].evidence["warnings"], 1);
    assert_eq!(report.findings[0].evidence["info"], 1);
    assert_eq!(report.passed, ["req::loose"]);
    assert_eq!(report.warnings, ["ERC: a sheet was not read"]);
}

/// #3919: a DRC caution reaches the requirement report's warnings, named by
/// the run, and stays a caution, so the report is not incomplete.
#[test]
fn a_drc_caution_is_a_warning_but_not_incomplete() {
    let lowered = "DRC rule 'tight' lowers net class 'Hv' clearance 0.6 → 0.2 mm";
    let mut facts = facts(json!([{"id": "drc", "kind": "drc_clean"}]));
    let drc = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![lowered.into()],
    )
    .with_cautions(vec![lowered.into()]);
    facts.drc = Some(Ok(drc));
    let report = check_report(&facts);
    let named = format!("DRC: {lowered}");
    assert_eq!(report.warnings, std::slice::from_ref(&named));
    assert_eq!(report.cautions, std::slice::from_ref(&named));
    assert!(!report.incomplete, "{report:?}");
    // The JSON the agent reads (`check_requirements`, `check_run.rs`
    // serialises this report as it is): complete, with the caution plainly
    // in `warnings`.
    let answer = serde_json::to_value(&report).expect("serialises");
    assert_eq!(answer["incomplete"], json!(false), "{answer}");
    assert_eq!(answer["warnings"], json!([named]), "{answer}");
}

/// #3937: the Design Checklist's links read back the run names this crate
/// writes on the ERC and DRC runs' warnings; were the two to part, an ERC
/// gap would read as a gap of no run and a DRC caution would be no link's.
#[test]
fn the_checklist_links_read_the_run_names_written_here() {
    let lowered = "DRC rule 'tight' lowers net class 'Hv' clearance 0.6 → 0.2 mm";
    let mut facts = facts(json!([
        {"id": "checklist::erc", "kind": "erc_clean", "allow_warnings": true},
        {"id": "checklist::drc", "kind": "drc_clean", "allow_warnings": true},
    ]));
    facts.erc = Some(Ok(run_report("erc", &[])));
    let drc = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![lowered.into()],
    )
    .with_cautions(vec![lowered.into()]);
    facts.drc = Some(Ok(drc));
    let report = check_report(&facts);
    let (erc, drc) = (ChecklistLink::Erc, ChecklistLink::Drc);
    assert_eq!(erc.gap(&report), Some("ERC: a sheet was not read"));
    assert_eq!(drc.gap(&report), None, "{report:?}");
    assert_eq!(drc.caution_count(&report), 1);
    assert_eq!(erc.caution_count(&report), 0);
}

/// #3937 (B): this crate's own notes (a waiver with no reason) and the
/// BOM's warnings are the requirements' alone: the report stays incomplete,
/// a requirement link is incomplete, the ERC and DRC links leave them out.
#[test]
fn the_requirements_own_notes_and_bom_warnings_are_marked_as_theirs() {
    let unpriced = "The BOM of variant Lite could not be priced";
    let mut facts = facts(json!([
        {"id": "checklist::erc", "kind": "erc_clean", "allow_warnings": true},
        {"id": "REQ-1", "kind": "erc_clean", "allow_warnings": true,
         "waiver": {"reason": " "}},
    ]));
    facts.erc = Some(Ok(CheckReport::new(
        "erc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )));
    facts.bom_warnings = vec![unpriced.into()];
    let report = check_report(&facts);
    let waived = "Requirement REQ-1's waiver gives no reason, so it waives nothing";
    assert_eq!(
        report.warnings,
        [unpriced, waived],
        "the sentences as before"
    );
    assert_eq!(
        report.requirement_notes,
        [
            RequirementNote::bom(unpriced),
            RequirementNote::own(waived, Some("REQ-1"))
        ]
    );
    assert!(report.incomplete, "{report:?}");
    assert_eq!(report.made_runs, [ERC_RUN]);
    assert_eq!(ChecklistLink::Erc.gap(&report), None);
    assert_eq!(ChecklistLink::Drc.gap(&report), None);
    // REQ-1 is an ERC check: it reads no BOM, so only its own note is its.
    let req = ChecklistLink::Requirement { id: "REQ-1".into() };
    assert_eq!(req.gaps(&report), [waived]);
    // A warning the app prepared, of no known source, is every link's.
    facts.warnings = vec!["Sheet c.snxsch could not be read".into()];
    let report = check_report(&facts);
    assert_eq!(
        ChecklistLink::Erc.gap(&report),
        Some("Sheet c.snxsch could not be read")
    );
    assert_eq!(
        ChecklistLink::Drc.gap(&report),
        Some("Sheet c.snxsch could not be read")
    );
}

/// A project with nothing set, for a checklist link's result.
fn empty_project() -> ProjectData {
    let text = br#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#;
    parse_project_bytes(std::path::Path::new(PROJECT), text, |_| false).expect("a project")
}

/// An ERC run that found nothing and warned nothing.
fn clean_erc() -> Option<Result<CheckReport, String>> {
    Some(Ok(CheckReport::new(
        "erc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )))
}

/// #3937: a turned-off requirement holds up only its own link: REQ-7
/// passes, and REQ-1's link says it did not run.
#[test]
fn a_turned_off_requirement_holds_up_only_its_own_link() {
    let mut facts = facts(json!([
        {"id": "REQ-1", "kind": "erc_clean", "enabled": false},
        {"id": "REQ-7", "kind": "erc_clean", "allow_warnings": true},
    ]));
    facts.erc = clean_erc();
    let report = check_report(&facts);
    assert!(report.incomplete, "the report stays incomplete");
    let data = empty_project();
    let link = |id: &str| ChecklistLink::Requirement { id: id.into() };
    assert_eq!(
        link("REQ-7").result(&data, Some(&report)),
        LinkResult::Passes
    );
    assert_eq!(
        link("REQ-1").result(&data, Some(&report)),
        LinkResult::NotRun
    );
}

/// #3937: a waiver with no reason holds up its requirement's link; with a
/// reason added and REQ-1 run alone, the note is gone and REQ-1 passes. A
/// run of REQ-7 alone keeps REQ-1's note.
#[test]
fn a_rerun_replaces_its_requirements_notes_and_keeps_the_others() {
    let list = |reason: &str| {
        json!([
            {"id": "REQ-1", "kind": "erc_clean", "allow_warnings": true,
             "waiver": {"reason": reason}},
            {"id": "REQ-7", "kind": "erc_clean", "allow_warnings": true},
        ])
    };
    let mut all = facts(list(" "));
    all.erc = clean_erc();
    let full = check_report(&all);
    let data = empty_project();
    let link = |id: &str| ChecklistLink::Requirement { id: id.into() };
    assert_eq!(
        link("REQ-1").result(&data, Some(&full)),
        LinkResult::Incomplete
    );
    assert_eq!(link("REQ-7").result(&data, Some(&full)), LinkResult::Passes);

    let mut only_7 = facts(list(" "));
    only_7.erc = clean_erc();
    only_7.only = Some("REQ-7".into());
    let merged = merge_link_run(Some(&full), check_report(&only_7), &["REQ-7".into()]);
    assert_eq!(
        link("REQ-1").result(&data, Some(&merged)),
        LinkResult::Incomplete
    );
    assert_eq!(merged.requirement_notes.len(), 1, "REQ-1's note is kept");

    let mut only_1 = facts(list("Enclosure grew"));
    only_1.erc = clean_erc();
    only_1.only = Some("REQ-1".into());
    let merged = merge_link_run(Some(&merged), check_report(&only_1), &["REQ-1".into()]);
    assert_eq!(
        link("REQ-1").result(&data, Some(&merged)),
        LinkResult::Passes
    );
    assert!(merged.warnings.is_empty(), "{:?}", merged.warnings);
    assert!(merged.requirement_notes.is_empty());
    assert!(!merged.incomplete);
}

/// A DRC run that found nothing, with `warnings` of which `cautions` are
/// cautions.
fn drc_run(warnings: &[&str], cautions: &[&str]) -> Option<Result<CheckReport, String>> {
    let own = |list: &[&str]| -> Vec<String> { list.iter().map(|w| w.to_string()).collect() };
    let report = CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), own(warnings))
        .with_cautions(own(cautions));
    Some(Ok(report))
}

/// An `erc_clean` REQ-E and a `drc_clean` REQ-D over a read board, with an
/// ERC run that warned `erc` and a DRC run that warned `drc` (of which
/// `drc_cautions` are cautions); the report and its two links' results.
fn erc_and_drc(
    erc: &[&str],
    drc: &[&str],
    drc_cautions: &[&str],
) -> (CheckReport, LinkResult, LinkResult) {
    let mut facts = facts(json!([
        {"id": "REQ-E", "kind": "erc_clean", "allow_warnings": true},
        {"id": "REQ-D", "kind": "drc_clean", "allow_warnings": true},
    ]));
    let erc_warnings = erc.iter().map(|w| w.to_string()).collect();
    facts.erc = Some(Ok(CheckReport::new(
        "erc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        erc_warnings,
    )));
    facts.drc = drc_run(drc, drc_cautions);
    facts.board = read_board(board(10.0, 10.0, &[]));
    let report = check_report(&facts);
    let data = empty_project();
    let result =
        |id: &str| ChecklistLink::Requirement { id: id.into() }.result(&data, Some(&report));
    let (e, d) = (result("REQ-E"), result("REQ-D"));
    (report, e, d)
}

/// #3937 (round 4): a requirement reads only the runs its kind uses. A DRC
/// gap leaves the `erc_clean` requirement passing and the `drc_clean` one
/// incomplete, and an ERC gap the other way round.
#[test]
fn a_requirement_is_held_up_only_by_the_runs_it_uses() {
    let (_, erc_req, drc_req) = erc_and_drc(&[], &["rule 'hv' was not applied"], &[]);
    assert_eq!(erc_req, LinkResult::Passes, "a DRC gap is not REQ-E's");
    assert_eq!(drc_req, LinkResult::Incomplete);
    let (_, erc_req, drc_req) = erc_and_drc(&["sheet b.snxsch could not be read"], &[], &[]);
    assert_eq!(erc_req, LinkResult::Incomplete);
    assert_eq!(drc_req, LinkResult::Passes, "an ERC gap is not REQ-D's");
}

/// #3937 (round 4): a DRC caution is counted on the `drc_clean`
/// requirement's link, not on the `erc_clean` one's; a requirement the
/// report says nothing of counts every caution and reads every gap.
#[test]
fn a_run_caution_is_counted_only_for_the_requirements_that_use_the_run() {
    let lowered = "rule 'tight' lowers net class 'Hv' clearance";
    let (report, erc_req, drc_req) = erc_and_drc(&[], &[lowered], &[lowered]);
    assert_eq!((erc_req, drc_req), (LinkResult::Passes, LinkResult::Passes));
    let link = |id: &str| ChecklistLink::Requirement { id: id.into() };
    assert_eq!(link("REQ-D").warning_count(drc_req, &report), 1);
    assert_eq!(link("REQ-E").warning_count(erc_req, &report), 0);
    assert_eq!(link("REQ-X").caution_count(&report), 1, "said nothing of");

    let (report, _, _) = erc_and_drc(
        &["sheet b.snxsch could not be read"],
        &["rule 'hv' was not applied"],
        &[],
    );
    assert_eq!(link("REQ-X").gaps(&report).len(), 2, "said nothing of");
}

#[test]
fn a_run_that_did_not_finish_fails_its_requirement() {
    let mut facts = facts(json!([{"id": "erc", "kind": "erc_clean"}]));
    facts.erc = Some(Err("the root sheet is missing".into()));
    let report = check_report(&facts);
    assert_eq!(
        report.findings[0].message,
        "The ERC run did not finish: the root sheet is missing"
    );
}

#[test]
fn drc_clean_is_filed_under_the_board() {
    let mut facts = facts(json!([{"id": "drc", "kind": "drc_clean"}]));
    facts.board = read_board(board(10.0, 10.0, &[]));
    facts.drc = Some(Ok(run_report("drc", &[Severity::Error])));
    let report = check_report(&facts);
    assert_eq!(report.findings[0].sheet, BOARD);
    assert_eq!(report.findings[0].evidence["errors"], 1);
}

#[test]
fn net_class_reports_each_net_outside_the_class_and_a_class_under_its_minimum() {
    let mut facts = facts(json!([
        {"id": "usb", "kind": "net_class", "nets": "USB_*", "class": "USB",
         "min_trace_width_mm": 0.2, "min_clearance_mm": 0.1},
    ]));
    facts.board = read_board(board(10.0, 10.0, &["USB_DP", "USB_DM", "GND"]));
    let mut usb = NetClass::named("USB");
    usb.nets = vec!["USB_DP".into()];
    usb.trace_width = 0.15;
    usb.clearance = 0.1;
    facts.classes = vec![usb];
    let report = check_report(&facts);
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Class USB sets a track width of 0.15 mm, under 0.2 mm",
            "Net USB_DM is in no class, not USB",
        ]
    );
}

/// Two classes may share a name; each net's minimums come from the class
/// that matched it, not from the first class of that name.
#[test]
fn net_class_checks_the_class_that_matched_when_names_repeat() {
    let mut facts = facts(json!([
        {"id": "pwr", "kind": "net_class", "nets": "VBUS", "class": "Power",
         "min_trace_width_mm": 0.5},
    ]));
    facts.board = read_board(board(10.0, 10.0, &["VBUS"]));
    let mut first = NetClass::named("Power");
    first.nets = vec!["VCC".into()];
    first.trace_width = 0.8;
    let mut second = NetClass::named("Power");
    second.nets = vec!["VBUS".into()];
    second.trace_width = 0.2;
    facts.classes = vec![first, second];
    let report = check_report(&facts);
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Class Power sets a track width of 0.2 mm, under 0.5 mm"]
    );
}

#[test]
fn net_class_with_no_matching_net_or_an_unknown_class_is_a_finding() {
    let mut facts = facts(json!([
        {"id": "can", "kind": "net_class", "nets": "CAN_*", "min_clearance_mm": 0.2},
        {"id": "pwr", "kind": "net_class", "nets": "*", "class": "Power"},
    ]));
    facts.board = read_board(board(10.0, 10.0, &["GND"]));
    let report = check_report(&facts);
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "No net of the board matches CAN_*",
            "The project has no net class Power",
        ]
    );
}

#[test]
fn parts_state_names_each_part_outside_the_allowed_states() {
    let mut facts = facts(json!([
        {"id": "parts", "kind": "parts_state", "states": ["released", "deprecated"]},
    ]));
    let released = library_row_key("lib", "r1");
    let draft = library_row_key("lib", "r2");
    facts.row_states = [
        (released.clone(), "released".to_string()),
        (draft.clone(), "draft".to_string()),
    ]
    .into_iter()
    .collect();
    facts.parts = Some(Ok(BomTable {
        rows: vec![
            row(&["R1"], 1, Some(&released), ""),
            row(&["R2"], 1, Some(&draft), ""),
            row(&["R3"], 1, None, ""),
            row(&["R4"], 1, Some("other/r9"), ""),
        ],
        metadata: Default::default(),
    }));
    let report = check_report(&facts);
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "R2 is draft, not released, deprecated",
            "R3 was not placed from a library row",
            "R4's library row is in no open library",
        ]
    );
    let keys: std::collections::HashSet<&str> =
        report.findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys.len(), 3, "each part has a key of its own");
}

/// Mockup row 38: a failed `parts_state` card counts parts, not BOM lines,
/// so a line grouping C1 and C2 counts twice on both sides of "of".
#[test]
fn a_parts_shortfall_counts_parts_not_bom_lines() {
    let mut parts = facts(json!([
        {"id": "parts", "kind": "parts_state", "states": ["released", "deprecated"]},
    ]));
    let released = library_row_key("lib", "r1");
    let draft = library_row_key("lib", "r2");
    parts.row_states = [
        (released.clone(), "released".to_string()),
        (draft.clone(), "draft".to_string()),
    ]
    .into_iter()
    .collect();
    parts.parts = Some(Ok(BomTable {
        rows: vec![
            row(&["R1"], 1, Some(&released), ""),
            row(&["C1", "C2"], 2, Some(&draft), ""),
            row(&["R3"], 1, None, ""),
            row(&["R4"], 1, Some("other/r9"), ""),
        ],
        metadata: Default::default(),
    }));
    let report = check_report(&parts);
    let found: Vec<&Finding> = report.findings.iter().collect();
    let grouped = found
        .iter()
        .find(|f| f.evidence["designator"] == json!("C1,C2"))
        .expect("the grouped line's finding");
    assert_eq!(grouped.evidence["count"], json!(2));
    assert_eq!(grouped.evidence["parts"], json!(5));
    let miss = |designator: &str, count, problem| PartMiss {
        designator: designator.into(),
        count,
        problem,
    };
    assert_eq!(
        parts_shortfall(&found),
        Some(PartsShortfall {
            missed: 4,
            of: 5,
            allowed: vec!["released".into(), "deprecated".into()],
            lines: vec![
                miss("C1,C2", 2, PartProblem::State("draft".into())),
                miss("R3", 1, PartProblem::Unplaced),
                miss("R4", 1, PartProblem::NoLibrary),
            ],
            fitted_only: true,
        })
    );
    assert_eq!(parts_shortfall(&[]), None);
}

/// Library rows `released` and `draft`, and a BOM of R1 (released,
/// fitted), R2 (draft, fitted) and R3 (draft, not fitted).
fn variant_facts(list: serde_json::Value) -> (Facts, BomTable) {
    let mut facts = facts(list);
    let released = library_row_key("lib", "r1");
    let draft = library_row_key("lib", "r2");
    facts.row_states = [
        (released.clone(), "released".to_string()),
        (draft.clone(), "draft".to_string()),
    ]
    .into_iter()
    .collect();
    let mut not_fitted = row(&["R3"], 0, Some(&draft), "");
    not_fitted.qty = 1;
    not_fitted.not_fitted_qty = 1;
    let table = BomTable {
        rows: vec![
            row(&["R1"], 1, Some(&released), ""),
            row(&["R2"], 1, Some(&draft), ""),
            not_fitted,
        ],
        metadata: Default::default(),
    };
    (facts, table)
}

fn designators(report: &CheckReport) -> Vec<String> {
    report
        .findings
        .iter()
        .map(|f| f.evidence["designator"].as_str().unwrap_or("").to_string())
        .collect()
}

/// #2686: Fitted parts only (the default) leaves out a part its variant
/// does not fit and counts only the fitted parts; off, every listed part is
/// checked.
#[test]
fn fitted_parts_only_skips_the_parts_not_fitted() {
    let (mut all, table) = variant_facts(json!([
        {"id": "parts", "kind": "parts_state", "fitted_only": false},
    ]));
    all.parts = Some(Ok(table.clone()));
    let report = check_report(&all);
    assert_eq!(designators(&report), ["R2", "R3"]);
    assert_eq!(report.findings[0].evidence["parts"], json!(3));
    assert_eq!(report.findings[0].evidence["fitted_only"], json!(false));

    let (mut fitted, _) = variant_facts(json!([
        {"id": "parts", "kind": "parts_state"},
    ]));
    fitted.parts = Some(Ok(table));
    let report = check_report(&fitted);
    assert_eq!(designators(&report), ["R2"]);
    assert_eq!(report.findings[0].evidence["parts"], json!(2));
    assert_eq!(report.findings[0].evidence["fitted_only"], json!(true));
    let found: Vec<&Finding> = report.findings.iter().collect();
    let shortfall = parts_shortfall(&found).expect("a shortfall");
    assert!(shortfall.fitted_only);
    assert_eq!((shortfall.missed, shortfall.of), (1, 2));
}

/// #2686: a requirement naming a variant checks that variant's BOM, not
/// the active one; a variant whose BOM was not built is not checked.
#[test]
fn a_named_variant_checks_its_own_bom() {
    let list = json!([
        {"id": "active", "kind": "parts_state"},
        {"id": "lite", "kind": "parts_state", "variant": " Lite "},
        {"id": "gone", "kind": "parts_state", "variant": "Gone"},
    ]);
    let (mut facts, table) = variant_facts(list);
    facts.parts = Some(Ok(BomTable {
        rows: table.rows[..1].to_vec(),
        metadata: Default::default(),
    }));
    facts
        .variant_parts
        .insert(variant_key("lite"), Ok(table.clone()));
    facts.variant_parts.insert(
        variant_key("gone"),
        Err("the project has no variant `Gone`".into()),
    );
    let report = check_report(&facts);
    assert!(report.passed.contains(&"req::active".to_string()));
    let lite: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.rule == "req::lite")
        .collect();
    assert_eq!(lite.len(), 1, "R2 in Lite's BOM; R3 is not fitted");
    assert_eq!(lite[0].evidence["designator"], json!("R2"));
    assert_eq!(lite[0].evidence["variant"], json!("Lite"));
    let gone: Vec<&str> = report
        .findings
        .iter()
        .filter(|f| f.rule == "req::gone")
        .map(|f| f.message.as_str())
        .collect();
    assert_eq!(
        gone,
        ["The parts could not be listed: the project has no variant `Gone`"]
    );
}

/// #2686: the app builds one BOM per variant the switched-on Part
/// lifecycle requirements name, each name once whatever its case.
#[test]
fn part_variants_lists_each_named_variant_once() {
    let list = entries(json!([
        {"id": "a", "kind": "parts_state", "variant": "Lite"},
        {"id": "b", "kind": "parts_state", "variant": " lite"},
        {"id": "c", "kind": "parts_state"},
        {"id": "d", "kind": "parts_state", "variant": "Base"},
        {"id": "e", "kind": "parts_state", "variant": "Pro", "enabled": false},
        {"id": "f", "kind": "erc_clean"},
    ]));
    assert_eq!(part_variants(&list), ["Lite", "Base"]);
    assert_eq!(variant_key(" LiTe "), "lite");
}

/// Findings that are not per-part ones are no parts shortfall; the card
/// reads their messages instead.
#[test]
fn net_class_findings_are_no_parts_shortfall() {
    let mut nets = facts(json!([
        {"id": "usb", "kind": "net_class", "nets": "USB_*", "class": "USB",
         "min_trace_width_mm": 0.2},
    ]));
    nets.board = read_board(board(10.0, 10.0, &["USB_DP", "USB_DM", "GND"]));
    let mut usb = NetClass::named("USB");
    usb.nets = vec!["USB_DP".into()];
    usb.trace_width = 0.15;
    nets.classes = vec![usb];
    let report = check_report(&nets);
    let found: Vec<&Finding> = report.findings.iter().collect();
    assert_eq!(found.len(), 2, "two misses of one requirement");
    assert_eq!(parts_shortfall(&found), None);
}

#[test]
fn an_unknown_lifecycle_state_is_not_checked() {
    let mut facts = facts(json!([
        {"id": "parts", "kind": "parts_state", "states": ["approved"]},
    ]));
    facts.parts = Some(Ok(BomTable::default()));
    let report = check_report(&facts);
    assert!(report.findings[0].message.contains("approved"));
    assert!(report.passed.is_empty());
}

fn quote(currency: &str, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: "D".into(),
        currency: currency.into(),
        stock: None,
        breaks: breaks.to_vec(),
        age: "1 d ago".into(),
    }
}

#[test]
fn bom_cost_prices_each_line_at_the_build_quantity() {
    let list = |max: f64| {
        json!([{"id": "cost", "kind": "bom_cost", "quantity": 100, "currency": "USD",
                "max_unit_cost": max}])
    };
    let make = |max: f64| {
        let mut facts = facts(list(max));
        facts.bom = Some(Ok(BomTable {
            rows: vec![row(&["R1", "R2"], 2, None, "RC0603")],
            metadata: Default::default(),
        }));
        facts.prices.by_mpn.insert(
            "RC0603".into(),
            vec![quote("USD", &[(1, 0.10), (100, 0.02)])],
        );
        facts
    };
    // 2 per board x 100 boards = 200 at 0.02 = 4.00, so 0.04 per board.
    assert_eq!(check_report(&make(0.04)).passed, ["req::cost"]);
    let over = check_report(&make(0.03));
    assert_eq!(over.findings[0].evidence["unit_cost"], 0.04);
    assert_eq!(
        over.findings[0].message,
        "The BOM costs 0.04 USD per board for 100 boards, over the budget of 0.03 USD"
    );
}

#[test]
fn a_line_without_a_price_in_the_currency_makes_the_cost_unknown() {
    let mut facts = facts(json!([
        {"id": "cost", "kind": "bom_cost", "quantity": 10, "currency": "USD", "max_unit_cost": 100},
    ]));
    facts.bom = Some(Ok(BomTable {
        rows: vec![
            row(&["R1"], 1, None, "A"),
            row(&["C1"], 1, None, "B"),
            row(&["U1"], 0, None, "C"),
        ],
        metadata: Default::default(),
    }));
    facts
        .prices
        .by_mpn
        .insert("B".into(), vec![quote("EUR", &[(1, 1.0)])]);
    let report = check_report(&facts);
    let finding = &report.findings[0];
    assert_eq!(
        finding.message,
        "The BOM cost is not known: 2 line(s) have no cached price in USD"
    );
    assert_eq!(finding.evidence["missing"], json!(["R1"]));
    assert_eq!(
        finding.evidence["other_currency"],
        json!([{"line": "C1", "currency": "EUR"}])
    );
}

#[test]
fn an_unreadable_or_repeated_entry_is_reported_as_not_checked() {
    let report = check_report(&facts(json!([
        {"id": "rails", "kind": "rail_budget"},
        {"kind": "erc_clean"},
        {"id": "size", "kind": "board_size", "max_width_mm": 1, "max_height_mm": 1},
        {"id": "size", "kind": "erc_clean"},
    ])));
    let rules = rules(&report);
    assert!(rules.contains(&"req::rails"), "{rules:?}");
    assert!(rules.contains(&"req::#2"), "{rules:?}");
    assert_eq!(rules.iter().filter(|r| **r == "req::size").count(), 2);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.message.contains("uses an id an earlier requirement has"))
    );
}

#[test]
fn a_repeated_id_never_leaves_its_rule_passed() {
    // The first `a` passes on its own; a readable or an unreadable repeat
    // takes it back out of `passed`, in either order.
    for list in [
        json!([
            {"id": "a", "kind": "erc_clean"},
            {"id": "a", "kind": "board_size", "max_width_mm": 1, "max_height_mm": 1},
        ]),
        json!([
            {"id": "a", "kind": "erc_clean"},
            {"id": "a", "kind": "rail_budget"},
        ]),
        json!([
            {"id": "a", "kind": "rail_budget"},
            {"id": "a", "kind": "erc_clean"},
        ]),
    ] {
        let mut facts = facts(list.clone());
        facts.erc = Some(Ok(run_report("erc", &[])));
        let report = check_report(&facts);
        assert!(report.passed.is_empty(), "{list}: {:?}", report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.rule == "req::a" && f.message.contains("uses an id an earlier")),
            "{list}"
        );
    }
}

#[test]
fn unreadable_entries_with_one_id_keep_apart_keys() {
    let report = check_report(&facts(json!([
        {"id": "x", "kind": "rail_budget"},
        {"id": "x", "kind": "rail_budget", "rail": "3V3"},
    ])));
    let keys = report.keys();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn a_list_that_cannot_be_read_and_an_empty_list_say_so() {
    let mut unreadable = facts(json!([]));
    unreadable.unreadable_list = true;
    assert_eq!(rules(&check_report(&unreadable)), ["req::requirements"]);
    let empty = check_report(&facts(json!([])));
    assert!(empty.findings.is_empty());
    assert_eq!(empty.warnings, ["The project lists no requirements"]);
}

#[test]
fn keys_hold_across_runs_whatever_was_measured() {
    let run = |width: f64| {
        let mut facts = facts(json!([
            {"id": "size", "kind": "board_size", "max_width_mm": 10, "max_height_mm": 10},
        ]));
        facts.board = read_board(board(width, 5.0, &[]));
        check_report(&facts).keys()
    };
    assert_eq!(run(12.0), run(14.0));
}

#[test]
fn a_turned_off_requirement_is_not_checked_needs_nothing_and_says_so() {
    let mut facts = facts(json!([
        {"id": "erc", "kind": "erc_clean", "enabled": false},
        {"id": "size", "kind": "board_size", "max_width_mm": 10, "max_height_mm": 10,
         "enabled": false},
        {"id": "size", "kind": "board_size", "max_width_mm": 10, "max_height_mm": 10},
    ]));
    assert_eq!(
        Needs::of(&facts.requirements),
        Needs {
            board: true,
            ..Needs::default()
        }
    );
    facts.board = read_board(board(5.0, 5.0, &[]));
    let report = check_report(&facts);
    // Its id is still taken: the second `size` is a finding, never a pass.
    assert_eq!(rules(&report), ["req::size"]);
    assert!(report.passed.is_empty(), "{:?}", report.passed);
    assert!(
        report
            .warnings
            .contains(&"Requirement erc is turned off, so it was not checked".to_string()),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_layer_count_passes_within_its_limits_and_says_the_count_when_not() {
    let list = json!([
        {"id": "two_to_four", "kind": "layer_count", "min_layers": 2, "max_layers": 4},
        {"id": "six_up", "kind": "layer_count", "min_layers": 6},
        {"id": "upside_down", "kind": "layer_count", "min_layers": 4, "max_layers": 2},
    ]);
    let mut facts = facts(list);
    assert_eq!(
        Needs::of(&facts.requirements),
        Needs {
            board: true,
            ..Needs::default()
        }
    );
    facts.board = read_board(SetupProfile::Custom.pcb(4).new_board());
    let report = check_report(&facts);
    assert_eq!(report.passed, ["req::two_to_four"]);
    let under = report
        .findings
        .iter()
        .find(|f| f.rule == "req::six_up")
        .expect("a finding");
    assert_eq!(under.evidence["count"], json!(4));
    assert_eq!(under.evidence["min_layers"], json!(6));
    assert_eq!(under.sheet, BOARD);
    assert!(rules(&report).contains(&"req::upside_down"));

    let mut no_board = facts.clone();
    no_board.board = Board::NotListed;
    assert!(
        check_report(&no_board).passed.is_empty(),
        "no board is no pass"
    );
}

#[test]
fn a_rail_budget_passes_on_one_project_and_fails_on_another() {
    let list = json!([
        {"id": "core", "kind": "rail_budget", "net": "+1V8", "voltage": 1.8,
         "margin_percent": 20},
    ]);
    let rail = |load: &str| {
        let mut facts = facts(list.clone());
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
    let met = rail("0.3");
    assert_eq!(met.passed, ["req::core"]);
    assert!(met.findings.is_empty(), "{:?}", met.findings);
    let over = rail("450mA");
    assert!(over.passed.is_empty());
    assert_eq!(rules(&over), ["req::core"]);
    let evidence = &over.findings[0].evidence;
    assert_eq!(evidence["kind"], "rail_budget");
    assert_eq!(evidence["rail"]["net"], "+1V8");
    assert_eq!(evidence["rail"]["loads"][0]["designator"], "U2");
    assert_eq!(rail("450mA").keys(), rail("480mA").keys(), "the key holds");
}

#[test]
fn a_length_drops_trailing_zeros_and_a_bare_minus() {
    assert_eq!(mm(48.5), "48.5");
    assert_eq!(mm(36.0), "36");
    assert_eq!(mm(-0.0001), "0");
}

mod verdicts;
