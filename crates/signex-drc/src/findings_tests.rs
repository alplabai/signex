//! #2199 (decisions 6817821301, 6818011610): DRC findings in the shared
//! check shape, their severities from the resolved rule model.

use std::collections::BTreeMap;

use serde_json::{Map, json};
use signex_i18n::{I18n, Translatable};
use signex_types::check::{CheckReport, Severity};
use signex_types::pcb::{PadType, PcbBoard, PcbSetup, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbKeepout};
use signex_types::project::DrcRuleSet;
use signex_types::sketch::attr::KeepoutKinds;

use super::findings::{DRC_CHECK, check_report};
use super::tests::{board, footprint, id, pad, track, via};
use super::*;

const BOARD: &str = "/p/board.snxpcb";
const RULE: i64 = 200_000;

fn names() -> BTreeMap<u32, String> {
    BTreeMap::from([(1, "GND".to_string()), (2, "VCC".to_string())])
}

/// Tracks of nets 1 and 2 on top copper, `pitch` mm apart centre to centre,
/// starting at `x` mm.
fn pair(x: f64, pitch: f64) -> PcbBoard {
    board(
        vec![],
        vec![
            track(1, (x, 0.0), (x + 10.0, 0.0), 1, "TopCopper"),
            track(2, (x, pitch), (x + 10.0, pitch), 2, "TopCopper"),
        ],
        vec![],
    )
}

fn checked_with(b: &PcbBoard, rules: &DrcRules) -> CheckReport {
    check_report(
        &run(b, rules),
        b,
        &names(),
        BOARD,
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    )
}

fn checked(b: &PcbBoard) -> CheckReport {
    checked_with(b, &DrcRules::new(RULE))
}

#[test]
fn a_clearance_finding_carries_the_shared_fields_and_drc_evidence() {
    let b = pair(0.0, 0.4);
    let report = checked(&b);
    let waiver_key = crate::waiver_key(&run(&b, &DrcRules::new(RULE)).violations[0]);
    assert_eq!(report.check, DRC_CHECK);
    assert_eq!(report.findings.len(), 1, "{report:?}");
    let f = &report.findings[0];
    assert_eq!(f.rule, "builtin::clearance");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.sheet, BOARD);
    assert_eq!(f.items, [id(2001).to_string(), id(2002).to_string()]);
    assert_eq!(f.key.len(), 32);
    assert_eq!(
        f.message, "clearance 0.15 mm, needs 0.2 mm, GND / VCC",
        "{f:?}"
    );
    assert_eq!(
        f.evidence,
        json!({
            "nets": ["GND", "VCC"],
            "layers": ["TopCopper"],
            // The edit frame: from the default origin (the model's zero), Y up.
            "at": [0.0, -0.2],
            "measured_nm": 150_000,
            "required_nm": 200_000,
            "waiver_key": waiver_key,
            "rule_source": "board_setup",
        })
    );
    assert!(report.waived.is_empty() && report.lapsed.is_empty());
}

#[test]
fn a_short_and_an_unconnected_link_are_findings_of_their_rules() {
    let short = checked(&pair(0.0, 0.1));
    assert_eq!(short.findings[0].rule, "builtin::short");
    assert_eq!(short.findings[0].message, "short, GND / VCC");
    assert_eq!(short.findings[0].evidence["measured_nm"], 0);

    let fp = footprint(
        1,
        vec![
            pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper"),
            pad(2, (10.0, 0.0), 1, PadType::Smd, "TopCopper"),
        ],
    );
    let open = checked(&board(vec![fp], vec![], vec![]));
    let f = &open.findings[0];
    assert_eq!(f.rule, "builtin::unconnected");
    assert_eq!(f.severity, Severity::Warning);
    assert_eq!(f.message, "link of 10 mm not routed, GND / GND");
    assert_eq!(
        f.items,
        [
            format!("{}/{}", id(1001), id(1)),
            format!("{}/{}", id(1001), id(2))
        ]
    );
    assert_eq!(f.evidence["layers"], json!([]));
    assert!(f.evidence.get("rule_source").is_none(), "{}", f.evidence);
}

#[test]
fn a_keepout_finding_names_its_keepout() {
    let mut b = board(
        vec![],
        vec![track(1, (15.0, 25.0), (35.0, 25.0), 0, "TopCopper")],
        vec![],
    );
    let corners = [(20.0, 20.0), (30.0, 20.0), (30.0, 30.0), (20.0, 30.0)];
    b.sketch = Some(BoardSketch {
        keepouts: vec![PcbKeepout {
            uuid: id(0x900),
            boundary: corners.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            layers: vec![PcbLayer::Copper(CopperLayer::Top)],
            forbids: KeepoutKinds {
                no_routing: true,
                ..KeepoutKinds::default()
            },
        }],
        ..BoardSketch::default()
    });
    let report = checked(&b);
    let f = &report.findings[0];
    assert_eq!(f.rule, "builtin::keepout");
    assert_eq!(f.evidence["keepout"], id(0x900).to_string());
    assert_eq!(f.evidence["nets"], json!(["net 0", "net 0"]));
}

/// A written rule's finding carries `user::<name>` and the rule's severity.
#[test]
fn a_finding_of_a_written_rule_carries_its_id_and_severity() {
    let rule = |name: &str, severity, limit| UserRule {
        name: name.into(),
        severity,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![limit],
    };
    let b = pair(0.0, 1.0);
    let rules = DrcRules::new(RULE).with_user_rules(
        &b,
        &[],
        [
            rule("wide", Severity::Warning, Limit::MinClearance(900_000)),
            rule("thick", Severity::Info, Limit::MinTrackWidth(300_000)),
        ],
    );
    let report = checked_with(&b, &rules);
    let of = |id: &str| {
        report
            .findings
            .iter()
            .filter(|f| f.rule == id)
            .map(|f| (f.severity, f.evidence["rule_source"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(of("user::wide"), [(Severity::Warning, json!("written"))]);
    assert_eq!(of("user::thick").len(), 2, "{report:?}");
    assert!(of("user::thick").iter().all(|(s, _)| *s == Severity::Info));
}

/// A layer severity overrides the built-in default; `off` drops the
/// finding, as a rule switched off reports nothing.
#[test]
fn a_finding_takes_the_resolved_severity_and_off_reports_nothing() {
    let layer = |id: &str, sev: &str| DrcRuleSet {
        severity: BTreeMap::from([(id.to_string(), sev.to_string())]),
        ..DrcRuleSet::default()
    };
    let mut rules = DrcRules::new(RULE);
    rules.severities = resolve_severities(Some(&layer("builtin::clearance", "info")), None);
    let report = checked_with(&pair(0.0, 0.4), &rules);
    assert_eq!(report.findings[0].severity, Severity::Info);

    rules.severities = resolve_severities(None, Some(&layer("builtin::clearance", "off")));
    let report = checked_with(&pair(0.0, 0.4), &rules);
    assert!(report.findings.is_empty(), "{report:?}");
}

#[test]
fn a_net_class_clearance_is_named_as_the_rule_source() {
    let mut rules = DrcRules::new(RULE);
    rules.net_clearance.insert(2, 500_000);
    let report = checked_with(&pair(0.0, 0.6), &rules);
    assert_eq!(report.findings[0].evidence["rule_source"], "net_class");
    rules.net_clearance.clear();
    rules.from_default = true;
    let report = checked_with(&pair(0.0, 0.4), &rules);
    assert_eq!(report.findings[0].evidence["rule_source"], "default");
}

#[test]
fn a_finding_keeps_its_key_when_its_items_move() {
    let here = checked(&pair(0.0, 0.4));
    let moved = checked(&pair(40.0, 0.35));
    assert_ne!(here.findings[0].evidence, moved.findings[0].evidence);
    assert_eq!(here.keys(), moved.keys());
    // Another board file, another key.
    let elsewhere = check_report(
        &run(&pair(0.0, 0.4), &DrcRules::new(RULE)),
        &pair(0.0, 0.4),
        &names(),
        "/p/other.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    assert_ne!(here.keys(), elsewhere.keys());
    // Another rule over the same items, another key.
    let short = checked(&pair(0.0, 0.1));
    assert_ne!(here.keys(), short.keys());
}

#[test]
fn a_keepout_is_part_of_the_key() {
    let fenced = |keepout: u128| {
        let mut b = board(
            vec![],
            vec![track(1, (15.0, 25.0), (35.0, 25.0), 0, "TopCopper")],
            vec![],
        );
        let corners = [(20.0, 20.0), (30.0, 20.0), (30.0, 30.0), (20.0, 30.0)];
        b.sketch = Some(BoardSketch {
            keepouts: vec![PcbKeepout {
                uuid: id(keepout),
                boundary: corners.iter().map(|&(x, y)| Point::new(x, y)).collect(),
                layers: vec![PcbLayer::Copper(CopperLayer::Top)],
                forbids: KeepoutKinds {
                    no_routing: true,
                    ..KeepoutKinds::default()
                },
            }],
            ..BoardSketch::default()
        });
        checked(&b).keys()
    };
    assert_ne!(fenced(0x900), fenced(0x901));
}

/// A key as the finding's own hash: 32 hex digits, no repeat number.
fn is_own_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Keys go into stored baselines: a built-in rule's key is pinned, so a
/// change to the key's inputs that moves it shows up here.
#[test]
fn a_builtin_rule_key_is_pinned() {
    let report = checked(&pair(0.0, 0.4));
    assert_eq!(report.keys(), ["a1edfcc89aeb52cc0eae1957b188d2c9"]);
}

/// The kind is part of a written rule's key: one rule with two via limits
/// gives a via under both two findings with two keys of their own, so a
/// baseline tells which limit was fixed.
#[test]
fn a_via_under_two_limits_of_one_rule_has_two_own_keys() {
    // The via is 0.6 mm across with a 0.3 mm drill.
    let b = board(vec![], vec![], vec![via(1, (0.0, 0.0), 1)]);
    let rule = UserRule {
        name: "vias".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinViaDiameter(800_000), Limit::MinViaDrill(400_000)],
    };
    let rules = DrcRules::new(RULE).with_user_rules(&b, &[], [rule]);
    let report = checked_with(&b, &rules);
    let keys = report.keys();
    assert_eq!(keys.len(), 2, "{report:?}");
    assert!(keys.iter().all(|k| is_own_key(k)), "{keys:?}");
}

/// The items are part of the key: two findings of one rule on one board
/// have two keys of their own, not one key and its repeat (`#2`).
#[test]
fn two_findings_of_one_rule_have_two_keys() {
    let b = board(
        vec![],
        vec![
            track(1, (0.0, 0.0), (10.0, 0.0), 1, "TopCopper"),
            track(2, (0.0, 0.4), (10.0, 0.4), 2, "TopCopper"),
            track(3, (50.0, 0.0), (60.0, 0.0), 1, "TopCopper"),
            track(4, (50.0, 0.4), (60.0, 0.4), 2, "TopCopper"),
        ],
        vec![],
    );
    let report = checked(&b);
    let keys = report.keys();
    assert_eq!(keys.len(), 2, "{report:?}");
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.rule == "builtin::clearance"),
        "{report:?}"
    );
    assert!(keys.iter().all(|k| is_own_key(k)), "{keys:?}");
    assert_ne!(keys[0], keys[1]);
}

/// A finding that names no item (an unconnected link with no pad at
/// either end) is keyed by its message, as ERC keys one: two such links
/// have two keys of their own.
#[test]
fn findings_that_name_no_item_are_keyed_by_their_message() {
    let link = |net: u32, length: i64| Violation {
        kind: ViolationKind::Unconnected,
        items: Vec::new(),
        nets: (net, net),
        layers: 0,
        at: pcb_geom::PointNm::new(0, 0),
        measured_nm: length,
        required_nm: 0,
        keepout: None,
        rule: None,
        length_group: None,
        courtyard: None,
    };
    let report = DrcReport {
        rules: DrcRules::new(RULE),
        violations: vec![link(1, 1_000_000), link(2, 3_000_000)],
        skipped: Vec::new(),
        skipped_keepouts: Vec::new(),
        skipped_drawings: Vec::new(),
        edge_unchecked: None,
        failed_fills: Vec::new(),
        unbuildable_pads: Vec::new(),
        unbuildable_openings: Vec::new(),
        unmeasured_lengths: Vec::new(),
        pending_strings: 0,
        mask_strings: Vec::new(),
        stale_stock_lands: Vec::new(),
        source_fills: Vec::new(),
        unknown_layers: Vec::new(),
    };
    let empty = board(vec![], vec![], vec![]);
    let checked = check_report(
        &report,
        &empty,
        &names(),
        BOARD,
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let keys = checked.keys();
    assert_eq!(keys.len(), 2, "{checked:?}");
    assert!(keys.iter().all(|k| is_own_key(k)), "{keys:?}");
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn an_item_that_could_not_be_checked_is_a_warning() {
    let mut bad = track(1, (0.0, 0.0), (1.0, 0.0), 1, "TopCopper");
    bad.start = Point::new(f64::NAN, 0.0);
    let b = board(vec![], vec![bad], vec![]);
    let report = check_report(
        &run(&b, &DrcRules::new(RULE)),
        &b,
        &names(),
        BOARD,
        vec!["first".into()],
        Map::new(),
        &*I18n::en_us(),
    );
    assert_eq!(report.warnings.len(), 2, "{:?}", report.warnings);
    assert_eq!(report.warnings[0], "first");
    assert!(
        report.warnings[1].starts_with(&format!("DRC: track {} could not be checked: ", id(2001))),
        "{:?}",
        report.warnings
    );
}

#[test]
fn what_the_rule_text_said_is_a_warning() {
    let mut rules = DrcRules::new(RULE);
    rules.notes = vec![Translatable::legacy_english("note one")];
    rules.remarks = vec![Translatable::legacy_english("remark one")];
    rules.texts_not_applied = 1;
    rules.rules_not_applied = 2;
    rules.severities = resolve_severities(
        Some(&DrcRuleSet {
            severity: BTreeMap::from([("builtin::nope".to_string(), "error".to_string())]),
            ..DrcRuleSet::default()
        }),
        None,
    );
    rules.from_default = true;
    let b = board(vec![], vec![], vec![]);
    let report = checked_with(&b, &rules);
    // #3919: a remark is info, not a warning; the run still says it.
    let said = super::tests::en_us(&super::findings::run_notes(&run(&b, &rules)));
    assert!(said.iter().any(|note| note == "remark one"), "{said:?}");
    assert_eq!(
        report.warnings,
        [
            "DRC rules: ignoring unrecognised entry (severity builtin::nope = error)",
            "note one",
            "DRC rules: the rule text was not applied (syntax error)",
            "DRC rules: 2 written rule(s) not applied",
            "DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup.",
        ]
    );
}

#[test]
fn the_rule_set_says_the_clearance_the_run_used() {
    let mut b = pair(0.0, 1.0);
    b.setup = Some(PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.3,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    });
    let rules = DrcRules::for_board(&b, &[]).unwrap();
    let mut given = Map::new();
    given.insert("source".into(), json!("machine"));
    let report = check_report(
        &run(&b, &rules),
        &b,
        &names(),
        BOARD,
        Vec::new(),
        given,
        &*I18n::en_us(),
    );
    assert_eq!(
        report.rule_set,
        Some(json!({"source": "machine", "clearance_nm": 300_000, "from_default": false}))
    );
}

#[test]
fn the_same_board_gives_the_same_report_errors_first() {
    let mut b = pair(0.0, 0.4);
    b.footprints.push(footprint(
        1,
        vec![
            pad(1, (50.0, 0.0), 1, PadType::Smd, "TopCopper"),
            pad(2, (60.0, 0.0), 1, PadType::Smd, "TopCopper"),
        ],
    ));
    let first = checked(&b);
    assert_eq!(first, checked(&b));
    let severities: Vec<Severity> = first.findings.iter().map(|f| f.severity).collect();
    assert_eq!(severities, [Severity::Error, Severity::Warning]);
}

/// #2300: a keepout the run could not check is a warning, before the items.
#[test]
fn a_keepout_that_could_not_be_checked_is_a_warning() {
    let mut bad = track(1, (0.0, 0.0), (1.0, 0.0), 1, "TopCopper");
    bad.start = Point::new(f64::NAN, 0.0);
    let mut b = board(vec![], vec![bad], vec![]);
    let corners = [(20.0, 20.0), (f64::NAN, 20.0), (30.0, 30.0)];
    b.sketch = Some(BoardSketch {
        keepouts: vec![PcbKeepout {
            uuid: id(0x900),
            boundary: corners.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            layers: vec![PcbLayer::Copper(CopperLayer::Top)],
            forbids: KeepoutKinds::ALL_COPPER,
        }],
        ..BoardSketch::default()
    });
    let report = checked(&b);
    assert_eq!(report.warnings.len(), 2, "{:?}", report.warnings);
    assert_eq!(
        report.warnings[0],
        format!(
            "DRC: keepout {} could not be checked: keepout.boundary is not a finite length within 1 km of the origin",
            id(0x900)
        )
    );
    assert!(
        report.warnings[1].starts_with("DRC: track "),
        "{:?}",
        report.warnings
    );
}

/// #2334: Run DRC's Messages line is built from the same wording as the
/// report's message, with round numbers.
#[test]
fn the_messages_line_shares_the_finding_wording() {
    let b = pair(0.0, 0.4);
    let run = run(&b, &DrcRules::new(RULE));
    let v = &run.violations[0];
    // The place reads in the edit frame (#4104): this board counts from
    // the model's zero, Y up, so the stored (0, 0.2) reads (0, -0.2).
    assert_eq!(
        super::findings::messages_line(v, Some(&b), &names()),
        "DRC: clearance 0.15 mm, needs 0.2 mm, GND / VCC at (0, -0.2) mm"
    );
    // Without the board the same line: a clearance is named by its nets.
    assert_eq!(
        super::findings::messages_line(v, None, &names()),
        "DRC: clearance 0.15 mm, needs 0.2 mm, GND / VCC at (0, -0.2) mm"
    );
    let report = checked(&b);
    assert_eq!(
        report.findings[0].message,
        "clearance 0.15 mm, needs 0.2 mm, GND / VCC"
    );
}

/// #4104: on a board whose origin is off the model's zero, the Messages
/// line places the finding as the status bar shows the cursor: from the
/// origin, Y up, round values round.
#[test]
fn the_messages_line_places_the_finding_from_the_board_origin() {
    use signex_types::pcb_origin::BoardOrigin;
    let mut b = pair(0.0, 0.4);
    b.options.origin = BoardOrigin::new(Point::new(10.0, 5.0));
    let run = run(&b, &DrcRules::new(RULE));
    let v = &run.violations[0];
    assert_eq!(
        super::findings::messages_line(v, Some(&b), &names()),
        "DRC: clearance 0.15 mm, needs 0.2 mm, GND / VCC at (-10, 4.8) mm"
    );
    let origin = BoardOrigin::new(Point::new(12.3, 45.6));
    let at = pcb_geom::PointNm {
        x: 12_300_000,
        y: 45_400_000,
    };
    assert_eq!(super::findings::edit_frame_nm(at, origin), (0, 200_000));
}

/// `b` with its one finding waived as it stands now (#2307).
fn waived_now(b: &PcbBoard) -> PcbBoard {
    let v = run(b, &DrcRules::new(RULE)).violations[0].clone();
    let mut b = b.clone();
    b.options
        .drc_waivers
        .push(signex_types::pcb_options::DrcWaiver {
            key: waiver_key(&v),
            rule: rule_id(&v).into(),
            note: "accepted".into(),
            fingerprint: fingerprint(&v, &b),
            author: String::new(),
        });
    b
}

#[test]
fn a_board_file_waiver_moves_its_finding_to_waived() {
    let plain = checked(&pair(0.0, 0.4));
    let b = waived_now(&pair(0.0, 0.4));
    let report = checked(&b);
    assert!(report.findings.is_empty(), "{report:?}");
    assert!(report.lapsed.is_empty());
    assert_eq!(report.waived.len(), 1);
    assert_eq!(report.waived[0].finding, plain.findings[0]);
    assert_eq!(
        report.waived[0].waiver,
        waiver_json(&b.options.drc_waivers[0])
    );
}

#[test]
fn a_lapsed_waiver_is_listed_and_its_finding_is_back() {
    let mut b = waived_now(&pair(0.0, 0.4));
    b.segments[1].start.y -= 0.05;
    b.segments[1].end.y -= 0.05;
    let report = checked(&b);
    assert_eq!(report.findings.len(), 1, "{report:?}");
    assert!(report.waived.is_empty());
    assert_eq!(report.lapsed, [waiver_json(&b.options.drc_waivers[0])]);
}

#[test]
fn a_waiver_of_a_rule_switched_off_neither_hides_nor_lapses() {
    let mut b = waived_now(&pair(0.0, 0.4));
    b.options.drc_waivers[0].fingerprint = "stale".into();
    let mut rules = DrcRules::new(RULE);
    let off = DrcRuleSet {
        severity: BTreeMap::from([("builtin::clearance".to_string(), "off".to_string())]),
        ..Default::default()
    };
    rules.severities = crate::resolve_severities(None, Some(&off));
    let report = checked_with(&b, &rules);
    assert!(report.findings.is_empty() && report.waived.is_empty());
    assert!(report.lapsed.is_empty(), "{report:?}");
}
