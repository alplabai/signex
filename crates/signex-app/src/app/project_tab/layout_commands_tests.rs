//! What `create_module`, `add_module_members` and `set_net_drawing_policy`
//! share (#2326): which names count as found, what is refused first, and a
//! project another editor holds.

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::project::{Module, NetPolicy, PolicyTarget};

use super::layout_rules_tests::{answer, layout_app, project_path, refusal};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::core::call_context::{CallContext, IndexedNames};
use crate::app::document_ids::DocumentTarget;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::app::state::commands::{CORE_COMMANDS, CommandPlan, ProjectAnswer, ProjectPlan};
use crate::keymap::AppCommandId;

const NOT_FOUND: &str = "not_found_in_open_sheets";

/// Take the label `X` off the open top sheet, as if it was deleted since the
/// net index was built.
fn drop_the_label_x(app: &mut Signex) {
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let mut without = app.document_state.engines[&sheet].document().clone();
    without.labels.retain(|label| label.text != "X");
    let engine = signex_engine::Engine::new(without).expect("engine");
    app.document_state.engines.insert(sheet, engine);
}

fn modules(app: &Signex) -> Vec<Module> {
    let layout = app.document_state.projects[0].data.layout.as_ref();
    layout.map(|l| l.modules.clone()).unwrap_or_default()
}

/// The refusal of `id` run with exactly `operands`.
fn refusal_of(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    match app.run_operands(&command, &args).0 {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

/// U1 to U3 are on the closed child sheet: only the net index knows them.
#[test]
fn a_part_of_a_closed_sheet_is_found_in_the_last_net_index() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    let create = ["title=IO", "members=U1,U9", "dry_run=true"];
    let without_index = answer(&mut app, "create_module", &create);
    assert_eq!(without_index[NOT_FOUND], json!(["U1", "U9"]));

    app.settle_net_index_blocking();

    let created = answer(&mut app, "create_module", &["title=IO", "members=U1,U9"]);
    assert_eq!(created[NOT_FOUND], json!(["U9"]));
    let added = answer(
        &mut app,
        "add_module_members",
        &["id=io", "members=U8, U2,U3"],
    );
    assert_eq!(added[NOT_FOUND], json!(["U8"]));
}

/// The core looks a name up in the open sheets and in the index names that
/// come with the call; it reads no index of its own.
#[test]
fn the_core_takes_the_index_names_from_the_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    app.settle_net_index_blocking();
    let document = DocumentTarget::Path(project_path(&app).display().to_string());
    let noted = |id: &str, operands: [(&str, &str); 2], indexed_names: IndexedNames| {
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(core, _)| *core == id)
            .expect("a command of the core");
        let call = CallContext {
            indexed_names,
            ..app.call_context(app.resolve_document_target(&document))
        };
        let operands = operands
            .map(|(name, value)| (name.to_string(), OperandValue::Text(value.to_string())))
            .into();
        match handler(&app.document_state, &call, &operands) {
            Ok(CommandPlan::Project(ProjectPlan {
                answer: ProjectAnswer::Planned(answer),
                ..
            })) => answer[NOT_FOUND].clone(),
            Ok(CommandPlan::LayoutRules(plan)) => plan.answer[NOT_FOUND].clone(),
            other => panic!("{id}: {other:?}"),
        }
    };
    let create = [("title", "IO"), ("members", "U1")];
    let policy = [("target", "net:FAR"), ("policy", "label")];
    let indexed = || IndexedNames {
        nets: ["FAR".to_string()].into(),
        parts: ["U1".to_string()].into(),
    };

    let none = IndexedNames::default;
    assert_eq!(noted("create_module", create, none()), json!(["U1"]));
    assert_eq!(noted("create_module", create, indexed()), json!([]));
    let id = "set_net_drawing_policy";
    assert_eq!(noted(id, policy, none()), json!(["FAR"]));
    assert_eq!(noted(id, policy, indexed()), json!([]));
}

/// The index only feeds a note, so an old one counts.
#[test]
fn a_net_of_an_old_index_is_found() {
    let dir = tempfile::tempdir().expect("tempdir");
    let policy = ["target=net:X", "policy=label", "dry_run=true"];

    let mut app = layout_app(&dir);
    drop_the_label_x(&mut app);
    let without_index = answer(&mut app, "set_net_drawing_policy", &policy);
    assert_eq!(without_index[NOT_FOUND], json!(["X"]));

    let mut app = layout_app(&dir);
    app.settle_net_index_blocking();
    drop_the_label_x(&mut app);
    let with_old_index = answer(&mut app, "set_net_drawing_policy", &policy);
    assert_eq!(with_old_index[NOT_FOUND], json!([]));
}

#[test]
fn taking_out_a_policy_row_notes_nothing_and_without_a_row_it_notes_the_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    for target in ["target=net:NOPE", "target=class:NOPE"] {
        let set = answer(
            &mut app,
            "set_net_drawing_policy",
            &[target, "policy=label"],
        );
        assert_eq!(set[NOT_FOUND], json!(["NOPE"]), "{target}");
        let none = [target, "policy=none"];
        let removed = answer(&mut app, "set_net_drawing_policy", &none);
        assert_eq!(removed["changed"], true, "{target}");
        assert_eq!(removed[NOT_FOUND], json!([]), "{target}");
        let again = answer(&mut app, "set_net_drawing_policy", &none);
        assert_eq!(again["changed"], false, "{target}");
        assert_eq!(again[NOT_FOUND], json!(["NOPE"]), "{target}");
    }
}

/// A `document` of no project is refused before the other operands.
#[test]
fn a_document_that_is_not_open_is_refused_before_the_other_operands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    let ghost = format!("document={}", dir.path().join("ghost.snxsch").display());
    for (id, operands) in [
        ("create_module", ["title=IO", "members= , "]),
        ("add_module_members", ["id=nope", "members=U1"]),
        ("set_net_drawing_policy", ["target=bus:X", "policy=wire"]),
    ] {
        let why = refusal_of(&mut app, id, &[&ghost, operands[0], operands[1]]);
        assert!(why.starts_with("The layout edit was refused: "), "{why}");
        assert!(why.contains("ghost.snxsch"), "{id}: {why}");
    }
}

#[test]
fn a_bad_policy_target_is_refused_before_a_bad_policy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    let why = refusal(
        &mut app,
        "set_net_drawing_policy",
        &["target=bus:X", "policy=wire"],
    );
    assert!(why.contains("bus:X") && !why.contains("wire"), "{why}");
}

/// The holder is asked only for an edit that would be stored: a dry run and
/// an edit that changes nothing answer, and a bad edit says its own reason.
#[test]
fn a_held_project_refuses_the_edit_with_the_holders_reason() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir).with_extensions(host);
    let _ = answer(&mut app, "create_module", &["title=IO", "members=U1"]);
    let _ = answer(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=label"],
    );
    let (layout, rules) = {
        let data = &app.document_state.projects[0].data;
        (data.layout.clone(), data.rules.clone())
    };
    hold(&book, &project_path(&app));

    for (id, edit) in [
        ("create_module", ["title=Supply", "members=U2"]),
        ("add_module_members", ["id=io", "members=U2"]),
        ("set_net_drawing_policy", ["target=net:X", "policy=port"]),
    ] {
        let why = refusal(&mut app, id, &edit);
        assert!(why.starts_with("The layout edit was refused: "), "{why}");
        assert!(why.contains(HELD_REASON), "{id}: {why}");
        let dry = answer(&mut app, id, &[edit[0], edit[1], "dry_run=true"]);
        assert_eq!(dry["changed"], true, "{id}");
    }
    for (id, same) in [
        ("add_module_members", ["id=io", "members=U1"]),
        ("set_net_drawing_policy", ["target=net:X", "policy=label"]),
    ] {
        let answered = answer(&mut app, id, &same);
        assert_eq!(answered["changed"], false, "{id}");
    }
    let why = refusal(&mut app, "add_module_members", &["id=nope", "members=U2"]);
    assert!(why.contains("has no module nope"), "{why}");

    let data = &app.document_state.projects[0].data;
    assert_eq!((&data.layout, &data.rules), (&layout, &rules));
}

/// The Modules panel and the canvas menus say a refusal in the command's
/// words.
#[test]
fn an_edit_from_the_window_is_refused_in_the_words_of_the_command() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir).with_extensions(host);
    let id = app.document_state.projects[0].id;
    let unknown = refusal(&mut app, "add_module_members", &["id=nope", "members=U2"]);
    let from_the_panel = app.edit_modules_from_ui(id, |layout| {
        let moved = layout.add_module_members("nope", &["U2".to_string()])?;
        Ok((Some("nope".to_string()), moved))
    });
    assert_eq!(from_the_panel, Err(unknown));

    hold(&book, &project_path(&app));
    let held = refusal(&mut app, "create_module", &["title=IO", "members=U1"]);
    let from_the_panel = app.edit_modules_from_ui(id, |layout| {
        let (module, moved) = layout.create_module("IO", &["U1".to_string()], None)?;
        Ok((Some(module), moved))
    });
    assert_eq!(from_the_panel, Err(held));
    let held = refusal(
        &mut app,
        "set_net_drawing_policy",
        &["target=net:X", "policy=port"],
    );
    let from_the_page = app.edit_layout_rules_from_ui(id, |rules| {
        rules.set_net_policy(&PolicyTarget::Net("X".to_string()), NetPolicy::Port);
        Ok(())
    });
    assert_eq!(from_the_page, Err(held));
    assert!(modules(&app).is_empty());
}

/// The project is named by one of its sheets as well, and a sheet that takes
/// no edit does not bar it: the edit is the project's.
#[test]
fn the_edits_run_through_a_read_only_sheet_of_the_project() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let mut newer = app.document_state.engines[&sheet].document().clone();
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(newer).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    let document = format!("document={}", sheet.display());

    for (id, operands) in [
        ("create_module", ["title=IO", "members=U1"]),
        ("add_module_members", ["id=io", "members=U2"]),
        ("set_net_drawing_policy", ["target=net:X", "policy=port"]),
    ] {
        let command = AppCommandId::new(id).expect("a catalog id");
        let all = [document.as_str(), operands[0], operands[1]];
        let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
        let (outcome, _) = app.run_operands(&command, &args);
        assert!(
            matches!(&outcome, CommandOutcome::Answered(answer) if answer["changed"] == true),
            "{id}: {outcome:?}"
        );
    }
    assert_eq!(modules(&app)[0].members, ["U1", "U2"]);
}

/// The sheet only names the project these edit: what a person types there
/// before and after one is one undo step, also when the edit is refused.
#[test]
fn a_layout_edit_leaves_the_typing_run_on_the_sheet_that_names_the_project() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = layout_app(&dir);
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let engine = signex_engine::Engine::new(sheet_with_net("R1", "X", &[])).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    let typed = |app: &mut Signex, value: &str| {
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        let command = signex_engine::Command::SetSymbolField {
            symbol_id: engine.document().symbols[0].uuid,
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).expect("it is typed").changed);
        engine.undo_position()
    };
    let document = format!("document={}", sheet.display());

    let limit = "project_set_board_coordinate_limit";
    let cases: [(&str, &[&str], bool); 9] = [
        ("create_module", &["title=IO", "members=U1"], false),
        ("add_module_members", &["id=io", "members=U2"], false),
        ("add_module_members", &["id=nope", "members=U3"], true),
        ("create_module", &["title=Aux", "members=U3"], false),
        ("delete_module", &["id=aux"], false),
        ("delete_module", &["id=nope"], true),
        (
            "set_net_drawing_policy",
            &["target=net:X", "policy=port"],
            false,
        ),
        (limit, &["coordinate_limit=2000"], false),
        (limit, &["coordinate_limit=6000"], true),
    ];
    for (id, operands, is_refused) in cases {
        let begun = typed(&mut app, "A");
        let command = AppCommandId::new(id).expect("a catalog id");
        let all = [&[document.as_str()][..], operands].concat();
        let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
        let (outcome, _) = app.run_operands(&command, &args);
        match &outcome {
            CommandOutcome::Answered(answer) if !is_refused => {
                assert_eq!(answer["changed"], true, "{id}");
            }
            CommandOutcome::Disabled { .. } if is_refused => {}
            other => panic!("{id} {operands:?}: {other:?}"),
        }
        assert_eq!(typed(&mut app, "AB"), begun, "{id}: one typing run");

        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        engine.undo().expect("the undo runs");
        let part = &engine.document().symbols[0];
        assert!(!part.fields.contains_key("MPN"), "{id}: one undo step");
    }
    let modules = modules(&app);
    assert_eq!(modules.len(), 1, "the delete stays: {modules:?}");
    assert_eq!(modules[0].members, ["U1", "U2"], "the edits stay");
    let project = &app.document_state.projects[0].data;
    assert_eq!(project.board_coordinate_limit_setting(), Some(2000.0));
}
