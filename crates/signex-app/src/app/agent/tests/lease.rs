//! #3076: the document lease hook on the agent socket and the command line.
//! A held sheet refuses an agent's edit, its edit list and its revert, and a
//! command-line edit and undo, each with the extension's reason; a held
//! project refuses a requirement and a rail edit in the window's words; Save
//! of a held sheet still writes it.

use serde_json::json;
use signex_i18n::RenderTranslatable;

use super::{app_at_work, app_in, ask_with_task, call, line, path, revision};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::project_tab::RequirementsMsg;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

fn doc(file: &str) -> String {
    path(file).display().to_string()
}

fn color_args(file: &str) -> serde_json::Value {
    json!({"document": doc(file), "at": [5, 0], "color": "#336699"})
}

fn assert_refused_for_the_lease(reply: &serde_json::Value) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(HELD_REASON), "{reply}");
    assert_eq!(reply["changed"], json!([]), "nothing ran: {reply}");
}

/// Run `id` with `operands` as `signex-cli` runs it.
fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn refused_reason(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn an_agent_edit_and_edit_list_on_a_held_sheet_are_refused_with_the_reason() {
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    hold(&book, &path("b.snxsch"));
    let at = revision(&app, "b.snxsch");

    let coloured = call(&mut app, "color_net", color_args("b.snxsch"));
    assert_refused_for_the_lease(&coloured);

    let edits = json!([{"id": "place_junction", "args": {"at": [20, 20]}}]);
    let applied = call(
        &mut app,
        "apply_edits",
        json!({"document": doc("b.snxsch"), "expect_revision": at, "edits": edits}),
    );
    assert_refused_for_the_lease(&applied);
    assert_eq!(revision(&app, "b.snxsch"), at, "the sheet never moved");

    // A sheet the extension does not hold still takes the edit.
    let other = call(&mut app, "color_net", color_args("a.snxsch"));
    assert_eq!(other["status"], "ran", "{other}");
}

#[test]
fn an_agent_revert_of_a_held_sheet_is_refused() {
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    let coloured = call(&mut app, "color_net", color_args("a.snxsch"));
    assert_eq!(coloured["status"], "ran", "{coloured}");
    let group = *(app.document_state.agent_edits.labels.keys())
        .next()
        .expect("the agent's step");
    let group = group.get();
    let moved = revision(&app, "a.snxsch");
    hold(&book, &path("a.snxsch"));

    let reverted = call(
        &mut app,
        "revert",
        json!({"document": doc("a.snxsch"), "group": group}),
    );
    assert_refused_for_the_lease(&reverted);
    assert_eq!(revision(&app, "a.snxsch"), moved);
}

#[test]
fn a_command_line_edit_and_undo_of_a_held_sheet_are_refused_with_the_reason() {
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    let document = format!("document={}", doc("a.snxsch"));
    let coloured = headless(
        &mut app,
        "color_net",
        &[document.as_str(), "at=5,0", "color=#336699"],
    );
    assert!(matches!(coloured, CommandOutcome::Ran), "{coloured:?}");
    let moved = revision(&app, "a.snxsch");
    hold(&book, &path("a.snxsch"));

    let again = headless(
        &mut app,
        "color_net",
        &[document.as_str(), "at=5,0", "color=#112233"],
    );
    assert!(refused_reason(&again).contains(HELD_REASON));
    let undone = headless(&mut app, "undo", &[document.as_str()]);
    assert!(refused_reason(&undone).contains(HELD_REASON));
    assert_eq!(revision(&app, "a.snxsch"), moved, "nothing moved");
}

/// The BOM alternates commands on a held project: the agent and the command
/// line say the text BOM Studio's own edit is refused with, and nothing is
/// stored.
#[test]
fn a_bom_alternate_edit_on_a_held_project_says_the_same_everywhere() {
    use signex_types::project::{LibraryEntry, LibraryEntryKind};
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    let (library, part) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
    let project = &mut app.document_state.projects[0];
    project.data.libraries.push(LibraryEntry {
        path: "Gone.snxlib".into(),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: Some(library),
        unknown: Default::default(),
    });
    let id = project.id;
    let row = format!("{library}/{part}");
    let add = signex_engine::ProjectBomCommand::AddAlternate {
        line: "mpn:X".into(),
        row: row.clone(),
    };
    assert_eq!(app.apply_bom_alternate(id, &add), Ok(true));
    hold(&book, &app.document_state.projects[0].path);
    let window = app
        .apply_bom_alternate(id, &add)
        .expect_err("the project is held")
        .to_string();
    assert!(window.contains(HELD_REASON), "{window}");

    let file = doc("a.snxsch");
    let (library, part) = (library.to_string(), part.to_string());
    for command in [
        "bom_add_alternate",
        "bom_remove_alternate",
        "bom_set_alternate_order",
    ] {
        let mut args = json!({"document": file, "line": "mpn:X", "library": library, "part": part});
        let mut operands = vec![
            format!("document={file}"),
            "line=mpn:X".to_string(),
            format!("library={library}"),
            format!("part={part}"),
        ];
        if command == "bom_set_alternate_order" {
            args["position"] = json!("1");
            operands.push("position=1".to_string());
        }
        let reply = call(&mut app, command, args);
        assert_refused_for_the_lease(&reply);
        assert_eq!(reply["reason"], window.as_str(), "{command}: the agent");
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let outcome = headless(&mut app, command, &operands);
        let said = refused_reason(&outcome);
        assert_eq!(said, window, "{command}: the command line");
    }
    let data = &app.document_state.projects[0].data;
    assert_eq!(data.bom_alternates_of("mpn:X"), [row], "nothing moved");
}

/// A requirement and a rail edit of a held project: the agent, the command
/// line and the window say one text, and nothing is stored.
#[test]
fn a_requirement_or_rail_edit_on_a_held_project_says_the_same_everywhere() {
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    let project = &app.document_state.projects[0];
    let (id, before) = (project.id, format!("{:?}", project.data));
    hold(&book, &project.path);

    let add = RequirementsMsg::AddPicked { kind: "bom_cost" };
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::Requirements {
            project_id: id,
            msg: add,
        },
    )));
    let tab = &app.document_view.project_tabs[&id].requirements;
    let (_, problem) = tab.problem.as_ref().expect("the tab says why");
    let window = problem.to_string();
    assert!(window.contains(HELD_REASON), "{window}");

    let file = doc("a.snxsch");
    let document = format!("document={file}");
    for (command, args, operands) in [
        (
            "project_add_requirement",
            json!({"document": file, "kind": "bom_cost"}),
            vec![document.as_str(), "kind=bom_cost"],
        ),
        (
            "project_set_rail",
            json!({"document": file, "net": "+3V3", "voltage": "3.3"}),
            vec![document.as_str(), "net=+3V3", "voltage=3.3"],
        ),
    ] {
        let reply = call(&mut app, command, args);
        assert_refused_for_the_lease(&reply);
        assert_eq!(reply["reason"], window.as_str(), "{command}: the agent");
        let outcome = headless(&mut app, command, &operands);
        assert_eq!(
            refused_reason(&outcome),
            window,
            "{command}: the command line"
        );
    }
    let data = &app.document_state.projects[0].data;
    assert_eq!(format!("{data:?}"), before, "nothing is stored");
}

#[test]
fn save_of_a_held_sheet_on_the_agent_socket_is_not_blocked() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (host, book) = holder_host();
    let mut app = app_in(dir.path()).with_extensions(host);
    crate::test_adapter::saves_to_disk(&mut app);
    let a = dir.path().join("a.snxsch");
    let started = app.document_state.engines[&a].revision();
    let edits = json!([{"id": "place_junction", "args": {"at": [20, 20]}}]);
    let applied = call(
        &mut app,
        "apply_edits",
        json!({"document": a.display().to_string(), "expect_revision": started, "edits": edits}),
    );
    assert_eq!(applied["status"], "answered", "{applied}");
    hold(&book, &a);

    let text = line(
        &app,
        "save_document",
        json!({"document": a.display().to_string()}),
    );
    let (reply, task) = ask_with_task(&mut app, super::Input::Line(text));
    assert_eq!(reply["status"], "ran", "{reply}");
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the save lands");
    assert!(a.exists(), "the held sheet was written");
    assert!(!app.document_state.is_document_dirty(&a));
}
