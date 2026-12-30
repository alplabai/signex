//! #2222 - the design-rule check driven through `Message`s on a real board
//! opened from disk: the report, the Messages panel rows, a click on a row
//! selecting its items, and a board that is never edited.

use pcb_geom::ItemRef;
use signex_app::app::{FileMsg, Message, PcbMsg, Signex};
use signex_app::dock::DockMessage;
use signex_app::keymap::AppCommandId;
use signex_app::menu_bar::MenuMessage;
use signex_app::panels::PanelMsg;
use signex_app::test_adapter::BoardEngines;
use signex_drc::ViolationKind;
use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Point, Segment};
use uuid::Uuid;

fn track(n: u128, y: f64, net: u32) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(n),
        start: Point::new(0.0, y),
        end: Point::new(10.0, y),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
    }
}

/// Two tracks 0.4 mm apart centre to centre: a 0.15 mm gap, under the
/// default 0.2 mm; a third 5 mm away.
fn board() -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments: vec![track(1, 0.0, 1), track(2, 0.4, 2), track(3, 5.0, 3)],
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn open_board() -> (Signex, tempfile::TempDir, std::path::PathBuf) {
    open(board())
}

fn open(board: PcbBoard) -> (Signex, tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("board.snxpcb");
    std::fs::write(&path, SnxPcb::new(board).write_string().unwrap()).unwrap();
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let task = app.update(Message::File(FileMsg::Opened(Some(path.clone()))));
    crate::drive::drive(&mut app, task);
    (app, tmp, path)
}

/// The open board as the tab holds it, for a before/after comparison.
fn board_dump(app: &Signex) -> String {
    let docs = &app.document_state;
    format!("{:?}", docs.tab_board_engine(docs.active_tab))
}

static DRC_RUN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Held by every test that runs DRC in this binary. A run logs its Messages
/// lines into the one shared diagnostics ring, so without it a parallel run
/// lands its lines after another test's mark and is read as that test's.
pub(crate) fn drc_serial() -> std::sync::MutexGuard<'static, ()> {
    DRC_RUN_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run_drc(app: &mut Signex) {
    let _serial = drc_serial();
    run_drc_held(app);
}

/// One run, for a caller already holding [`drc_serial`].
fn run_drc_held(app: &mut Signex) {
    let task = app.update(Message::Pcb(PcbMsg::DrcRequested));
    crate::drive::drive(app, task);
}

#[test]
fn the_check_lists_the_close_pair_and_clicking_it_selects_both_tracks() {
    let (mut app, _tmp, path) = open_board();
    run_drc(&mut app);

    let done = app
        .document_state
        .pcb_drc
        .done_for(&path)
        .expect("a report for the open board");
    assert_eq!(done.report.violations.len(), 1, "{:?}", done.report);
    let v = &done.report.violations[0];
    assert_eq!(v.kind, ViolationKind::Clearance);
    assert_eq!((v.measured_nm, v.required_nm), (150_000, 200_000));

    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().expect("panel");
    assert!(panel.ran && !panel.running && !panel.stale);
    assert_eq!((panel.clearance, panel.short, panel.unconnected), (1, 0, 0));
    assert_eq!(panel.rows.len(), 1);

    let task = app.update(Message::Pcb(PcbMsg::DrcViolationPicked(0)));
    crate::drive::drive(&mut app, task);
    let selected: Vec<ItemRef> = app
        .interaction_state
        .pcb_selection
        .selection()
        .items()
        .collect();
    assert_eq!(
        selected,
        vec![
            ItemRef::Track(Uuid::from_u128(1)),
            ItemRef::Track(Uuid::from_u128(2))
        ]
    );
}

#[test]
fn the_check_does_not_edit_the_board() {
    let (mut app, _tmp, path) = open_board();
    let board_before = board_dump(&app);
    let file_before = std::fs::read(&path).unwrap();
    run_drc(&mut app);
    assert!(app.document_state.pcb_drc.done_for(&path).is_some());
    assert_eq!(board_dump(&app), board_before);
    assert_eq!(std::fs::read(&path).unwrap(), file_before);
    assert_eq!(app.document_state.dirty_document_count(), 0);
}

#[test]
fn the_tools_menu_row_runs_the_check_and_is_greyed_without_a_board() {
    let run_row = |app: &mut Signex| {
        let id = AppCommandId::new("run_drc").expect("id");
        let _serial = drc_serial();
        let task = app.update(Message::Menu(MenuMessage::Command(id)));
        crate::drive::drive(app, task);
    };
    let (mut app, _tmp, path) = open_board();
    run_row(&mut app);
    let done = app.document_state.pcb_drc.done_for(&path).expect("report");
    assert_eq!(done.report.violations.len(), 1);

    let (mut none, _boot) = Signex::new();
    none.ui_state.first_run_tour_open = false;
    run_row(&mut none);
    assert!(none.document_view.panel_ctx.pcb_drc.is_none());
}

#[test]
fn the_panel_button_message_runs_the_check() {
    let (mut app, _tmp, path) = open_board();
    let _serial = drc_serial();
    let task = app.update(Message::Dock(DockMessage::Panel(PanelMsg::RunDrc)));
    crate::drive::drive(&mut app, task);
    assert!(app.document_state.pcb_drc.done_for(&path).is_some());
}

#[test]
fn run_drc_with_no_board_open_runs_nothing() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    run_drc(&mut app);
    assert!(app.document_view.panel_ctx.pcb_drc.is_none());
}

/// #2307 step 2a: a run carries the resolved severity of each rule, taken
/// from the machine's `User Default` profile for a board without a project,
/// and the severity never changes what is found.
#[test]
fn a_run_carries_the_severities_of_the_machine_profile_and_finds_the_same() {
    use signex_app::app::ErcMsg;
    use signex_types::violation::Severity;
    let (mut app, _tmp, path) = open_board();
    run_drc(&mut app);
    let plain = app.document_state.pcb_drc.done_for(&path).unwrap();
    let plain = plain.report.clone();
    assert_eq!(plain.rules.severities, signex_drc::DrcSeverities::builtin());
    assert_eq!(
        plain.severity_of(&plain.violations[0]),
        Some(Severity::Error)
    );

    let mut profile = signex_types::project::RuleProfile::new("User Default", "1", <_>::default());
    profile
        .drc
        .severity
        .insert("builtin::clearance".into(), "warning".into());
    let task = app.update(Message::Erc(ErcMsg::UserDefaultLoaded(
        std::sync::Arc::new(Ok(Some(profile))),
    )));
    crate::drive::drive(&mut app, task);
    run_drc(&mut app);
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    assert_eq!(done.report.violations, plain.violations);
    assert_eq!(
        done.report.severity_of(&done.report.violations[0]),
        Some(Severity::Warning)
    );
}

#[test]
fn the_default_clearance_is_said_and_a_set_rule_is_not() {
    let (mut app, _tmp, _path) = open_board();
    run_drc(&mut app);
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().expect("panel");
    assert_eq!(panel.default_clearance_mm.as_deref(), Some("0.2"));

    let mut set = board();
    set.setup = Some(signex_types::pcb::PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.2,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    });
    let (mut app, _tmp, _path) = open(set);
    run_drc(&mut app);
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().expect("panel");
    assert!(panel.ran);
    assert_eq!(panel.default_clearance_mm, None);
}

/// Mockup row 87: before a run, a board with its own clearance and no
/// written rule is said to be checked with that clearance, with no
/// "no clearance rule set" banner.
#[test]
fn the_idle_panel_states_the_boards_own_clearance() {
    let mut set = board();
    set.setup = Some(signex_types::pcb::PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.25,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    });
    let (app, _tmp, _path) = open(set);
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().expect("panel");
    assert!(!panel.ran);
    assert_eq!(panel.checked_clearance_mm.as_deref(), Some("0.25"));
    assert_eq!(panel.default_clearance_mm, None);
}

/// Load a `User Default` profile whose `drc` layer holds `dsl`.
fn load_profile_dsl(app: &mut Signex, dsl: Option<&str>) {
    use signex_app::app::ErcMsg;
    let mut profile = signex_types::project::RuleProfile::new("User Default", "1", <_>::default());
    profile.drc.dsl = dsl.map(str::to_string);
    let task = app.update(Message::Erc(ErcMsg::UserDefaultLoaded(
        std::sync::Arc::new(Ok(Some(profile))),
    )));
    crate::drive::drive(app, task);
}

/// The Messages lines of one DRC run, in order. The lock spans mark, run
/// and read, so no other test's run falls between them.
fn drc_lines_of_a_run(app: &mut Signex) -> Vec<String> {
    let _serial = drc_serial();
    let _ = signex_app::diagnostics::init_logging();
    let since = signex_app::diagnostics::newest_entry_id().unwrap_or(0);
    run_drc_held(app);
    signex_app::diagnostics::recent_entries()
        .into_iter()
        .filter(|e| e.id > since && e.message.contains("DRC"))
        .map(|e| e.message)
        .collect()
}

/// What a run of a board in no open project says, as `check_drc` says it:
/// a copy of `pcb_drc_check::LOOSE_BOARD_WARNING` (crate-private, so not
/// importable here); change both together.
const LOOSE_BOARD_LINE: &str = "The board is in no open project: it was checked with its own \
     setup rules and this machine's DRC rules, without net classes";

/// #2307 step 2b: with no rule text (none, or an empty one) a run reports
/// and says exactly what it did before the rule language.
#[test]
fn without_rule_text_the_report_and_its_messages_are_unchanged() {
    // As trunk writes them; numbers read round since #2334. The board is in
    // no open project, which the run says first, as `check_drc` does (#2332).
    // The place reads in the edit frame (#4104): this board counts from the
    // model's zero, Y up, so the stored (0, 0.2) reads (0, -0.2).
    let pinned = [
        LOOSE_BOARD_LINE,
        "DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup.",
        "DRC: 1 clearance, 0 short, 0 unconnected, 0 keepout (minimum clearance 0.2 mm)",
        "DRC: clearance 0.15 mm, needs 0.2 mm, net 1 / net 2 at (0, -0.2) mm",
    ];
    for dsl in [None, Some(""), Some("  \n")] {
        let (mut app, _tmp, path) = open_board();
        load_profile_dsl(&mut app, dsl);
        assert_eq!(drc_lines_of_a_run(&mut app), pinned, "{dsl:?}");
        let done = app.document_state.pcb_drc.done_for(&path).unwrap();
        assert_eq!(done.report.violations.len(), 1);
        assert_eq!(done.report.violations[0].rule, None);
        assert_eq!(done.report.rules.user_rules().count(), 0);
        let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
        assert!(
            !panel.written_clearance && panel.rules_not_applied == 0 && !panel.rule_text_unparsed,
            "{dsl:?}"
        );
    }
}

/// A rule whose scope matches no net is said, not silently idle: a class
/// that does not exist as a warning, a net the board lacks as info.
#[test]
fn a_rule_that_matches_no_net_is_said() {
    let (mut app, _tmp, _path) = open_board();
    load_profile_dsl(
        &mut app,
        Some(
            "rule hv on clearance when class == \"Hv\" require clearance >= 0.6mm then error\n\
             rule vbus on track when net == \"VBUS\" require width >= 0.5mm then error",
        ),
    );
    let lines = drc_lines_of_a_run(&mut app);
    for want in [
        "DRC rule 'hv': there is no net class 'Hv'; the rule checks nothing",
        "DRC rule 'vbus': no net of this board is 'VBUS'; the rule checks nothing",
    ] {
        assert!(lines.contains(&want.to_string()), "{want}\n{lines:?}");
    }
}

/// Rule text that sets no clearance (a width rule only) leaves the
/// clearance wording as it was.
#[test]
fn rule_text_without_a_clearance_rule_keeps_the_clearance_wording() {
    let (mut app, _tmp, _path) = open_board();
    load_profile_dsl(
        &mut app,
        Some("rule wide on track require width >= 0.1mm then warning"),
    );
    let lines = drc_lines_of_a_run(&mut app);
    assert!(
        lines.contains(
            &"DRC: No clearance rule set on this board; checked with 0.2 mm. \
              Set it in Board Setup."
                .to_string()
        ),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"DRC: 1 clearance, 0 short, 0 unconnected, 0 keepout (minimum clearance \
              0.2 mm)"
                .to_string()
        ),
        "{lines:?}"
    );
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert!(!panel.written_clearance);
}

/// A rule in the machine profile's text loosens the clearance and adds a
/// width check; both are said in Messages, with each finding's rule.
#[test]
fn rule_text_in_the_profile_is_applied_by_the_run() {
    use signex_types::violation::Severity;
    let (mut app, _tmp, path) = open_board();
    load_profile_dsl(
        &mut app,
        Some(
            "rule tight on clearance require clearance >= 0.1mm then error\n\
             rule wide on track require width >= 0.3mm then warning \"too thin\"",
        ),
    );
    let lines = drc_lines_of_a_run(&mut app);
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    let kinds: Vec<_> = done.report.violations.iter().map(|v| v.kind).collect();
    assert_eq!(kinds, [ViolationKind::TrackWidth; 3], "{lines:?}");
    let v = &done.report.violations[0];
    assert_eq!((v.measured_nm, v.required_nm), (250_000, 300_000));
    assert_eq!(v.rule.as_deref(), Some("user::wide"));
    assert_eq!(done.report.severity_of(v), Some(Severity::Warning));
    assert!(
        lines.contains(&"DRC DSL: applying 2 rule(s)".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"DRC: 3 track width, 0 via diameter, 0 via drill".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with(
            "DRC: track width 0.25 mm, needs at least 0.3 mm (user::wide), net 1 / net 1"
        )),
        "{lines:?}"
    );
    // With written rules the board value holds only where none applies.
    assert!(
        lines.contains(
            &"DRC: No clearance rule set on this board; 0.2 mm applies \
              where no written rule does. Set it in Board Setup."
                .to_string()
        ),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"DRC: 0 clearance, 0 short, 0 unconnected, 0 keepout (minimum clearance \
              0.2 mm where no written rule applies)"
                .to_string()
        ),
        "{lines:?}"
    );
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert_eq!(panel.rows.len(), 3);
    assert!(!panel.rows[0].over_maximum);
    assert!(panel.written_clearance);
    assert_eq!(
        (panel.rules_not_applied, panel.rule_text_unparsed),
        (0, false)
    );
}

/// A syntax error drops the whole text: the results say so, not only the
/// Messages line, so a typo never passes as a clean board.
#[test]
fn rule_text_with_a_syntax_error_is_said_beside_the_results() {
    let (mut app, _tmp, path) = open_board();
    load_profile_dsl(
        &mut app,
        Some("rule tight on clearance require clearance 0.1mm then error"),
    );
    let lines = drc_lines_of_a_run(&mut app);
    // Its own line, so the Messages length cap never cuts it off.
    assert!(
        lines.contains(&"DRC rules: the rule text was not applied (syntax error)".to_string()),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("DRC: 1 clearance") && l.ends_with("mm)")),
        "{lines:?}"
    );
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    assert_eq!(done.report.violations.len(), 1);
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert!(panel.rule_text_unparsed && !panel.written_clearance);
}

/// A rule that does not compile is named in Messages and skipped; the rest
/// of the text still applies.
#[test]
fn a_rule_that_does_not_compile_is_reported_and_skipped() {
    let (mut app, _tmp, path) = open_board();
    load_profile_dsl(
        &mut app,
        Some(
            "rule bad on track require width >= 1in then error\n\
             rule tight on clearance require clearance >= 0.1mm then error",
        ),
    );
    let lines = drc_lines_of_a_run(&mut app);
    assert!(
        lines.contains(
            &"DRC DSL (profile): line 1, column 37: rule 'bad': unknown unit 'in' \
              (mm, mil, um or nm); the rule is skipped"
                .to_string()
        ),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"DRC DSL: applying 1 rule(s)".to_string()),
        "{lines:?}"
    );
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    // `tight` loosens the 0.2 mm default to 0.1 mm: the 0.15 mm gap passes.
    assert!(done.report.violations.is_empty(), "{:?}", done.report);
    // A clean board with a skipped rule still says so, on its own line.
    assert!(
        lines.contains(&"DRC rules: 1 written rule(s) not applied".to_string()),
        "{lines:?}"
    );
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert_eq!(panel.rules_not_applied, 1);
}

/// A routing keepout on top copper with the given corners.
fn routing_keepout(n: u128, corners: &[(f64, f64)]) -> signex_types::pcb_sketch::PcbKeepout {
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};
    signex_types::pcb_sketch::PcbKeepout {
        uuid: Uuid::from_u128(n),
        boundary: corners.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: signex_types::sketch::attr::KeepoutKinds {
            no_routing: true,
            ..Default::default()
        },
    }
}

/// #2300: keepout findings are counted in the panel summary, and a keepout
/// whose outline does not convert (a corner 5 km out) is said in the panel
/// and in Messages instead of silently dropped.
#[test]
fn keepouts_are_counted_and_an_unchecked_keepout_is_said() {
    let mut b = board();
    let crossed = routing_keepout(0x900, &[(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)]);
    let far = routing_keepout(0x901, &[(0.0, 0.0), (5_000_000.0, 0.0), (0.0, 1.0)]);
    b.sketch = Some(signex_types::pcb_sketch::BoardSketch {
        keepouts: vec![crossed, far],
        ..Default::default()
    });
    let (mut app, _tmp, path) = open(b);
    let lines = drc_lines_of_a_run(&mut app);

    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    assert_eq!(
        done.report.count(ViolationKind::Keepout),
        1,
        "{:?}",
        done.report
    );
    assert_eq!(done.report.skipped_keepouts.len(), 1);
    assert_eq!(
        done.report.skipped_keepouts[0].keepout,
        Uuid::from_u128(0x901)
    );
    assert!(!done.report.is_clean());

    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert_eq!(
        (panel.clearance, panel.keepout, panel.skipped_keepouts),
        (1, 1, 1)
    );
    let unchecked = format!(
        "DRC: keepout {} could not be checked: keepout.boundary is not a finite length within 1 km of the origin",
        Uuid::from_u128(0x901)
    );
    assert!(lines.contains(&unchecked), "{lines:?}");
    assert!(
        lines.iter().any(
            |l| l.starts_with("DRC: 1 clearance, 0 short, 0 unconnected, 1 keepout")
                && l.ends_with("; 1 keepout(s) could not be checked")
        ),
        "{lines:?}"
    );
}

/// #2300: a board whose only violation is a keepout shows it in the panel
/// count, so the summary never reads all zeros above a keepout row.
#[test]
fn a_keepout_only_board_counts_its_keepout() {
    let mut b = board();
    b.segments = vec![track(3, 5.0, 3)];
    b.sketch = Some(signex_types::pcb_sketch::BoardSketch {
        keepouts: vec![routing_keepout(
            0x900,
            &[(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)],
        )],
        ..Default::default()
    });
    let (mut app, _tmp, _path) = open(b);
    run_drc(&mut app);
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref().unwrap();
    assert_eq!(
        (
            panel.clearance,
            panel.short,
            panel.unconnected,
            panel.keepout
        ),
        (0, 0, 0, 1)
    );
    assert_eq!(panel.rows.len(), 1);
    assert_eq!(panel.rows[0].kind, ViolationKind::Keepout);
}

/// An item that does not convert (a track ending 5 km out) is named on its
/// own Messages line, not only counted in the summary.
#[test]
fn an_unchecked_item_is_named_in_messages() {
    let mut b = board();
    let mut far = track(4, 8.0, 4);
    far.end = Point::new(5_000_000.0, 8.0);
    b.segments.push(far);
    let (mut app, _tmp, path) = open(b);
    let lines = drc_lines_of_a_run(&mut app);

    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    assert_eq!(done.report.skipped.len(), 1, "{:?}", done.report);
    assert_eq!(
        done.report.skipped[0].item,
        ItemRef::Track(Uuid::from_u128(4))
    );
    let named = format!("DRC: track {} could not be checked: ", Uuid::from_u128(4));
    assert!(
        lines.iter().any(|l| l.starts_with(&named)
            && l.ends_with("is not a finite length within 1 km of the origin")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("; 1 item(s) could not be checked")),
        "{lines:?}"
    );
}

/// A project at `dir` with the board file `pcb_file` and `dsl` as its
/// stored DRC rule text, open in `app` and made the active project.
fn add_project(
    app: &mut Signex,
    dir: &std::path::Path,
    pcb_file: Option<&str>,
    dsl: &str,
) -> signex_app::app::ProjectId {
    use signex_types::project::{DrcRuleSet, ProjectData, ProjectRules};
    let path = dir.join("demo.snxprj");
    let data = ProjectData {
        document_id: None,
        name: "demo".to_string(),
        description: None,
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: None,
        pcb_file: pcb_file.map(str::to_string),
        sheets: Vec::new(),
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: Some(ProjectRules {
            drc: DrcRuleSet {
                dsl: Some(dsl.to_string()),
                ..Default::default()
            },
            ..ProjectRules::default()
        }),
        annotation: None,
        parameters: Default::default(),
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        unknown: Default::default(),
    };
    let id = app.document_state.mint_project_id();
    app.document_state
        .projects
        .push(signex_app::app::LoadedProject {
            id,
            path,
            data,
            pending_libraries: Default::default(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
    app.document_state.active_project = Some(id);
    id
}

/// Rule text that loosens the clearance to 0.1 mm: the 0.15 mm gap passes.
const LOOSE_CLEARANCE: &str = "rule tight on clearance require clearance >= 0.1mm then error";
/// Rule text that adds a 0.3 mm track width check: each 0.25 mm track fails.
const WIDE_TRACKS: &str = "rule wide on track require width >= 0.3mm then warning";

/// #2332: Run DRC reads the rules of the board's own project, the one whose
/// `pcb_file` is the board, not those of the active project.
#[test]
fn run_drc_uses_the_boards_own_project_not_the_active_one() {
    let (mut app, tmp, path) = open_board();
    let own = add_project(&mut app, tmp.path(), Some("board.snxpcb"), LOOSE_CLEARANCE);
    let other_dir = tmp.path().join("other");
    std::fs::create_dir(&other_dir).unwrap();
    let other = add_project(&mut app, &other_dir, None, WIDE_TRACKS);
    assert_eq!(app.document_state.active_project, Some(other));
    assert_ne!(own, other);

    let lines = drc_lines_of_a_run(&mut app);
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    // The own project's rule loosens the clearance; the active project's
    // width rule is not applied.
    assert!(done.report.violations.is_empty(), "{:?}", done.report);
    assert_eq!(done.report.rules.user_rules().count(), 1);
    assert_eq!(done.report.count(ViolationKind::TrackWidth), 0);
    assert!(!lines.iter().any(|l| l == LOOSE_BOARD_LINE), "{lines:?}");
}

/// #2332: a loose board is checked with this machine's layer, as
/// `check_drc` checks it, even while another project is active.
#[test]
fn run_drc_on_a_loose_board_ignores_the_active_projects_rules() {
    let (mut app, tmp, path) = open_board();
    let other_dir = tmp.path().join("other");
    std::fs::create_dir(&other_dir).unwrap();
    let other = add_project(&mut app, &other_dir, None, LOOSE_CLEARANCE);
    assert_eq!(app.document_state.active_project, Some(other));

    let lines = drc_lines_of_a_run(&mut app);
    let done = app.document_state.pcb_drc.done_for(&path).unwrap();
    // The active project's 0.1 mm rule would pass the 0.15 mm gap.
    assert_eq!(done.report.violations.len(), 1, "{:?}", done.report);
    assert_eq!(done.report.violations[0].kind, ViolationKind::Clearance);
    assert_eq!(done.report.rules.user_rules().count(), 0);
    assert_eq!(lines.first().map(String::as_str), Some(LOOSE_BOARD_LINE));
}

/// #4380 (maintainer decision of 2026-12-28): a pour's own edge clearance
/// is kept by its fill and held by the check alike, with no edge rule on
/// the board. A pour drawn past the outline keeping 1 mm is no finding;
/// had the fill gone to the edge while the check held 1 mm, it would be.
#[test]
fn a_pours_own_edge_clearance_is_filled_and_checked_alike() {
    let pour: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(40), "net": 0, "layer": "TopCopper", "fill_type": "pour",
        "edge_clearance": 1.0,
        "outline": [{"x": -1.0, "y": -1.0}, {"x": 21.0, "y": -1.0},
                    {"x": 21.0, "y": 21.0}, {"x": -1.0, "y": 21.0}],
    }))
    .expect("a pour");
    let mut b = board();
    b.segments.clear();
    b.outline = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    b.zones = vec![pour];
    let (mut app, _tmp, path) = open(b);
    run_drc(&mut app);
    let done = app
        .document_state
        .pcb_drc
        .done_for(&path)
        .expect("a report");
    let edge: Vec<_> = (done.report.violations.iter())
        .filter(|v| v.kind == ViolationKind::EdgeClearance)
        .collect();
    assert_eq!(edge, Vec::<&signex_drc::Violation>::new());
}
