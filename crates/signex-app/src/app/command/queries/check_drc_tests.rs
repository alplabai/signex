//! #2199 (decisions 6817821301, 6818011610): `check_drc` runs DRC on one
//! board off the UI thread and answers with a check report; it leaves
//! Messages alone, and a check of an open board lands as its last DRC run
//! (#4093). It finds what Run DRC finds: both take the board's own project
//! (#2332).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use serde_json::Value;
use signex_types::format::SnxPcb;
use signex_types::pcb::{NetDef, PcbBoard, Point, Segment};
use signex_types::project::{DrcRuleSet, ProjectRules};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::queries::typed_reply_tests::assert_typed;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::LOOSE_BOARD_WARNING;
use crate::keymap::AppCommandId;

pub(super) const BOARD: &str = "board.snxpcb";

/// Track `n` (a fixed uuid, so a rewritten board keeps its items) of `net`.
fn track(n: u128, net: u32, a: (f64, f64), b: (f64, f64)) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(0x2000 + n),
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
    }
}

/// Nets GND, VCC, SIG and AUX on the Standard setup (0.15 mm clearance):
/// GND and VCC 0.1 mm apart (a clearance), AUX over GND (a short), SIG
/// 0.6 mm from VCC (clean).
pub(super) fn sample_board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.nets = [(1, "GND"), (2, "VCC"), (3, "SIG"), (4, "AUX")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    board.segments = vec![
        track(1, 1, (0.0, 0.0), (10.0, 0.0)),
        track(2, 2, (0.0, 0.35), (10.0, 0.35)),
        track(3, 3, (0.0, 1.2), (10.0, 1.2)),
        track(4, 4, (5.0, -0.1), (5.0, -5.0)),
    ];
    board
}

pub(super) fn write_board(path: &Path, board: PcbBoard) {
    let text = SnxPcb::new(board).write_string().expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// [`project_app`] with `board.snxpcb` listed and written, not opened.
fn board_app(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    let path = dir.path().join(BOARD);
    write_board(&path, sample_board());
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    (app, path)
}

fn start(
    app: &mut Signex,
    document: &Path,
    extra: &[&str],
) -> (CommandOutcome, iced::Task<crate::app::Message>) {
    let id = AppCommandId::new("check_drc").expect("a catalog id");
    let document = format!("document={}", document.display());
    let mut operands = vec![document.as_str()];
    operands.extend_from_slice(extra);
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    app.run_query(&id, &args).expect("a query")
}

pub(super) fn check(app: &mut Signex, document: &Path, extra: &[&str]) -> CommandOutcome {
    match start(app, document, extra) {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

pub(crate) fn report(app: &mut Signex, document: &Path, extra: &[&str]) -> Value {
    match check(app, document, extra) {
        CommandOutcome::Answered(value) => assert_typed("check_drc", value),
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn probe_a_closed_board_is_checked_as_the_open_one_is() {
    const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    let file = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    );
    std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("the font folder");
    std::fs::write(dir.path().join(&file), ROBOTO).expect("the font file");
    // "WWWW" is 2.9 mm wide in the stroke font and about 5 mm in Roboto:
    // only the Roboto outlines reach the track at x = 22.
    let mut board = sample_board();
    board.segments = vec![track(1, 1, (22.0, -1.0), (22.0, 1.0))];
    let mut text = signex_types::pcb::BoardText {
        uuid: Uuid::from_u128(0x40),
        text: "WWWW".into(),
        position: Point::new(20.0, 0.0),
        layer: "TopCopper".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    };
    text.face.font = Some("Roboto".into());
    board.texts.push(text);
    write_board(&path, board.clone());
    let project = &mut app.document_state.projects[0];
    project.data.pcb_file = Some(BOARD.into());
    project
        .data
        .restore_project_fonts_raw(Some(serde_json::json!([{
            "family": "Roboto",
            "files": [{"path": file.clone(), "embedding": "installable"}]
        }])));
    let project_dir = project.dir().to_path_buf();
    let faces = vec![(
        file.clone(),
        pcb_geom::project_faces(&file, std::sync::Arc::new(ROBOTO.to_vec())),
    )];
    let read = crate::app::core::board_faces::ListedRead::Verified;
    let listing = [(file, (vec![pcb_geom::listed_family("Roboto")], read))];
    app.document_state
        .keep_board_faces(&project_dir, &faces, listing.into_iter().collect());

    let closed = report(&mut app, &path, &[]);
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let _task = app.update(crate::app::Message::noop());
    let open = report(&mut app, &path, &[]);

    assert!(!rules_and_items(&open).is_empty(), "control: {open}");
    assert_eq!(
        rules_and_items(&closed),
        rules_and_items(&open),
        "closed, complete {}: {:?}",
        closed["complete"],
        warnings(&closed)
    );
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn findings(report: &Value) -> &Vec<Value> {
    report["findings"].as_array().expect("findings")
}

/// `(rule, items)` of each finding, sorted.
pub(super) fn rules_and_items(report: &Value) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = findings(report)
        .iter()
        .map(|f| {
            let items = f["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap().to_string())
                .collect();
            (f["rule"].as_str().unwrap().to_string(), items)
        })
        .collect();
    out.sort();
    out
}

fn warnings(report: &Value) -> Vec<String> {
    report["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect()
}

/// Run DRC on the open board at `path`, to its end: what it reported.
/// Held by every Run DRC of the lib binary (here and in the DRC results
/// tests) and across each read of the shared diagnostics ring, so a parallel
/// run never logs its Messages lines between another test's mark and its read.
pub(crate) fn drc_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn run_drc(app: &mut Signex, path: &Path) -> signex_drc::DrcReport {
    let _serial = drc_serial();
    run_drc_held(app, path)
}

/// Run DRC, for a caller already holding [`drc_serial`].
fn run_drc_held(app: &mut Signex, path: &Path) -> signex_drc::DrcReport {
    let task = app.handle_pcb_drc_requested();
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the run lands");
    let done = app.document_state.pcb_drc.done_for(path);
    done.expect("Run DRC reported").report.clone()
}

/// What Run DRC found, as `(rule, items)` in the check's words, sorted.
pub(super) fn run_drc_rules_and_items(
    report: &signex_drc::DrcReport,
) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = report
        .violations
        .iter()
        .map(|v| {
            let rule = v.rule.clone().unwrap_or(v.kind.rule_id().to_string());
            let items = v
                .items
                .iter()
                .map(|item| match item {
                    pcb_geom::ItemRef::Pad { footprint, pad } => format!("{footprint}/{pad}"),
                    pcb_geom::ItemRef::Track(id)
                    | pcb_geom::ItemRef::Via(id)
                    | pcb_geom::ItemRef::Footprint(id)
                    | pcb_geom::ItemRef::Zone { zone: id, .. }
                    | pcb_geom::ItemRef::Text(id)
                    | pcb_geom::ItemRef::Arc(id)
                    | pcb_geom::ItemRef::FreePad(id)
                    | pcb_geom::ItemRef::Dimension(id)
                    | pcb_geom::ItemRef::Graphic { graphic: id, .. }
                    | pcb_geom::ItemRef::Room(id) => id.to_string(),
                    pcb_geom::ItemRef::FootprintText { footprint, field } => {
                        format!("{footprint}/{}", field.id())
                    }
                    pcb_geom::ItemRef::FootprintGraphic { footprint, index } => {
                        format!("{footprint}/graphic/{index}")
                    }
                    pcb_geom::ItemRef::FreeText { footprint, index } => {
                        format!("{footprint}/{}", pcb_geom::free_text_name(*index))
                    }
                })
                .collect();
            (rule, items)
        })
        .collect();
    out.sort();
    out
}

pub(super) fn open_board(app: &mut Signex, path: &Path) {
    let board = SnxPcb::parse(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .board;
    app.open_pcb_tab(path.to_path_buf(), BOARD.into(), board);
}

pub(super) fn set_rules(app: &mut Signex, rules: ProjectRules) {
    app.document_state.projects[0].data.rules = Some(rules);
}

pub(super) fn dsl(text: &str) -> DrcRuleSet {
    DrcRuleSet {
        dsl: Some(text.into()),
        ..DrcRuleSet::default()
    }
}

#[test]
fn a_check_of_a_closed_board_answers_with_the_report_read_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let (outcome, task) = start(&mut app, &path, &[]);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("not deferred: {outcome:?}");
    };
    // Written after `update` returned: only a read in the run can see it.
    let mut moved = sample_board();
    moved.segments.truncate(1);
    write_board(&path, moved);
    let CommandOutcome::Answered(report) = app.settle_deferred(ticket, task).0 else {
        panic!("not answered");
    };
    assert_eq!(report["check"], "drc", "{report}");
    assert_eq!(report["run"], 1, "{report}");
    assert!(findings(&report).is_empty(), "{report}");
    assert!(report["waived"].as_array().unwrap().is_empty());
    assert!(report["lapsed"].as_array().unwrap().is_empty());
    assert_eq!(report["rule_set"]["source"], "machine", "{report}");
}

#[test]
fn a_check_finds_what_run_drc_finds_on_the_same_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let closed = report(&mut app, &path, &[]);
    open_board(&mut app, &path);
    let open = report(&mut app, &path, &[]);
    let ran = run_drc(&mut app, &path);
    let found = rules_and_items(&open);
    assert!(
        found.iter().any(|(rule, _)| rule == "builtin::clearance")
            && found.iter().any(|(rule, _)| rule == "builtin::short"),
        "{open}"
    );
    assert_eq!(found, run_drc_rules_and_items(&ran));
    // Closed or open, the same board gives the same findings and keys.
    assert_eq!(findings(&closed), findings(&open));
    let sheet = path.display().to_string();
    assert!(findings(&open).iter().all(|f| f["sheet"] == sheet.as_str()));
}

#[test]
fn an_open_board_is_checked_as_it_is_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    // The file loses the clash; the open board still has it.
    let mut clean = sample_board();
    clean.segments.truncate(1);
    write_board(&path, clean);
    let checked = report(&mut app, &path, &[]);
    assert!(!findings(&checked).is_empty(), "{checked}");
}

#[test]
fn a_project_rule_layer_is_applied_with_its_severity() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let before = report(&mut app, &path, &[]);
    assert!(
        findings(&before)
            .iter()
            .all(|f| !f["rule"].as_str().unwrap().starts_with("user::"))
    );
    // The machine layer is not read once the project stores rules.
    app.document_state.machine_rules.drc =
        dsl("rule machine on clearance require clearance >= 5mm then error");
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl("rule wide on clearance require clearance >= 1mm then warning"),
            ..ProjectRules::default()
        },
    );
    let after = report(&mut app, &path, &[]);
    let written: Vec<&Value> = findings(&after)
        .iter()
        .filter(|f| f["rule"] == "user::wide")
        .collect();
    assert!(!written.is_empty(), "{after}");
    assert!(written.iter().all(|f| f["severity"] == "warning"));
    assert!(
        findings(&after)
            .iter()
            .all(|f| f["rule"] != "user::machine")
    );
    assert_eq!(after["rule_set"]["source"], "project", "{after}");
    assert_eq!(
        after["rule_set"]["sha256"],
        dsl("rule wide on clearance require clearance >= 1mm then warning").sha256_hex()
    );
}

#[test]
fn a_loose_board_is_checked_with_the_machine_layer_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let loose = dir.path().join("elsewhere").join("loose.snxpcb");
    app.open_pcb_tab(loose.clone(), "loose.snxpcb".into(), sample_board());
    app.document_state.machine_rules.drc =
        dsl("rule loose_wide on clearance require clearance >= 1mm then info");
    let checked = report(&mut app, &loose, &[]);
    assert_eq!(warnings(&checked)[0], LOOSE_BOARD_WARNING, "{checked}");
    assert!(
        findings(&checked)
            .iter()
            .any(|f| f["rule"] == "user::loose_wide" && f["severity"] == "info"),
        "{checked}"
    );
    assert_eq!(checked["rule_set"]["source"], "machine");
}

#[test]
fn a_board_in_a_project_has_no_loose_board_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let checked = report(&mut app, &path, &[]);
    assert!(!warnings(&checked).iter().any(|w| w == LOOSE_BOARD_WARNING));
}

#[test]
fn a_sheet_is_refused_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = board_app(&dir);
    let why = refusal(check(&mut app, &dir.path().join("top.snxsch"), &[]));
    assert!(why.contains("checks a board"), "{why}");
    assert_eq!(app.document_state.agent_edits.tickets, 0, "no run started");
}

#[test]
fn a_baseline_lists_the_new_and_the_gone_findings_of_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let first = report(&mut app, &path, &[]);
    let first_keys: Vec<Value> = findings(&first).iter().map(|f| f["key"].clone()).collect();
    // The short goes away, a new clash with SIG comes in.
    let mut next = sample_board();
    next.segments.pop();
    next.segments.push(track(5, 4, (0.0, 1.5), (10.0, 1.5)));
    write_board(&path, next);
    let second = report(&mut app, &path, &["baseline=1"]);
    assert_eq!(second["run"], 2);
    let base = &second["baseline"];
    assert_eq!(base["run"], 1);
    assert!(!base["new"].as_array().unwrap().is_empty(), "{second}");
    let gone = base["gone"].as_array().unwrap();
    assert_eq!(gone.len(), 1, "{second}");
    assert!(first_keys.contains(&gone[0]));
}

/// Another spelling of the board's path resolves to the same document
/// entry, so its findings keep their keys and an earlier run is its baseline.
#[test]
fn another_path_form_of_the_board_keeps_its_keys_and_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let first = report(&mut app, &path, &[]);
    let spelled = dir.path().join(".").join(BOARD);
    let second = report(&mut app, &spelled, &["baseline=1"]);
    assert!(!findings(&first).is_empty(), "{first}");
    assert_eq!(findings(&second), findings(&first));
    assert_eq!(second["baseline"]["new"], serde_json::json!([]), "{second}");
    assert_eq!(
        second["baseline"]["gone"],
        serde_json::json!([]),
        "{second}"
    );
}

#[test]
fn a_baseline_of_another_board_or_an_erc_run_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let other = dir.path().join("elsewhere").join("other.snxpcb");
    app.open_pcb_tab(other.clone(), "other.snxpcb".into(), sample_board());
    let _ = report(&mut app, &other, &[]);
    let why = refusal(check(&mut app, &path, &["baseline=1"]));
    assert!(why.contains("other.snxpcb"), "{why}");
    let erc = app.document_state.check_runs.record(
        "erc",
        &app.document_state.projects[0].path.clone(),
        signex_types::check::KeptBaseline::default(),
    );
    let why = refusal(check(&mut app, &path, &[&format!("baseline={erc}")]));
    assert!(why.contains("`erc` check"), "{why}");
}

/// The DRC state and panel, as text.
fn drc_state(app: &Signex) -> (String, Option<crate::panels::DrcPanel>) {
    (
        format!("{:?}", app.document_state.pcb_drc),
        app.pcb_drc_panel(),
    )
}

/// #4093 (amending #2199): a check of an open board lands as the board's
/// last DRC run, which the DRC panel reads; it opens no panel, and the run
/// holds what the check answered.
#[test]
fn a_check_of_an_open_board_lands_as_its_last_drc_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    let before = drc_state(&app);
    let panels = crate::dock::DockLayoutSnapshot::capture(&app.document_view.dock);
    let checked = report(&mut app, &path, &[]);
    assert!(!findings(&checked).is_empty());
    assert_ne!(drc_state(&app), before);
    assert_eq!(
        crate::dock::DockLayoutSnapshot::capture(&app.document_view.dock),
        panels
    );
    let done = app.document_state.pcb_drc.done_for(&path).expect("kept");
    assert_eq!(
        rules_and_items(&checked),
        run_drc_rules_and_items(&done.report)
    );
    let panel = app.pcb_drc_panel().expect("the board is in view");
    assert!(panel.ran && !panel.running && !panel.stale, "{panel:?}");
}

/// #4093: a closed board has no DRC state; its check keeps no run.
#[test]
fn a_check_of_a_closed_board_keeps_no_drc_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let before = format!("{:?}", app.document_state.pcb_drc);
    let checked = report(&mut app, &path, &[]);
    assert!(!findings(&checked).is_empty());
    assert_eq!(format!("{:?}", app.document_state.pcb_drc), before);
}

/// #4093: a check that a branch checkout refuses lets its run go, and the
/// DRC panel stops showing it as running at once.
#[test]
fn a_check_a_checkout_refuses_stops_showing_as_running() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    let shown_running = |app: &Signex| {
        app.document_view
            .panel_ctx
            .pcb_drc
            .as_ref()
            .is_some_and(|panel| panel.running)
    };
    let (outcome, check) = start(&mut app, &path, &[]);
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );
    assert!(shown_running(&app), "the check shows as running");
    app.begin_checkout("other".to_string());
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, check)
        .expect("the check lands");
    assert!(!app.document_state.pcb_drc.is_running_for(&path));
    assert!(!shown_running(&app), "the refused check no longer shows");
}

/// #4093: a check and a Run DRC of one board share its one run slot; the
/// newer run wins whichever lands last.
#[test]
fn the_newer_of_a_check_and_a_run_drc_is_kept() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);

    // Run DRC begins, the board is edited, then a check begins: the run
    // that lands last is the older one and is refused.
    let run = app.handle_pcb_drc_requested();
    let moved = track(3, 3, (0.0, 1.3), (10.0, 1.3));
    let command = signex_engine::pcb::BoardCommand::ReplaceItems {
        items: vec![signex_engine::pcb::BoardItem::Segment(moved)],
    };
    app.execute_board_commands(&path, vec![command], None)
        .expect("the track moves");
    let revision = app.board_revision(&path);
    let (outcome, check) = start(&mut app, &path, &[]);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("not deferred: {outcome:?}");
    };
    assert!(matches!(
        app.settle_deferred(ticket, check).0,
        CommandOutcome::Answered(_)
    ));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, run)
        .expect("the run lands");
    let kept = app.document_state.pcb_drc.done_for(&path).expect("kept");
    assert_eq!(kept.revision, revision, "the check's run is kept");

    // A check begins, the board is edited, then a person's Run DRC begins
    // (not refused: it supersedes the check) and lands first. The check
    // lands last and is refused, though it is still answered.
    let (outcome, check) = start(&mut app, &path, &[]);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("not deferred: {outcome:?}");
    };
    let moved = track(3, 3, (0.0, 1.4), (10.0, 1.4));
    let command = signex_engine::pcb::BoardCommand::ReplaceItems {
        items: vec![signex_engine::pcb::BoardItem::Segment(moved)],
    };
    app.execute_board_commands(&path, vec![command], None)
        .expect("the track moves");
    let newer = app.board_revision(&path);
    assert_ne!(newer, revision);
    let run = app.handle_pcb_drc_requested();
    assert!(
        app.document_state.pcb_drc.is_run_drc_running_for(&path),
        "the Run DRC began over the check"
    );
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, run)
        .expect("the run lands");
    assert!(matches!(
        app.settle_deferred(ticket, check).0,
        CommandOutcome::Answered(_)
    ));
    let kept = app.document_state.pcb_drc.done_for(&path).expect("kept");
    assert_eq!(kept.revision, newer, "the newer run is kept");
    assert!(!app.document_state.pcb_drc.is_running_for(&path));
}

/// A person's Run DRC button: the DRC panel's or the Rules tab's.
#[derive(Debug, Clone, Copy)]
enum RunDrcButton {
    DrcPanel,
    RulesTab,
}

impl RunDrcButton {
    /// What a click on the button publishes, as `label` reads.
    fn click(self, app: &Signex, label: &str) -> Vec<crate::app::Message> {
        use crate::app::Message;
        use crate::layout_probe::messages_on_click;
        match self {
            Self::DrcPanel => {
                let ctx = &app.document_view.panel_ctx;
                let panel = crate::panels::view_panel(crate::panels::PanelKind::Drc, ctx);
                messages_on_click(panel, iced::Size::new(300.0, 4000.0), label)
                    .into_iter()
                    .map(|msg| Message::Dock(crate::dock::DockMessage::Panel(msg)))
                    .collect()
            }
            Self::RulesTab => {
                let id = app.document_state.projects[0].id;
                messages_on_click(
                    app.view_rules_tab(id),
                    iced::Size::new(1200.0, 800.0),
                    label,
                )
            }
        }
    }

    /// What the button reads while a Run DRC runs.
    fn running_label(self) -> &'static str {
        match self {
            Self::DrcPanel => "Checking the board…",
            Self::RulesTab => "Checking…",
        }
    }
}

/// #4093: while a check of the board is in flight, either Run DRC button
/// can be pressed and supersedes it, through the same path as F7: the Run
/// DRC's result lands and is kept, the check's lands after it and is
/// dropped. While the Run DRC runs, the button waits for it.
#[test]
fn either_run_drc_button_supersedes_a_check_in_flight() {
    use crate::app::{Message, ProjectMsg, RulesTabMsg};
    let _serial = drc_serial();
    for button in [RunDrcButton::DrcPanel, RunDrcButton::RulesTab] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = board_app(&dir);
        open_board(&mut app, &path);
        let project_id = app.document_state.projects[0].id;
        // Gives the project its Rules tab state, on the table view.
        let _ = app.update(Message::Project(ProjectMsg::Rules(
            RulesTabMsg::TextViewToggled {
                project_id,
                on: false,
            },
        )));
        let (outcome, check) = start(&mut app, &path, &[]);
        let CommandOutcome::Deferred { ticket } = outcome else {
            panic!("{button:?}: not deferred: {outcome:?}");
        };
        let moved = track(3, 3, (0.0, 1.4), (10.0, 1.4));
        let command = signex_engine::pcb::BoardCommand::ReplaceItems {
            items: vec![signex_engine::pcb::BoardItem::Segment(moved)],
        };
        app.execute_board_commands(&path, vec![command], None)
            .expect("the track moves");
        let newer = app.board_revision(&path);
        assert!(app.document_state.pcb_drc.is_running_for(&path));

        let pressed = button.click(&app, "Run DRC");
        assert_eq!(pressed.len(), 1, "{button:?}: the button is pressable");
        let mut runs = Vec::new();
        for msg in pressed {
            runs.push(app.update(msg));
        }
        assert!(
            app.document_state.pcb_drc.is_run_drc_running_for(&path),
            "{button:?}: the Run DRC began over the check"
        );
        assert!(
            button.click(&app, button.running_label()).is_empty(),
            "{button:?}: a second press waits for the Run DRC"
        );

        for run in runs {
            crate::task_driver::TaskDriver::new()
                .settle(&mut app, run)
                .expect("the run lands");
        }
        assert!(matches!(
            app.settle_deferred(ticket, check).0,
            CommandOutcome::Answered(_)
        ));
        let kept = app.document_state.pcb_drc.done_for(&path).expect("kept");
        assert_eq!(kept.revision, newer, "{button:?}: the Run DRC's is kept");
        assert!(!app.document_state.pcb_drc.is_running_for(&path));
    }
}

/// #4093: a waiver needs a DRC run of the board, and a check is one: no
/// Run DRC first. The waiver takes the finding's `evidence.waiver_key`.
#[test]
fn a_finding_is_waived_after_a_check_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    let checked = report(&mut app, &path, &[]);
    let finding = clearance_finding(&checked).clone();
    let waiver_key = finding["evidence"]["waiver_key"].as_str().unwrap();
    // The check alone is what board_status and the checks stage read.
    let total = findings(&checked).len();
    let clearances = (findings(&checked).iter())
        .filter(|f| f["rule"] == "builtin::clearance")
        .count();
    let open_clearances = format!("builtin::clearance: {clearances} open findings");
    let status = board_query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["violations"], total, "{status}");
    assert_eq!(status["drc"]["waived"], 0, "{status}");
    let stage = checks_stage(&mut app, &path);
    assert_eq!(stage["state"], "failing", "{stage}");
    assert_eq!(stage["findings"], total, "{stage}");
    assert!(reasons(&stage).contains(&open_clearances), "{stage}");
    let id = AppCommandId::new("waive_drc_violation").expect("a catalog id");
    let operands = [
        format!("document={}", path.display()),
        format!("id={waiver_key}"),
        "text=reviewed".to_string(),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    let outcome = app.run_operands_settled(&id, &args).0;
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    // The waiver counts against the check's run with no check again.
    let status = board_query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["violations"], total, "{status}");
    assert_eq!(status["drc"]["waived"], 1, "{status}");
    let stage = checks_stage(&mut app, &path);
    assert_eq!(stage["findings"], total - 1, "{stage}");
    assert_eq!(stage["waived"], 1, "{stage}");
    assert!(!reasons(&stage).contains(&open_clearances), "{stage}");
    let waived = report(&mut app, &path, &[]);
    assert_eq!(waived["waived"][0]["waiver"]["key"], waiver_key, "{waived}");
}

/// The answer of query `id` on the board at `path`.
fn board_query(app: &mut Signex, id: &str, path: &Path) -> Value {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// The checks stage of `layout_plan_status` for the board at `path`.
fn checks_stage(app: &mut Signex, path: &Path) -> Value {
    let plan = board_query(app, "layout_plan_status", path);
    assert_eq!(plan["drc_current"], true, "{plan}");
    let stage = plan["stages"][3].clone();
    assert_eq!(stage["stage"], "checks", "{plan}");
    stage
}

/// A stage's reasons, one line each.
fn reasons(stage: &Value) -> Vec<String> {
    (stage["reasons"].as_array().expect("reasons").iter())
        .filter_map(|reason| reason.as_str().map(str::to_string))
        .collect()
}

/// Lines logged after `mark` that contain `text`.
fn logged(mark: Option<u64>, text: &str) -> Vec<String> {
    crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|message| message.contains(text))
        .collect()
}

#[test]
fn a_check_says_its_rule_text_in_the_report_not_in_messages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    let name = format!("nowhere_{}", Uuid::now_v7().simple());
    let text = format!(
        "rule {name} on clearance when net == \"NONE\" require clearance >= 1mm then error\nrule bad on via"
    );
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(&text),
            ..ProjectRules::default()
        },
    );
    let serial = drc_serial();
    let mark = crate::diagnostics::newest_entry_id();
    let checked = report(&mut app, &path, &[]);
    assert_eq!(logged(mark, "DRC"), Vec::<String>::new());
    assert!(
        warnings(&checked)
            .iter()
            .any(|w| w == "DRC rules: the rule text was not applied (syntax error)"),
        "{checked}"
    );
    assert!(
        warnings(&checked)
            .iter()
            .any(|w| w.starts_with("DRC DSL (project): ")),
        "{checked}"
    );
    // Run DRC says the same in Messages.
    let mark = crate::diagnostics::newest_entry_id();
    let _ = run_drc_held(&mut app, &path);
    assert!(
        !logged(mark, "the rule text was not applied").is_empty(),
        "Run DRC says it"
    );
    drop(serial);
}

/// #3919: a rule scoped to a net the board lacks is a remark, info only: not
/// in check_drc's warnings, and not lost, since Run DRC's notes and its
/// Messages still say it.
#[test]
fn a_rule_scope_that_matches_no_net_is_not_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let name = format!("nowhere_{}", Uuid::now_v7().simple());
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(&format!(
                "rule {name} on clearance when net == \"NONE\" require clearance >= 1mm then error"
            )),
            ..ProjectRules::default()
        },
    );
    let mark = crate::diagnostics::newest_entry_id();
    let checked = report(&mut app, &path, &[]);
    assert_eq!(logged(mark, &name), Vec::<String>::new());
    assert!(
        !warnings(&checked).iter().any(|w| w.contains(&name)),
        "{checked}"
    );
    open_board(&mut app, &path);
    let mark = crate::diagnostics::newest_entry_id();
    let ran = run_drc(&mut app, &path);
    let said = signex_drc::findings::run_notes(&ran);
    assert!(
        said.iter().any(|note| note.render_en_us().contains(&name)),
        "{said:?}"
    );
    assert!(!logged(mark, &name).is_empty(), "Run DRC says it");
}

/// The project of [`board_app`] listing a board `file` instead.
fn listing(dir: &tempfile::TempDir, file: &str) -> Signex {
    let (mut app, _) = board_app(dir);
    app.document_state.projects[0].data.pcb_file = Some(file.into());
    app
}

/// The job of a check of `path`, built as an agent's.
fn agent_job(app: &mut Signex, path: &Path) -> Result<signex_types::check::CheckReport, String> {
    app.agent.serving = true;
    let job = app.drc_check_job(path, app.document_state.projects.first());
    app.agent.serving = false;
    job()
}

#[test]
fn an_agent_check_does_not_read_a_board_outside_the_project_folder() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("outside-{}.snxpcb", Uuid::now_v7().simple());
    let outside = dir.path().parent().unwrap().join(&name);
    write_board(&outside, sample_board());
    let mut app = listing(&dir, &format!("../{name}"));
    let path = dir.path().join(format!("../{name}"));
    let why = agent_job(&mut app, &path).unwrap_err();
    // A person in the GUI may read it.
    let job = app.drc_check_job(&path, app.document_state.projects.first());
    let person = job();
    std::fs::remove_file(&outside).ok();
    assert!(why.contains("outside the project folder"), "{why}");
    assert!(person.is_ok(), "{person:?}");
}

#[test]
fn an_agent_check_does_not_read_an_oversized_board() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = listing(&dir, "big.snxpcb");
    let path = dir.path().join("big.snxpcb");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(crate::headless::MAX_FILE_BYTES + 1).unwrap();
    let why = agent_job(&mut app, &path).unwrap_err();
    assert!(why.contains("larger than"), "{why}");
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn an_agent_check_does_not_read_a_fifo() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = listing(&dir, "pipe.snxpcb");
    let path = dir.path().join("pipe.snxpcb");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let why = agent_job(&mut app, &path).unwrap_err();
    assert!(why.contains("not a regular file"), "{why}");
}

#[test]
fn a_board_that_cannot_be_read_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    std::fs::write(&path, "not a board").unwrap();
    let why = refusal(check(&mut app, &path, &[]));
    assert!(why.contains("could not be read"), "{why}");
    // A refused run is not numbered or kept.
    assert!(
        app.document_state
            .check_runs
            .baseline_of(1, "drc", &path)
            .is_err()
    );
}

/// A whole board under a name that is no board's is not read, and a name in
/// capital letters is.
#[test]
fn a_board_without_a_boards_name_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = listing(&dir, "main.txt");
    let path = dir.path().join("main.txt");
    write_board(&path, sample_board());
    let before = std::fs::read(&path).unwrap();
    let why = refusal(check(&mut app, &path, &[]));
    assert!(why.contains("is not read: its extension is .txt"), "{why}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let dir = tempfile::tempdir().unwrap();
    let mut app = listing(&dir, "MAIN.SNXPCB");
    let path = dir.path().join("MAIN.SNXPCB");
    write_board(&path, sample_board());
    assert!(!findings(&report(&mut app, &path, &[])).is_empty());
}

/// The clearance finding of `report` (GND and VCC tracks).
fn clearance_finding(report: &Value) -> &Value {
    findings(report)
        .iter()
        .find(|f| f["rule"] == "builtin::clearance")
        .unwrap_or_else(|| panic!("no clearance finding: {report}"))
}

/// #2307: `check_drc` reads the board-file waivers the DRC panel writes.
/// A finding's `evidence.waiver_key` is the id `waive_drc_violation`
/// takes; the waived finding moves to `waived`, and moving one of its
/// tracks by 0.05 mm lapses the waiver and brings the finding back.
#[test]
fn a_board_file_waiver_is_applied_and_lapses_when_its_track_moves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    open_board(&mut app, &path);
    run_drc(&mut app, &path);
    let before = report(&mut app, &path, &[]);
    let finding = clearance_finding(&before).clone();
    let waiver_key = finding["evidence"]["waiver_key"].as_str().unwrap();
    let id = AppCommandId::new("waive_drc_violation").expect("a catalog id");
    let operands = [
        format!("document={}", path.display()),
        format!("id={waiver_key}"),
        "text=reviewed".to_string(),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    let outcome = app.run_operands_settled(&id, &args).0;
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );

    let waived = report(&mut app, &path, &[]);
    assert!(
        !findings(&waived)
            .iter()
            .any(|f| f["rule"] == "builtin::clearance"),
        "{waived}"
    );
    assert_eq!(waived["waived"][0]["finding"]["key"], finding["key"]);
    assert_eq!(waived["waived"][0]["waiver"]["key"], waiver_key);
    assert_eq!(waived["waived"][0]["waiver"]["reason"], "reviewed");
    assert!(waived["lapsed"].as_array().unwrap().is_empty());

    let moved = track(2, 2, (0.0, 0.30), (10.0, 0.30));
    let command = signex_engine::pcb::BoardCommand::ReplaceItems {
        items: vec![signex_engine::pcb::BoardItem::Segment(moved)],
    };
    app.execute_board_commands(&path, vec![command], None)
        .expect("the track moves");
    let lapsed = report(&mut app, &path, &[]);
    assert_eq!(
        clearance_finding(&lapsed)["evidence"]["waiver_key"],
        waiver_key
    );
    assert!(lapsed["waived"].as_array().unwrap().is_empty(), "{lapsed}");
    assert_eq!(lapsed["lapsed"][0]["key"], waiver_key, "{lapsed}");
}
