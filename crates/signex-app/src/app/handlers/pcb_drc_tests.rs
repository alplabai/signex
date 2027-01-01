//! #2307 step 2a - which rule layers a DRC run takes its severities from.

use signex_drc::{DrcSeverities, ViolationKind};
use signex_i18n::RenderTranslatable;
use signex_types::project::{DrcRuleSet, ProjectRules};
use signex_types::violation::Severity;

use super::pcb_drc::drc_severities;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};

/// A project with one open sheet and no stored rules; the machine's User
/// Default sets `builtin::clearance` to warning.
fn project_without_rules() -> Signex {
    let dir = std::env::temp_dir().join(format!("signex-drc-seed-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let top = dir.join("top.snxsch");
    open_with(
        &mut app.document_state,
        &top,
        sheet_with_net("R1", "NET_A", &[]),
    );
    app.document_state.active_path = Some(top);
    app.document_state.machine_rules.drc = set("builtin::clearance", "warning");
    app
}

/// The clearance severity a DRC run would use for a board of the active
/// sheet's project (Run DRC reads the board's own project, #2332).
fn clearance(app: &Signex) -> Option<Severity> {
    let rules = app
        .document_state
        .active_document_project()
        .and_then(|p| p.data.rules.as_ref());
    drc_severities(rules, &app.document_state.machine_rules.drc).of(ViolationKind::Clearance)
}

fn stores_rules(app: &Signex) -> bool {
    app.document_state
        .active_document_project()
        .is_some_and(|p| p.data.rules.is_some())
}

/// An ERC-only action that makes the project store rules must not switch
/// DRC away from the machine's DRC rules (#2307 review).
#[test]
fn storing_erc_rules_in_the_project_keeps_the_drc_severities() {
    let mut app = project_without_rules();
    assert!(!stores_rules(&app));
    assert_eq!(clearance(&app), Some(Severity::Warning));
    let _ = app.handle_store_erc_rules_in_project();
    assert!(stores_rules(&app));
    assert_eq!(clearance(&app), Some(Severity::Warning));
}

/// With no machine DRC rules, storing ERC rules writes no `drc` key, so the
/// project file is what it was before #2307.
#[test]
fn storing_erc_rules_without_machine_drc_rules_writes_no_drc_key() {
    let mut app = project_without_rules();
    app.document_state.machine_rules.drc = DrcRuleSet::default();
    let _ = app.handle_store_erc_rules_in_project();
    let rules = app
        .document_state
        .active_document_project()
        .and_then(|p| p.data.rules.as_ref())
        .expect("stored rules");
    let json = serde_json::to_value(rules).unwrap();
    assert!(json.get("erc").is_some(), "{json}");
    assert!(json.get("drc").is_none(), "{json}");
}

#[test]
fn a_first_erc_waiver_keeps_the_drc_severities() {
    let mut app = project_without_rules();
    assert_eq!(clearance(&app), Some(Severity::Warning));
    let _ = app.handle_erc_net_waiver_set("user::net_check", "NET_A", true);
    assert!(stores_rules(&app));
    assert_eq!(clearance(&app), Some(Severity::Warning));
}

fn set(id: &str, sev: &str) -> DrcRuleSet {
    let mut s = DrcRuleSet::default();
    s.severity.insert(id.into(), sev.into());
    s
}

#[test]
fn no_rules_anywhere_gives_the_builtin_severities() {
    assert_eq!(
        drc_severities(None, &DrcRuleSet::default()),
        DrcSeverities::builtin()
    );
    assert_eq!(
        drc_severities(Some(&ProjectRules::default()), &DrcRuleSet::default()),
        DrcSeverities::builtin()
    );
}

#[test]
fn a_project_without_rules_uses_the_machine_profile_layer() {
    let machine = set("builtin::clearance", "warning");
    let got = drc_severities(None, &machine);
    assert_eq!(got.of(ViolationKind::Clearance), Some(Severity::Warning));
}

#[test]
fn a_project_with_rules_uses_its_own_and_ignores_the_machine() {
    let machine = set("builtin::clearance", "warning");
    let project = ProjectRules {
        drc: set("builtin::short", "info"),
        ..ProjectRules::default()
    };
    let got = drc_severities(Some(&project), &machine);
    assert_eq!(got.of(ViolationKind::Short), Some(Severity::Info));
    assert_eq!(got.of(ViolationKind::Clearance), Some(Severity::Error));
}

/// #2307 step 2b: a run keeps the rule text's messages and adds, after
/// them, the net classes a written rule lowers.
#[test]
fn a_run_says_the_text_messages_then_the_classes_a_rule_lowers() {
    use signex_types::net_class::NetClass;
    use signex_types::pcb::{NetDef, PcbBoard};
    let board = PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: uuid::Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: vec![NetDef {
            number: 1,
            name: "HV_A".into(),
        }],
        footprints: Vec::new(),
        segments: Vec::new(),
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    };
    let mut hv = NetClass::named("HV");
    hv.patterns = vec!["HV_*".into()];
    hv.clearance = 0.5;
    let layers = super::pcb_drc::Layers {
        profile: Some(DrcRuleSet {
            dsl: Some(
                "rule base on clearance require clearance >= 0.15mm then error\nrule bad on via"
                    .into(),
            ),
            ..DrcRuleSet::default()
        }),
        project: None,
    };
    let (report, _) = super::pcb_drc::run_check(&board, &[hv.clone()], &layers).unwrap();
    // A syntax error drops the whole text: nothing is lowered.
    assert_eq!(report.rules.notes.len(), 1, "{:?}", report.rules.notes);
    assert!(
        report.rules.notes[0]
            .render_en_us()
            .starts_with("DRC DSL (profile): ")
    );

    let layers = super::pcb_drc::Layers {
        profile: Some(DrcRuleSet {
            dsl: Some(
                "rule base on clearance require clearance >= 0.15mm then error\n\
                 rule z on track require width >= 0mm then error"
                    .into(),
            ),
            ..DrcRuleSet::default()
        }),
        project: None,
    };
    let (report, _) = super::pcb_drc::run_check(&board, &[hv], &layers).unwrap();
    assert_eq!(
        report
            .rules
            .notes
            .iter()
            .map(RenderTranslatable::render_en_us)
            .collect::<Vec<_>>(),
        [
            "DRC DSL (profile): line 2, column 34: rule 'z': a limit of 0 checks nothing for this rule's scope",
            "DRC rule 'base' lowers net class 'HV' clearance 0.5 \u{2192} 0.15 mm",
        ]
    );
}

/// #3764: the summary line says a skipped board-edge check in the
/// catalog's words, not in text written into the code.
#[test]
fn the_summary_says_an_unchecked_board_edge_from_the_catalog() {
    let report = signex_drc::DrcReport {
        rules: signex_drc::DrcRules::new(200_000),
        violations: Vec::new(),
        skipped: Vec::new(),
        skipped_keepouts: Vec::new(),
        skipped_drawings: Vec::new(),
        edge_unchecked: Some(pcb_geom::GeomError::Unrepresentable("board outline")),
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
    let tail = signex_drc::notes::summary_edge_not_checked().render_en_us();
    let summary = super::pcb_drc::summary_line(&report);
    assert!(summary.ends_with(&tail), "{summary}");
    assert_eq!(summary.matches(&tail).count(), 1, "{summary}");
}

/// #3736 (app-handlers-3-9): a finished run's report is moved into the
/// state, not copied. Its violation list keeps the buffer it landed with; a
/// copy of an empty list would hold none.
#[test]
fn a_landed_report_is_kept_without_a_copy() {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use crate::app::state::DrcInput;
    use crate::app::{Message, PcbMsg};

    let (mut app, _boot) = Signex::new();
    let path = std::env::temp_dir().join("signex-drc-landed.snxpcb");
    let generation = app.document_state.begin_pcb_drc(DrcInput {
        path: path.clone(),
        revision: 0,
        net_classes: Vec::new(),
        rules: None,
    });
    let report = signex_drc::DrcReport {
        rules: signex_drc::DrcRules::new(200_000),
        violations: Vec::with_capacity(8),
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
    let landed = report.violations.as_ptr();

    let _ = app.update(Message::Pcb(PcbMsg::DrcFinished {
        generation,
        loose: false,
        result: Arc::new(Ok((report, BTreeMap::new()))),
    }));

    let done = app
        .document_state
        .pcb_drc
        .done_for(&path)
        .expect("the run landed");
    assert_eq!(
        done.report.violations.as_ptr(),
        landed,
        "the report was copied on its way into the state"
    );
}
