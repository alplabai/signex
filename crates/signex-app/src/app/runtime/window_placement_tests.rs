//! #2021 - an undocked window on a child sheet of another project, opened
//! from the Projects tree (no recorded placement), shows and edits the
//! default placement of that project's hierarchy, as the main window does.

use iced::Task;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::state::WindowKind;
use crate::test_scope::OwnLines;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::InstancePath;

const A: u128 = 1;
const B: u128 = 2;

fn placement(n: u128) -> InstancePath {
    InstancePath::from_chain(vec![Uuid::from_u128(n)])
}

fn write_sheet(path: &std::path::Path, sheet: signex_types::schematic::SchematicSheet) {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

struct Fixture {
    app: Signex,
    window: iced::window::Id,
    child: std::path::PathBuf,
    _dirs: [tempfile::TempDir; 2],
}

/// Project B places `child` twice (A, B), with no per-placement entries so
/// every placement reads the shared reference `R1`. Project A is focused in
/// the main window; `child` is open in an undocked window, opened by path.
fn fixture() -> Fixture {
    fixture_with(Opts::default())
}

#[derive(Default)]
struct Opts {
    /// Leave the hierarchies unread, as before their assemblies land.
    pending: bool,
    /// The declared project has no root sheet.
    rootless: bool,
    /// Placement A reads `R7` from an instance entry, not `reference`.
    entry_for_a: bool,
}

fn fixture_with(opts: Opts) -> Fixture {
    let _ = crate::diagnostics::init_logging();
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (top, child) = (
        dir_b.path().join("top.snxsch"),
        dir_b.path().join("child.snxsch"),
    );
    let mut top_sheet = sheet_with_net("R_TOP", "TOP_NET", &["child.snxsch", "child.snxsch"]);
    for (cs, (name, id)) in top_sheet.child_sheets.iter_mut().zip([("A", A), ("B", B)]) {
        cs.name = name.to_string();
        cs.uuid = Uuid::from_u128(id);
    }
    write_sheet(&top, top_sheet);
    let mut child_sheet = sheet_with_net("R1", "CHILD_NET", &[]);
    if opts.entry_for_a {
        child_sheet.symbols[0].instances = vec![signex_types::schematic::SymbolInstance {
            project: "p".into(),
            path: placement(A).to_string(),
            reference: "R7".into(),
            unit: 1,
        }];
    }
    write_sheet(&child, child_sheet);
    let main_sheet = dir_a.path().join("main.snxsch");
    write_sheet(&main_sheet, sheet_with_net("R_MAIN", "MAIN_NET", &[]));

    let mut app = app_workspace(&dir_b.path().to_string_lossy(), &["top.snxsch"]);
    if opts.rootless {
        app.document_state.projects[0].data.schematic_root = None;
    }
    let mut other = app_workspace(&dir_a.path().to_string_lossy(), &["main.snxsch"])
        .document_state
        .projects
        .remove(0);
    other.id = app.document_state.mint_project_id();
    other.path = dir_a.path().join("ProjectA.snxprj");
    app.document_state.projects.push(other);

    app.open_or_focus_sheet_path(top);
    app.open_or_focus_sheet_path(child.clone());
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: child.clone(),
            title: "child".to_string(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    app.open_or_focus_sheet_path(main_sheet);
    app.refresh_panel_ctx();
    if !opts.pending {
        app.settle_navigator();
    }
    assert_eq!(app.document_view.tab_placements.get(&child), None);
    Fixture {
        app,
        window,
        child,
        _dirs: [dir_a, dir_b],
    }
}

fn edit_in_window(f: &mut Fixture, value: &str) {
    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let value = value.to_string();
    let _ = f.app.run_in_window(f.window, true, |app| {
        let commands = app
            .designator_edit_commands(symbol, value)
            .unwrap_or_default();
        app.apply_engine_commands(commands, true, true);
        Task::none()
    });
}

#[test]
fn a_designator_edit_in_a_window_of_another_project_changes_its_placement_only() {
    let mut f = fixture();
    edit_in_window(&mut f, "R9");

    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].clone();
    assert_eq!(symbol.reference, "R1", "the shared reference is untouched");
    assert_eq!(symbol.designator_in(&placement(A)), "R9");
    assert_eq!(symbol.designator_in(&placement(B)), "R1");
}

#[test]
fn the_window_canvas_shows_the_default_placements_designators() {
    let mut f = fixture();
    edit_in_window(&mut f, "R9");
    f.app.settle_navigator();

    let id = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let canvas = &f.app.interaction_state.canvases[&f.window];
    assert_eq!(canvas.designators.get(&id).map(String::as_str), Some("R9"));
}

fn refusals_logged() -> usize {
    crate::diagnostics::logged_count("Designator edit refused")
}

#[test]
fn an_edit_refused_for_want_of_a_hierarchy_writes_nothing_and_says_why() {
    let mut f = fixture_with(Opts {
        pending: true,
        ..Opts::default()
    });
    let before = refusals_logged();
    edit_in_window(&mut f, "R9");

    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].clone();
    assert_eq!(symbol.reference, "R1");
    assert_eq!(symbol.designator_in(&placement(A)), "R1");
    assert_eq!(symbol.designator_in(&placement(B)), "R1");
    assert!(
        refusals_logged() > before,
        "nothing reached the Messages panel"
    );
}

/// #4063: a refused designator edit answers with its reason, not only a
/// generic text, while the window's edit still writes nothing.
#[test]
fn a_refused_designator_edit_answers_with_the_reason() {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let mut f = fixture_with(Opts {
        pending: true,
        ..Opts::default()
    });
    let why = f
        .app
        .designator_write_refusal(&f.child)
        .expect("a pending hierarchy refuses the write");
    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let mut refused: Option<String> = None;
    let mut answer: Option<String> = None;
    let _ = f.app.run_in_window(f.window, true, |app| {
        refused = app.designator_edit_commands(symbol, "R9".into()).err();
        let item = SelectedItem::new(symbol, SelectedKind::Symbol);
        let target = signex_engine::TextTarget::SymbolReference(symbol);
        answer = app
            .set_object_text(item, target, "R9")
            .err()
            .map(|r| r.reason);
        Task::none()
    });

    assert_eq!(
        refused.as_deref(),
        Some(why),
        "the refusal carries the reason"
    );
    let answer = answer.expect("the command is refused");
    assert!(
        answer.starts_with("the designator cannot be written on this sheet: "),
        "{answer}"
    );
    assert!(
        answer.ends_with(why),
        "the answer names the reason: {answer}"
    );
    let stored = f.app.document_state.engines[&f.child].document().symbols[0].clone();
    assert_eq!(stored.reference, "R1", "nothing is written");
    assert_eq!(stored.designator_in(&placement(A)), "R1");
}

/// `set_object_text` of the child's part: its designator becomes `R9`, on the
/// sheet in view or on the one `document` names.
fn run_designator(f: &mut Fixture, document: bool) -> CommandOutcome {
    let command = crate::keymap::AppCommandId::new("set_object_text").expect("a catalog id");
    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let mut operands = vec![
        format!("id={symbol}"),
        "field=designator".to_string(),
        "value=R9".to_string(),
    ];
    operands.extend(document.then(|| format!("document={}", f.child.display())));
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands");
    f.app.run_operands_settled(&command, &args).0
}

fn refused(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// #2326: with the child in view the command edits and answers the placement
/// the sheet shows, in one undo step; the other placement keeps its own.
#[test]
fn the_command_sets_the_designator_of_the_placement_in_view() {
    for document in [false, true] {
        let mut f = fixture();
        assert!(f.app.open_or_focus_sheet_path(f.child.clone()));
        f.app.settle_hierarchy();

        let outcome = run_designator(&mut f, document);

        let CommandOutcome::Answered(answer) = outcome else {
            panic!("not answered: {outcome:?}");
        };
        let text = serde_json::json!({ "field": "designator", "value": "R9" });
        assert_eq!(answer["text"], text);
        let engine = (f.app.document_state.engines.get_mut(&f.child)).expect("the child");
        let symbol = engine.document().symbols[0].clone();
        assert_eq!(symbol.reference, "R1", "the shared reference is untouched");
        assert_eq!(symbol.designator_in(&placement(A)), "R9");
        assert_eq!(symbol.designator_in(&placement(B)), "R1");
        assert!(engine.undo().expect("it undoes").is_some());
        assert!(!engine.can_undo(), "one step");
    }
}

/// #2326: a sheet that is not in view has no placement the command could
/// name, so it is refused, and nothing is said in Messages.
#[test]
fn the_command_sets_no_designator_on_a_sheet_behind_the_view() {
    let mut f = fixture();
    let own = OwnLines::begin();

    let reason = refused(run_designator(&mut f, true));

    assert_eq!(
        reason,
        "a designator is set on the sheet in view, whose placement it names"
    );
    assert_eq!(own.count("Designator edit refused"), 0);
    assert!(!f.app.document_state.engines[&f.child].can_undo());
}

/// #2326: while the hierarchy is unread the command is refused with the
/// reason, said once in Messages; a read-only sheet is named before it.
#[test]
fn the_command_says_once_why_a_designator_cannot_be_written() {
    let mut f = fixture_with(Opts {
        pending: true,
        ..Opts::default()
    });
    assert!(f.app.open_or_focus_sheet_path(f.child.clone()));
    let why = (f.app.designator_write_refusal(&f.child)).expect("a pending hierarchy refuses");
    let own = OwnLines::begin();

    let reason = refused(run_designator(&mut f, false));

    assert_eq!(
        reason,
        format!("the designator cannot be written on this sheet: {why}")
    );
    // A log line is cut to the length Messages keeps; the answer is whole.
    let line = crate::diagnostics::compact_message(&format!("Designator edit refused: {why}."));
    assert_eq!(own.count(&line), 1, "{:?}", own.messages());
    assert!(!f.app.document_state.engines[&f.child].can_undo());

    let mut sheet = f.app.document_state.engines[&f.child].document().clone();
    sheet.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    f.app.document_state.engines.insert(f.child.clone(), engine);
    let reason = refused(run_designator(&mut f, false));
    assert!(reason.contains("is read-only"), "{reason}");
    assert_eq!(own.count("Designator edit refused"), 1, "not again");
}

#[test]
fn a_project_with_no_root_sheet_keeps_writing_the_reference() {
    let mut f = fixture_with(Opts {
        rootless: true,
        ..Opts::default()
    });
    edit_in_window(&mut f, "R9");

    let symbol = f.app.document_state.engines[&f.child].document().symbols[0].clone();
    assert_eq!(symbol.reference, "R9");
    assert!(
        f.app.designator_write_refusal(&f.child).is_none(),
        "no hierarchy will come: no refusal"
    );
}

#[test]
fn the_root_sheet_is_never_refused() {
    let f = fixture_with(Opts {
        pending: true,
        ..Opts::default()
    });
    let top = f._dirs[1].path().join("top.snxsch");
    assert!(f.app.designator_write_refusal(&top).is_none());
    assert!(f.app.designator_write_refusal(&f.child).is_some());
}

#[test]
fn a_window_shows_its_default_placements_designator_before_any_edit() {
    let f = fixture_with(Opts {
        entry_for_a: true,
        ..Opts::default()
    });
    let id = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let canvas = &f.app.interaction_state.canvases[&f.window];
    assert_eq!(canvas.designators.get(&id).map(String::as_str), Some("R7"));
}

#[test]
fn a_stale_assembly_is_dropped_and_the_current_one_redraws_the_window() {
    use crate::app::project_sheets::open_sheets_snapshot;
    use crate::app::runtime::navigator_ctx::assemble_navigator;
    let mut f = fixture_with(Opts {
        pending: true,
        entry_for_a: true,
        ..Opts::default()
    });
    let hierarchies = &mut f.app.document_view.window_hierarchies;
    hierarchies.abandon_running();
    let (generation, request) = hierarchies.begin_all().remove(0);
    let root = request.root.clone();
    let assembly = assemble_navigator(&open_sheets_snapshot(&f.app.document_state), request);
    let id = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let deliver = |app: &mut Signex, generation: u64| {
        let message =
            crate::app::Message::Project(crate::app::ProjectMsg::WindowHierarchyAssembled(
                root.clone(),
                generation,
                Ok(Box::new(assembly.clone())),
            ));
        let _ = app.update(message);
    };
    let shown = |app: &Signex| {
        app.interaction_state.canvases[&f.window]
            .designators
            .get(&id)
            .cloned()
    };

    deliver(&mut f.app, generation + 1);
    assert_eq!(shown(&f.app), None, "a stale answer is dropped");
    deliver(&mut f.app, generation);
    assert_eq!(
        shown(&f.app).as_deref(),
        Some("R7"),
        "the current one lands"
    );
}

#[test]
fn find_replace_leaves_the_designators_of_a_sheet_it_cannot_place() {
    use crate::find_replace::FindReplaceMsg;
    let mut f = fixture_with(Opts {
        pending: true,
        ..Opts::default()
    });
    let _ = f.app.run_in_window(f.window, true, |app| {
        app.update(crate::app::Message::FindReplaceMsg(
            FindReplaceMsg::QueryChanged("R1".into()),
        ))
    });
    let kinds: Vec<_> = f
        .app
        .ui_state
        .find_replace
        .matches
        .iter()
        .map(|m| m.hit.kind)
        .collect();
    assert!(
        !kinds.contains(&signex_engine::FindKind::Designator),
        "{kinds:?}"
    );
}

#[test]
fn a_window_of_the_navigators_own_project_keeps_its_designators() {
    let mut f = fixture_with(Opts {
        entry_for_a: true,
        ..Opts::default()
    });
    let top = f._dirs[1].path().join("top.snxsch");
    f.app.open_or_focus_sheet_path(top);
    f.app.refresh_panel_ctx();
    f.app.settle_navigator();
    f.app.refresh_window_designators();

    let id = f.app.document_state.engines[&f.child].document().symbols[0].uuid;
    let canvas = &f.app.interaction_state.canvases[&f.window];
    assert_eq!(canvas.designators.get(&id).map(String::as_str), Some("R7"));
}
