//! #3067: every undo history the app keeps records who made each step and
//! answers `query_provenance` with it: a board, a symbol and a footprint
//! editor, a component row, and a project's rule and net-class histories.
//! Each history keeps the list consistent through undo and redo.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use signex_engine::{AppliedStep, StepOrigin, StepProvenance};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::document::DocumentKey;
use crate::keymap::AppCommandId;

fn by(command: &str, origin: StepOrigin) -> Arc<StepProvenance> {
    Arc::new(StepProvenance {
        command: command.to_string(),
        operands: Vec::new(),
        origin,
        client: None,
        rule: "ceiling-holds",
    })
}

/// `(history, command, origin)` of each step the query lists for `key`.
fn listed(app: &Signex, key: &DocumentKey) -> Vec<(String, Option<String>, String)> {
    let (_, histories) = super::provenance_of(&app.document_state, key, 0).expect("an answer");
    let Value::Array(steps) = super::steps_json(histories) else {
        panic!("a list");
    };
    steps
        .iter()
        .map(|step| {
            (
                step["history"].as_str().unwrap().to_string(),
                step["command"].as_str().map(str::to_string),
                step["origin"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn step(history: &str, command: Option<&str>, origin: &str) -> (String, Option<String>, String) {
    (
        history.to_string(),
        command.map(str::to_string),
        origin.to_string(),
    )
}

fn only(steps: Vec<AppliedStep>) -> AppliedStep {
    assert_eq!(steps.len(), 1, "{steps:?}");
    steps.into_iter().next().unwrap()
}

/// A board edited by a CLI request keeps the
/// command and the footprint it changed through undo and redo.
#[test]
fn a_board_step_made_by_a_request_is_listed_through_undo_and_redo() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let r1 = Uuid::from_u128(7);
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [{
            "uuid": r1, "reference": "R1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper", "locked": false,
            "properties": [{ "key": "Reference", "value": "R1", "layer": "TopSilkscreen" }]
        }]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let command = AppCommandId::new("set_footprint_text").unwrap();
    let document = format!("document={}", path.display());
    let operands = [
        document.as_str(),
        "designator=R1",
        "text=designator",
        "field=justify",
        "value=left",
    ];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    // A headless run's dispatch, stamped as `run_command_request` stamps a
    // CLI request (this test app was not booted headless).
    let cli = by("set_footprint_text", StepOrigin::Cli);
    let (outcome, _task) =
        app.stamped(&cli, |app| app.run_headless_command_in_test(&command, args));
    assert!(
        matches!(outcome, crate::app::command::CommandOutcome::Answered(_)),
        "{outcome:?}"
    );

    let key = DocumentKey::Pcb(path.clone());
    let made = step("board", Some("set_footprint_text"), "cli");
    assert_eq!(listed(&app, &key), std::slice::from_ref(&made));
    let engine = app.document_state.board_engine(&path).unwrap();
    let changed = only(engine.applied_steps_since(0)).changes.changed;
    assert_eq!(changed[0].kind, "footprint");
    assert_eq!(changed[0].id, r1.to_string());

    let engine = app.document_state.board_engine_mut(&path).unwrap();
    engine.undo().unwrap();
    assert!(listed(&app, &key).is_empty(), "undone");
    let engine = app.document_state.board_engine_mut(&path).unwrap();
    engine.redo().unwrap();
    assert_eq!(listed(&app, &key), [made], "redone");
}

/// A symbol file: a gesture, then a step a socket request made.
#[test]
fn a_symbol_editor_step_keeps_its_command_through_undo_and_redo() {
    use signex_library::{Symbol, SymbolFile};
    let mut app = crate::app::command::queries::tests::app_with(&[]);
    let path = PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let editor = crate::app::SymbolDocument::new(path.clone(), file);
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    let edit = |app: &mut Signex, name: &str| {
        let editor = app.document_state.symbol_editors.get_mut(&path).unwrap();
        editor.record_edit(None, |e| {
            e.draft.file.symbols.push(Symbol::empty(name));
            true
        });
    };
    edit(&mut app, "U1");
    app.stamped(&by("add_symbol", StepOrigin::Socket), |app| edit(app, "U2"));

    let key = DocumentKey::Symbol(path.clone());
    let gesture = step("symbol", None, "window");
    let made = step("symbol", Some("add_symbol"), "socket");
    assert_eq!(listed(&app, &key), [gesture.clone(), made.clone()]);
    let editor = &app.document_state.symbol_editors[&path];
    let added = &editor.applied_steps_since(0)[1].changes.added;
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].kind, "symbol");

    assert!(
        app.document_state
            .symbol_editors
            .get_mut(&path)
            .unwrap()
            .undo()
    );
    assert_eq!(listed(&app, &key), std::slice::from_ref(&gesture));
    assert!(
        app.document_state
            .symbol_editors
            .get_mut(&path)
            .unwrap()
            .redo()
    );
    assert_eq!(listed(&app, &key), [gesture, made]);
}

/// A footprint file: a step a CLI request made, renaming the file.
#[test]
fn a_footprint_editor_step_keeps_its_command_through_undo_and_redo() {
    use signex_library::FootprintFile;
    let mut app = crate::app::command::queries::tests::app_with(&[]);
    let path = PathBuf::from("/lib/t.snxfpt");
    let file = FootprintFile::from_footprint(signex_library::Footprint::empty("T"));
    let editor = crate::app::FootprintDocument::new(path.clone(), file);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.stamped(&by("rename_library", StepOrigin::Cli), |app| {
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        editor.record_edit(None, |e| {
            e.draft.file.display_name = "Renamed".into();
            true
        });
    });

    let key = DocumentKey::Footprint(path.clone());
    let made = step("footprint", Some("rename_library"), "cli");
    assert_eq!(listed(&app, &key), std::slice::from_ref(&made));
    let editor = &app.document_state.footprint_editors[&path];
    let changed = only(editor.applied_steps_since(0)).changes.changed;
    assert_eq!(changed[0].id, "display_name");

    assert!(
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .unwrap()
            .undo()
    );
    assert!(listed(&app, &key).is_empty());
    assert!(
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .unwrap()
            .redo()
    );
    assert_eq!(listed(&app, &key), [made]);
}

/// A component row: a step a socket request made names the field it set.
#[test]
fn a_component_row_step_keeps_its_command_through_undo_and_redo() {
    use crate::library::component_preview::{apply_inline_edit, test_row};
    use crate::library::messages::EditorMsg;
    use crate::library::state::{ComponentPreviewState, EditorAddress};
    let mut app = crate::app::command::queries::tests::app_with(&[]);
    let row = test_row();
    let address = EditorAddress::new(
        PathBuf::from("/lib/t.snxlib"),
        "t".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let preview = ComponentPreviewState::from_row(row);
    app.open_row_editor(address.clone(), preview);
    app.stamped(&by("set_lifecycle", StepOrigin::Socket), |app| {
        let mut preview = app.row_editor_mut(&address).unwrap();
        let lifecycle = signex_library::LifecycleState::Released;
        apply_inline_edit(&mut preview, EditorMsg::SetLifecycle(lifecycle));
    });

    let key = DocumentKey::Row(address.clone());
    let made = step("component_row", Some("set_lifecycle"), "socket");
    assert_eq!(listed(&app, &key), std::slice::from_ref(&made));
    let draft = &app.document_state.row_drafts[&address];
    let changes = only(draft.history.applied_steps_since(&draft.row, 0)).changes;
    assert!(
        changes.changed.iter().all(|field| field.kind == "field") && !changes.changed.is_empty(),
        "{changes:?}"
    );

    assert!(app.row_editor_mut(&address).unwrap().step_history(true));
    assert!(listed(&app, &key).is_empty());
    assert!(app.row_editor_mut(&address).unwrap().step_history(false));
    assert_eq!(listed(&app, &key), [made]);
}

/// A project's rule and net-class steps join its General steps in one
/// timeline, in the order they were made.
#[test]
fn a_projects_rule_and_net_class_steps_are_listed_with_its_settings() {
    use signex_engine::NetClassCommand;
    use signex_types::net_class::NetClass;
    use signex_types::project::ProjectRules;
    let mut app = crate::app::agent::tests::app_at_work();
    let id = app.document_state.projects[0].id;
    app.document_state.projects[0].data.rules = Some(ProjectRules::default());
    app.stamped(&by("set_min_slot", StepOrigin::Cli), |app| {
        let docs = &mut app.document_state;
        let before = app_rule_state(&docs.projects[0].data);
        docs.projects[0]
            .data
            .rules
            .as_mut()
            .unwrap()
            .set_min_slot(Some(0.3));
        docs.rules_history
            .entry(id)
            .or_default()
            .record_at(before, 0);
    });
    app.stamped(&by("add_net_class", StepOrigin::Socket), |app| {
        let docs = &mut app.document_state;
        let history = docs.net_class_history.entry(id).or_default();
        let class = NetClass::named("Power");
        let classes = &mut docs.projects[0].data.net_classes;
        history
            .apply(classes, NetClassCommand::Add { class })
            .unwrap();
    });

    let key = DocumentKey::Project(id);
    let rules = step("rules", Some("set_min_slot"), "cli");
    let classes = step("net_classes", Some("add_net_class"), "socket");
    assert_eq!(listed(&app, &key), [rules.clone(), classes.clone()]);
    let docs = &app.document_state;
    let classes_now = &docs.projects[0].data.net_classes;
    let added = only(docs.net_class_history[&id].applied_steps_since(classes_now, 0));
    assert_eq!(added.changes.added[0].id, "Power");

    let docs = &mut app.document_state;
    let history = docs.net_class_history.get_mut(&id).unwrap();
    assert!(history.undo(&mut docs.projects[0].data.net_classes));
    assert_eq!(listed(&app, &key), std::slice::from_ref(&rules));
    let docs = &mut app.document_state;
    let history = docs.net_class_history.get_mut(&id).unwrap();
    assert!(history.redo(&mut docs.projects[0].data.net_classes));
    assert_eq!(listed(&app, &key), [rules, classes]);
}

fn app_rule_state(
    data: &signex_types::project::ProjectData,
) -> crate::app::state::rules_history::RuleState {
    crate::app::state::rules_history::RuleState {
        rules: data.rules.clone(),
        router_tool_diameter: data.router_tool_diameter(),
        router_tool_unread: None,
    }
}
