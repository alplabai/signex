//! #3749: Execute with only the schematic's rules and net classes pending
//! (no board row ticked) meets the same checks as one with rows, and a
//! held project, or a class half the table refuses, stores neither half.

use std::sync::{Arc, Mutex};

use signex_i18n_ids::{Translatable, UserText};
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::schematic::{NetRules, Point, SchDirective, SchematicSheet};

use super::UpdatePcbMsg;
use super::tests::headless_project_with_sheet;
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::{Message, Signex};
use crate::extension::{EditKind, EditRequest, Extension, ExtensionHost, LeaseRefused};

pub(super) const BOARD: &str =
    include_str!("../../../../signex-types/tests/corpus/pcb/real/linear-regulator.snxpcb");

/// The sample sheet with a Net Parameters directive on its first wire: net
/// class HS with a 0.3 mm width, so one class and one rule are pending and
/// no board row differs.
pub(super) fn class_and_rule_sheet() -> SchematicSheet {
    let mut sheet = SnxSchematic::parse(crate::sample_project::SHEET_SOURCE)
        .expect("the sample sheet parses")
        .sheet;
    let wire = sheet.wires.first().expect("a wire").clone();
    sheet.directives.push(SchDirective::NetParameters {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(
            (wire.start.x + wire.end.x) / 2.0,
            (wire.start.y + wire.end.y) / 2.0,
        ),
        net_class: Some("HS".to_string()),
        diff_pair_class: None,
        rules: NetRules {
            width_mm: Some(0.3),
            ..NetRules::default()
        },
        show_on_flag: false,
        display: Default::default(),
    });
    sheet
}

fn fixture(dir: &std::path::Path) -> Signex {
    let board = SnxPcb::parse(BOARD).expect("the corpus board parses").board;
    headless_project_with_sheet(dir, board, class_and_rule_sheet())
}

fn send(app: &mut Signex, msg: UpdatePcbMsg) {
    let task = app.update(Message::from(msg));
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("settled");
}

/// Open the dialog on the project and wait for its list.
fn open_dialog(app: &mut Signex) {
    let project = app.document_state.active_project.expect("a project");
    send(app, UpdatePcbMsg::RequestedForProject(project));
    let state = app.ui_state.update_pcb.as_ref().expect("the dialog");
    assert!(state.is_ready(), "{:?}", state.failure());
    assert_eq!(state.execute_count(), 0, "no board row differs");
}

fn has_class(app: &Signex, name: &str) -> bool {
    let table = &app.document_state.projects[0].data.net_classes;
    table.iter().any(|c| c.name == name)
}

fn validation_failed(app: &Signex) -> bool {
    app.ui_state
        .update_pcb
        .as_ref()
        .and_then(|state| state.validation.as_ref())
        .is_some_and(Result::is_err)
}

/// A sheet the list was read from was edited since: Execute is refused and
/// neither the classes nor the rules of the stale snapshot are stored.
#[test]
fn a_stale_list_with_only_classes_and_rules_executes_nothing() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = fixture(tmp.path());
    open_dialog(&mut app);

    let sheet = tmp.path().join("demo.snxsch");
    let edited = app.document_state.remove_engine(&sheet).expect("the sheet");
    let reopened = signex_engine::Engine::new(edited.document().clone()).expect("an engine");
    app.document_state.insert_engine(sheet, reopened);
    assert!(app.update_pcb_stale());

    send(&mut app, UpdatePcbMsg::ExecuteRequested);
    assert!(!has_class(&app, "HS"), "the stale class is not stored");
    assert!(
        app.document_state.projects[0].data.rules.is_none(),
        "the stale rule is not stored"
    );
    assert!(validation_failed(&app), "the dialog says why");
}

/// The project is held by an extension: its lease refuses the rule half
/// before the class half, so nothing is stored and the dialog says Execute
/// did not run.
#[test]
fn a_refused_class_half_leaves_the_rules_unstored() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (host, book) = holder_host();
    let mut app = fixture(tmp.path()).with_extensions(host);
    open_dialog(&mut app);
    hold(&book, &tmp.path().join("demo.snxprj"));

    send(&mut app, UpdatePcbMsg::ExecuteRequested);
    assert!(!has_class(&app, "HS"));
    assert!(
        app.document_state.projects[0].data.rules.is_none(),
        "nothing stored when Execute did not run"
    );
    assert!(validation_failed(&app));
}

/// The class half fails on its own (a directive names the reserved class
/// "(none)", which the table refuses): the rules are not stored either, and
/// the dialog says Execute did not run.
#[test]
fn a_class_half_the_table_refuses_leaves_the_rules_unstored() {
    let tmp = tempfile::tempdir().expect("tmp");
    let board = SnxPcb::parse(BOARD).expect("the corpus board parses").board;
    let mut sheet = class_and_rule_sheet();
    // Off every wire: it names a class and carries no rule.
    sheet.directives.push(SchDirective::NetParameters {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(-500.0, -500.0),
        net_class: Some(signex_types::net_class::NO_CLASS_ENTRY.to_string()),
        diff_pair_class: None,
        rules: NetRules::default(),
        show_on_flag: false,
        display: Default::default(),
    });
    let mut app = headless_project_with_sheet(tmp.path(), board, sheet);
    open_dialog(&mut app);

    send(&mut app, UpdatePcbMsg::ExecuteRequested);
    assert!(!has_class(&app, "HS"));
    assert!(
        app.document_state.projects[0].data.rules.is_none(),
        "the rules are not stored when the classes are refused"
    );
    assert!(validation_failed(&app), "the dialog says why");
}

/// Once armed, grants the first edit of a project file and refuses every
/// later one: the rules commit lands and the class half after it fails.
struct LateRefusal {
    /// `None` until armed, then the project-file edits asked since.
    asks: Arc<Mutex<Option<usize>>>,
}

impl Extension for LateRefusal {
    fn name(&self) -> &str {
        "late_refusal"
    }

    fn document_lease(&self, request: &EditRequest<'_>) -> Result<(), LeaseRefused> {
        let project_file = request.document.extension().is_some_and(|e| e == "snxprj");
        let mut asks = self.asks.lock().expect("the count");
        let Some(asked) = asks.as_mut().filter(|_| project_file) else {
            return Ok(());
        };
        if request.kind != EditKind::Edit {
            return Ok(());
        }
        *asked += 1;
        if *asked == 1 {
            return Ok(());
        }
        let reason = Translatable::verbatim(UserText::new("held after the rules"));
        Err(LeaseRefused::new(reason))
    }
}

/// The class half fails after the rules were stored: the rules go back to
/// what they were before Execute, with no undo or redo step left of them,
/// and the dialog reports a failure.
#[test]
fn a_class_half_failing_after_the_rules_were_stored_rolls_them_back() {
    let tmp = tempfile::tempdir().expect("tmp");
    let asks = Arc::new(Mutex::new(None));
    let refusal = LateRefusal {
        asks: Arc::clone(&asks),
    };
    let host = ExtensionHost::install(vec![Box::new(refusal)]).expect("installs");
    let mut app = fixture(tmp.path()).with_extensions(host);
    open_dialog(&mut app);
    let project = app.document_state.projects[0].id;
    let before = app.rule_state_of(project).expect("the project");
    *asks.lock().expect("the count") = Some(0);

    send(&mut app, UpdatePcbMsg::ExecuteRequested);
    assert_eq!(
        *asks.lock().expect("the count"),
        Some(2),
        "the rules commit was granted and the class half refused"
    );
    assert!(!has_class(&app, "HS"));
    assert_eq!(
        app.rule_state_of(project),
        Some(before),
        "the rules are back as they were"
    );
    let history = app.document_state.rules_history.get(&project);
    assert!(
        history.is_none_or(|h| !h.can_undo() && !h.can_redo()),
        "no step of the rolled-back rules is left"
    );
    assert!(validation_failed(&app), "the dialog reports a failure");
}

/// The start of the note an earlier build gave an apply that wrote net
/// classes or design rules, retired with #4078 part (b): `revert` takes
/// them back.
const REVERT_LEAVES_START: &str = "`revert` of this run's group";

fn answered(outcome: crate::app::command::CommandOutcome) -> serde_json::Value {
    match outcome {
        crate::app::command::CommandOutcome::Answered(value) => value,
        other => panic!("answered: {other:?}"),
    }
}

fn says_revert_leaves(answer: &serde_json::Value) -> bool {
    let notes = answer["notes"].as_array().expect("notes");
    notes.iter().any(|note| {
        note.as_str()
            .is_some_and(|text| text.starts_with(REVERT_LEAVES_START))
    })
}

/// #4078 part (b): an `update_pcb_from_schematic` apply that
/// writes net classes and rules no longer says `revert` leaves them (it
/// takes them back now), and with its board already open it names nothing
/// in `left_in_place`; neither does a dry run, nor an apply that writes
/// neither. Fails on b793564e2, whose apply adds that note.
#[test]
fn an_apply_writing_classes_and_rules_has_no_revert_note() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = fixture(tmp.path());
    let document = super::tests::document(tmp.path());

    let dry = answered(super::tests::run(&mut app, &[&document, "dry_run=true"]));
    assert!(!says_revert_leaves(&dry), "{dry}");
    assert!(dry.get("left_in_place").is_none(), "{dry}");

    let rules_before = app.document_state.projects[0].data.rules.clone();
    let applied = answered(super::tests::run(&mut app, &[&document, "apply=true"]));
    assert!(has_class(&app, "HS"), "the class was written");
    let rules_after = &app.document_state.projects[0].data.rules;
    assert_ne!(rules_after, &rules_before, "the rules were written");
    assert!(!says_revert_leaves(&applied), "no note: {applied}");
    assert!(
        applied.get("left_in_place").is_none(),
        "the board was open: {applied}"
    );

    let plain = tempfile::tempdir().expect("tmp");
    let mut app = super::tests::headless_project(plain.path());
    let document = super::tests::document(plain.path());
    let neither = answered(super::tests::run(&mut app, &[&document, "apply=true"]));
    assert_eq!(neither["dry_run"], false, "{neither}");
    assert!(!says_revert_leaves(&neither), "{neither}");
    assert!(neither.get("left_in_place").is_none(), "{neither}");
}

/// #4078 part (a): an apply read as a command client's run that changes a
/// board value and writes a net class and a rule lands in one group whose
/// record names the board and the project's net-class and rules histories,
/// and the step of each history carries the group. Fails on the code before
/// part (a): the record names the board alone and neither project step has
/// a group.
#[test]
fn an_applys_group_records_its_net_classes_and_rules() {
    use crate::app::command::{RequestOutcome, RequestSurface};
    let tmp = tempfile::tempdir().expect("tmp");
    let mut sheet = class_and_rule_sheet();
    let r1 = sheet.symbols.iter_mut().find(|s| s.reference == "R1");
    let r1 = r1.expect("R1 on the sample sheet");
    r1.value = format!("{}0", r1.value);
    let board = SnxPcb::parse(BOARD).expect("the corpus board parses").board;
    let mut app = super::tests::headless_project_with_sheet(tmp.path(), board, sheet);
    let document = super::tests::document(tmp.path());

    let watch = app.watch_run();
    let outcome = super::tests::run(&mut app, &[&document, "apply=true"]);
    let outcome = RequestOutcome::of("update_pcb_from_schematic", outcome);
    let landed = app.with_landed_group(outcome, watch, RequestSurface::Headless);

    let group = landed.undo_group().expect("the apply lands in a group");
    assert!(has_class(&app, "HS"), "the class was written");
    let docs = &app.document_state;
    let project = docs.projects[0].id;
    let record = &docs.undo_groups[&group];
    assert_eq!(record.boards, [tmp.path().join("demo.snxpcb")]);
    assert_eq!(record.classes, [project], "the net-class history");
    assert_eq!(record.rules, [project], "the rules history");
    let classes = &docs.net_class_history[&project];
    assert_eq!(classes.next_undo_group(), Some(group));
    assert_eq!(docs.rules_history[&project].next_undo_group(), Some(group));
}
