//! #2986: `board_status` counts the waived DRC findings of the whole last
//! report, not the rows the DRC panel lists.

use std::collections::BTreeMap;
use std::time::SystemTime;

use pcb_geom::PointNm;
use serde_json::Value;
use signex_drc::{DrcReport, DrcRules, Violation, ViolationKind};
use signex_types::pcb_options::DrcWaiver;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DrcInput;
use crate::keymap::AppCommandId;

fn finding(n: i64) -> Violation {
    Violation {
        kind: ViolationKind::Clearance,
        items: Vec::new(),
        nets: (1, 2),
        layers: 1,
        at: PointNm::new(n * 1_000_000, 0),
        measured_nm: 100_000,
        required_nm: 200_000,
        keepout: None,
        rule: None,
        length_group: None,
        courtyard: None,
    }
}

#[test]
fn waived_counts_every_finding_of_the_report_not_the_panel_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let violations: Vec<Violation> = (0..600).map(finding).collect();
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let late = &violations[550];
    board.options.drc_waivers = vec![DrcWaiver {
        key: signex_drc::waiver_key(late),
        rule: "builtin::clearance".into(),
        note: String::new(),
        fingerprint: signex_drc::fingerprint(late, &board),
        author: String::new(),
    }];
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let revision = app.board_revision(&path);
    let drc = &mut app.document_state.pcb_drc;
    let generation = drc.begin(DrcInput {
        path: path.clone(),
        revision,
        net_classes: Vec::new(),
        rules: None,
    });
    let report = DrcReport {
        rules: DrcRules::new(200_000),
        violations,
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
    assert!(drc.finish(generation, report, BTreeMap::new(), SystemTime::now()));

    let id = AppCommandId::new("board_status").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    let answer = match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    let drc: &Value = &answer["drc"];
    assert_eq!(drc["ran"], true, "{answer}");
    assert_eq!(drc["violations"], 600, "{answer}");
    assert_eq!(
        drc["waived"], 1,
        "the waiver past the panel's rows counts: {answer}"
    );
}

/// #3044: `violations` and `waived` come from the one set, the findings
/// whose rule is on; a finding of a rule switched off counts in neither.
#[test]
fn violations_leave_out_the_findings_of_a_rule_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let revision = app.board_revision(&path);
    let drc = &mut app.document_state.pcb_drc;
    let generation = drc.begin(DrcInput {
        path: path.clone(),
        revision,
        net_classes: Vec::new(),
        rules: None,
    });
    let mut off = signex_types::project::DrcRuleSet::default();
    off.severity
        .insert("builtin::unconnected".into(), "off".into());
    let mut rules = DrcRules::new(200_000);
    rules.severities = signex_drc::resolve_severities(Some(&off), None);
    let unconnected = Violation {
        kind: ViolationKind::Unconnected,
        ..finding(1)
    };
    let report = DrcReport {
        rules,
        violations: vec![finding(0), unconnected],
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
    assert!(drc.finish(generation, report, BTreeMap::new(), SystemTime::now()));

    let id = AppCommandId::new("board_status").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    let answer = match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    assert_eq!(answer["drc"]["violations"], 1, "{answer}");
    assert_eq!(answer["drc"]["waived"], 0, "{answer}");
}

/// #4099: a part whose origin is on the board but whose courtyard crosses
/// the edge is off the board, as `builtin::part_outside_board` finds it.
#[test]
fn off_board_counts_a_courtyard_across_the_edge() {
    use signex_types::pcb::{Footprint, FpGraphic, Point};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline = [(0.0, 40.0), (50.0, 40.0), (50.0, 80.0), (0.0, 80.0)]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
    let courtyard = FpGraphic {
        graphic_type: "poly".into(),
        layer: "TopCourtyard".into(),
        width: 0.05,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: [(-2.0, -1.0), (2.0, -1.0), (2.0, 1.0), (-2.0, 1.0)]
            .into_iter()
            .map(|(x, y)| Point::new(x, y))
            .collect(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    };
    let part = |n: u128, x: f64| -> Footprint {
        let mut fp: Footprint = serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(n), "reference": format!("U{n}"),
            "value": "", "footprint_id": "", "position": {"x": x, "y": 60.0},
            "layer": "TopCopper", "pads": []
        }))
        .expect("a footprint");
        fp.graphics.push(courtyard.clone());
        fp
    };
    // U1 inside; U2's origin at x = 49 is on the board, its courtyard
    // reaches x = 51.
    board.footprints = vec![part(1, 25.0), part(2, 49.0)];
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);

    let id = AppCommandId::new("board_status").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    let answer = match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    let off = &answer["parts"]["off_board"];
    assert_eq!(off["count"], 1, "{answer}");
    assert_eq!(
        off["ids"][0],
        uuid::Uuid::from_u128(2).to_string(),
        "{answer}"
    );
}
