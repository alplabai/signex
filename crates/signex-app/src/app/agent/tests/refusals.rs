//! Each way a request can be refused: it is answered `refused` with a reason,
//! logged to Messages, and changes nothing a person or a document holds.

use serde_json::{Value, json};

use super::{Input, SHEET_A, app_at_work, ask, ask_raw_as, line, path, snapshot};
use crate::app::Signex;
use crate::app::command::queries::tests::sheet;
use crate::app::handlers::editing_commands::net_color_driver as fixture;

fn doc(file: &str) -> String {
    path(file).display().to_string()
}

/// An absolute path on every OS that no open project holds.
fn elsewhere(file: &str) -> String {
    std::env::temp_dir()
        .join("snx-1924-elsewhere")
        .join(file)
        .display()
        .to_string()
}

/// What a refused request must leave as it was.
fn held(app: &Signex) -> (String, crate::headless::ChangeSnapshot, usize, usize) {
    (
        snapshot(app),
        app.change_snapshot(),
        app.document_state.tabs.len(),
        app.document_state.projects.len(),
    )
}

/// Run `input`, and check the reply is a refusal naming `fragment`, that
/// Messages says so with the client's pid, and that nothing changed. Returns
/// the reply and the pid the request was sent from.
fn refused_with(app: &mut Signex, input: Input, named: &str, fragment: &str) -> (Value, u32) {
    let pid = refusing_pid();
    let needle = format!("Agent request (pid {pid}): {named} -> refused: ");
    let _ = crate::diagnostics::init_logging();
    let mark = crate::diagnostics::newest_entry_id();
    let before = held(app);

    let reply = ask_raw_as(app, pid, input);

    assert_eq!(reply["status"], "refused", "{fragment}: {reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(fragment), "{fragment}: {reply}");
    assert!(
        reply.get("data").is_none(),
        "a refusal has no data: {reply}"
    );
    assert_eq!(reply["changed"], json!([]));
    assert_eq!(
        refusals_logged_since(mark, &needle, fragment),
        1,
        "not logged exactly once: {needle}{fragment}"
    );
    assert_eq!(held(app), before, "{fragment} changed something");
    (reply, pid)
}

/// A pid no other request sends, so a line of it in Messages is that one
/// request's: the tests of this file share reasons and run in one ring (#2290).
fn refusing_pid() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(65_000);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// How many Messages lines logged after `mark` begin with `start` and say
/// `fragment`. A line over 160 bytes is compacted and ends in `...`; the reasons
/// come first, so what the person needs is still in it.
fn refusals_logged_since(mark: Option<u64>, start: &str, fragment: &str) -> usize {
    crate::diagnostics::entries_since(mark)
        .entries
        .iter()
        .filter(|entry| entry.message.starts_with(start) && entry.message.contains(fragment))
        .count()
}

/// [`refuse_line`] without counting Messages lines: two tests that give the
/// same reason would count each other's line when they run in one process.
fn refused_unlogged(app: &mut Signex, text: String, fragment: &str) {
    let before = held(app);
    let reply = ask(app, text);
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(fragment), "{reply}");
    assert_eq!(held(app), before, "{fragment} changed something");
}

fn refuse_line(app: &mut Signex, text: String, named: &str, fragment: &str) -> (Value, u32) {
    refused_with(app, Input::Line(text), named, fragment)
}

#[test]
fn while_the_setting_is_off_nothing_is_served_and_no_socket_file_exists() {
    let mut app = app_at_work();
    // Off in Preferences: the listener has no subscription and no files.
    app.ui_state.agent_connections_enabled = false;
    assert_eq!(app.agent_listener_subscription().units(), 0);
    let socket = app.agent.runtime_dir_for_tests().join("anything.sock");
    assert!(!socket.exists());

    let request = line(&app, "list_documents", json!({}));
    refuse_line(
        &mut app,
        request.clone(),
        "(no command)",
        "agent connections are off",
    );
    // A listener that closed behind a connection that is still open.
    app.ui_state.agent_connections_enabled = true;
    app.agent.endpoint = None;
    refuse_line(
        &mut app,
        request,
        "(no command)",
        "agent connections are off",
    );
}

/// Make the retry of `project`'s path, which did not resolve, due now.
fn retry_due(app: &mut Signex, project: &std::path::Path) {
    let retry = chrono::TimeDelta::from_std(super::super::handler::REGISTRY_RETRY)
        .expect("the retry time fits a time delta");
    let now = app.ui_state.io.clock.now();
    let tried = app
        .agent
        .unresolved
        .get_mut(project)
        .expect("the path that did not resolve is kept");
    *tried = now - retry;
}

/// With the setting off a project whose path does not resolve starts no retry
/// timer, and is claimed at the first update, once its retry is due, that
/// resolves it.
#[test]
fn while_the_setting_is_off_an_unresolved_project_starts_no_timer() {
    let root = tempfile::tempdir().expect("temp dir");
    let mut app = super::app_in(root.path());
    app.ui_state.agent_connections_enabled = false;
    let project = app.document_state.projects[0].path.clone();
    assert!(!project.exists(), "the path does not resolve");
    let _ = app.update(crate::app::Message::noop());
    assert_eq!(app.agent_listener_subscription().units(), 0);
    assert!(!app.agent.project_locks.contains_key(&project));

    std::fs::write(&project, b"").expect("project file");
    retry_due(&mut app, &project);
    let _ = app.update(crate::app::Message::noop());
    assert!(
        app.agent.project_locks.contains_key(&project),
        "the lock is taken once the path resolves again"
    );
    assert_eq!(app.agent_listener_subscription().units(), 0);
}

/// #3741: a project path that does not resolve is not asked again at every
/// update; the update after its retry time has passed asks again.
#[test]
fn an_unresolved_project_is_asked_again_only_once_its_retry_is_due() {
    let root = tempfile::tempdir().expect("temp dir");
    let mut app = super::app_in(root.path());
    let project = app.document_state.projects[0].path.clone();
    let _ = app.update(crate::app::Message::noop());
    let tried = *app
        .agent
        .unresolved
        .get(&project)
        .expect("the path that did not resolve is kept");
    let _ = app.update(crate::app::Message::noop());
    assert_eq!(
        app.agent.unresolved.get(&project),
        Some(&tried),
        "not asked again before the retry is due"
    );

    std::fs::write(&project, b"").expect("project file");
    let _ = app.update(crate::app::Message::noop());
    assert!(
        !app.agent.project_locks.contains_key(&project),
        "the path that resolves again waits for its retry"
    );
    retry_due(&mut app, &project);
    let _ = app.update(crate::app::Message::noop());
    assert!(app.agent.project_locks.contains_key(&project));
    assert!(!app.agent.unresolved.contains_key(&project));
}

#[test]
fn a_missing_or_wrong_token_is_refused_and_the_command_is_not_even_named() {
    let mut app = app_at_work();
    let no_token = json!({"id": "list_documents", "args": {}}).to_string();
    refuse_line(
        &mut app,
        no_token,
        "(no command)",
        "malformed request: missing field `token`",
    );
    for wrong in ["", "nope", "0".repeat(64).as_str()] {
        let text = json!({"token": wrong, "id": "list_documents"}).to_string();
        refuse_line(
            &mut app,
            text,
            "(no command)",
            "the session token is missing or wrong",
        );
    }
    // The token of the right length with its last character changed.
    let real = app.agent.token().unwrap().as_str().to_string();
    let mut near = real.clone();
    near.replace_range(63.., if real.ends_with('0') { "1" } else { "0" });
    let text = json!({"token": near, "id": "list_documents"}).to_string();
    refuse_line(
        &mut app,
        text,
        "(no command)",
        "the session token is missing or wrong",
    );
}

#[test]
fn an_unknown_field_a_bad_argument_and_text_that_is_not_json_are_refused() {
    let mut app = app_at_work();
    let token = app.agent.token().unwrap().as_str().to_string();
    for (text, fragment) in [
        (
            json!({"token": token, "id": "list_documents", "extra": 1}).to_string(),
            "malformed request: unknown field `extra`",
        ),
        (
            json!({"token": token, "id": "list_documents", "args": [1]}).to_string(),
            "malformed request",
        ),
        (
            json!({"token": token, "id": "list_documents", "args": {"at": [1]}}).to_string(),
            "operand `at` must be [x, y]",
        ),
        ("not json".to_string(), "malformed request"),
        (String::new(), "malformed request"),
    ] {
        refuse_line(&mut app, text, "(no command)", fragment);
    }
    refused_with(
        &mut app,
        Input::NotUtf8,
        "(no command)",
        "the request is not UTF-8 text",
    );
}

#[test]
fn an_oversized_request_is_refused() {
    let mut app = app_at_work();
    refused_with(
        &mut app,
        Input::Oversized,
        "(no command)",
        "the request is larger than",
    );
}

#[test]
fn undo_tool_view_and_window_only_ids_and_a_path_writing_save_are_refused() {
    let mut app = app_at_work();
    let a = doc("a.snxsch");
    for (id, args, fragment) in [
        ("undo", json!({"document": a}), "is the person's own"),
        ("redo", json!({"document": a}), "is the person's own"),
        (
            "place_wire",
            json!({"start": [0, 0], "end": [1, 1]}),
            "does not name a document",
        ),
        ("next_grid", json!({}), "only works in a window"),
        ("select_all", json!({}), "does not name a document"),
        ("open_erc_dialog", json!({}), "only works in a window"),
        (
            "save_document_as",
            json!({"document": a, "path": elsewhere("elsewhere.snxsch")}),
            "takes a file path",
        ),
        // #4147: the open is on the channel, for an open project's
        // documents only.
        (
            "open_document",
            json!({"path": elsewhere("x.snxsch")}),
            "not an open or referenced document",
        ),
        // #4418 (Hakan, 2026-12-30).
        (
            "add_sheet_table",
            json!({"document": a, "at": [0, 0]}),
            "no command fills its cells",
        ),
        ("not_a_command", json!({}), "unknown command"),
    ] {
        let named = format!("`{id}`");
        let request = line(&app, id, args);
        refuse_line(&mut app, request, &named, fragment);
    }
}

#[test]
fn a_document_that_is_not_in_an_open_project_is_refused() {
    let mut app = app_at_work();
    // A loose sheet the person opened without its project.
    fixture::add_sheet_with(&mut app, &path("loose.snxsch"), sheet(SHEET_A + 50));
    fixture::activate(&mut app, &path("b.snxsch"));
    app.refresh_panel_ctx();

    for (document, fragment) in [
        (
            elsewhere("not-open.snxsch"),
            "not an open or referenced document",
        ),
        (
            doc("loose.snxsch"),
            "is not part of a project open in this app",
        ),
        (
            "00000000-0000-4000-8000-0000000000ff".to_string(),
            "no document has the id",
        ),
    ] {
        for id in ["read_document", "document_info", "color_net"] {
            let args = if id == "color_net" {
                json!({"document": document, "at": [0, 0], "color": "#336699"})
            } else {
                json!({"document": document})
            };
            let named = format!("`{id}`");
            let request = line(&app, id, args);
            refuse_line(&mut app, request, &named, fragment);
        }
    }
    // A document-less command that needs one.
    let request = line(&app, "clear_all_net_colors", json!({}));
    let reply = ask(&mut app, request);
    assert_eq!(reply["status"], "refused", "{reply}");
}

/// #3998 ruling 3: an agent's `read_document` of a loose board that is not
/// open is refused before anything reads it. The file holds no board, so a
/// read would answer "could not be read" instead.
#[test]
fn an_agents_read_of_an_unopened_loose_board_is_refused_unread() {
    let mut app = app_at_work();
    let dir = tempfile::tempdir().unwrap();
    let board = dir.path().join("loose.snxpcb");
    std::fs::write(&board, "not a board").unwrap();

    let request = line(
        &app,
        "read_document",
        json!({"document": board.display().to_string()}),
    );
    let (reply, _) = refuse_line(
        &mut app,
        request,
        "`read_document`",
        "not an open or referenced document",
    );
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(!reason.contains("could not be read"), "{reply}");
}

#[test]
fn document_less_queries_never_show_a_loose_sheet_to_an_agent() {
    let mut app = app_at_work();
    let loose_id = uuid::Uuid::from_u128(SHEET_A + 50);
    fixture::add_sheet_with(&mut app, &path("loose.snxsch"), sheet(SHEET_A + 50));
    fixture::activate(&mut app, &path("b.snxsch"));
    app.refresh_panel_ctx();
    // A person's own view still has it.
    let loose = path("loose.snxsch");
    assert!(
        app.document_entries()
            .iter()
            .any(|e| e.path.as_deref() == Some(loose.as_path()))
    );
    let before = held(&app);

    for (id, args) in [
        ("list_documents", json!({})),
        ("find_items", json!({"kind": "wire"})),
        ("resolve", json!({"id": loose_id.to_string()})),
    ] {
        let reply = super::call(&mut app, id, args);
        let text = reply.to_string();
        assert!(!text.contains("loose.snxsch"), "{id}: {text}");
        if id == "resolve" {
            // The id is echoed back; what it names is not found.
            assert_eq!(reply["data"]["found"], false, "{text}");
        } else {
            assert!(!text.contains(&loose_id.to_string()), "{id}: {text}");
        }
        assert!(reply["status"] == "answered" || reply["status"] == "refused");
    }
    let listed = super::call(&mut app, "list_documents", json!({}));
    assert!(
        listed.to_string().contains("a.snxsch"),
        "project sheets stay"
    );
    assert_eq!(held(&app), before);
}

#[test]
fn a_long_path_does_not_push_the_reason_out_of_the_messages_line() {
    let mut app = app_at_work();
    let long = elsewhere(&format!("{}.snxsch", "n".repeat(200)));
    let request = line(&app, "read_document", json!({"document": long}));
    let mark = crate::diagnostics::newest_entry_id();
    let (reply, pid) = refuse_line(
        &mut app,
        request,
        "`read_document`",
        "not an open or referenced document",
    );
    // The line is compacted to 160 bytes and says why before it says where.
    assert!(
        crate::diagnostics::entries_since(mark)
            .entries
            .iter()
            .any(|e| e
                .message
                .starts_with(&format!("Agent request (pid {pid}): `read_document`"))
                && e.message.contains("not an open or referenced document")
                && e.message.ends_with("...")),
        "{reply}"
    );
}

#[test]
fn a_file_a_project_names_outside_its_folder_is_not_read_for_an_agent_but_is_for_a_person() {
    let mut app = app_at_work();
    let outside = std::env::temp_dir().join("snx-1924-outside.snxsch");
    std::fs::write(&outside, "x").unwrap();
    let project = &app.document_state.projects[0];
    assert!(
        app.may_read_referenced(project, &outside),
        "a person opens it"
    );

    app.agent.serving = true;
    let project = &app.document_state.projects[0];
    assert!(
        !app.may_read_referenced(project, &outside),
        "an agent's query does not read it"
    );
    std::fs::remove_file(&outside).ok();
}

#[test]
fn closing_the_persons_active_document_is_refused_and_changes_nothing() {
    let mut app = app_at_work();
    let request = line(
        &app,
        "close_active_document",
        json!({"document": doc("b.snxsch")}),
    );
    refuse_line(
        &mut app,
        request,
        "`close_active_document`",
        "is the person's active document",
    );
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| t.path == path("b.snxsch"))
    );
}

#[test]
fn closing_a_sheet_the_person_is_typing_the_title_block_of_is_refused_and_the_draft_stays() {
    let mut app = app_at_work();
    app.document_view.drafts.set_title_block(
        &path("a.snxsch"),
        crate::panels::TitleBlockField::DocumentNumber,
        "TYPED",
    );
    let request = line(
        &app,
        "close_active_document",
        json!({"document": doc("a.snxsch")}),
    );
    refused_unlogged(&mut app, request, "the person is editing this sheet's");
    assert_eq!(app.document_view.drafts.title_blocks().len(), 1);
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| t.path == path("a.snxsch"))
    );
}

/// #2546: the close route itself, run for an agent past the request gate,
/// refuses a clean background sheet that holds the person's pending
/// title-block draft and names the draft; the draft is neither committed nor
/// dropped, and the tab stays open.
#[test]
fn the_close_route_refuses_an_agent_close_of_a_sheet_with_a_title_block_draft() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    let field = crate::panels::TitleBlockField::DocumentNumber;
    app.document_view.drafts.set_title_block(&a, field, "TYPED");
    let command = crate::keymap::AppCommandId::new("close_active_document").unwrap();
    let operand = format!("document={}", doc("a.snxsch"));
    let args =
        crate::app::command::CommandArgs::parse_operands(&command, &[operand.as_str()]).unwrap();

    app.agent.serving = true;
    let (outcome, _task) = app.run_operands(&command, &args);
    app.agent.serving = false;

    let crate::app::command::CommandOutcome::Disabled { reason } = outcome else {
        panic!("the close was not refused: {outcome:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
    assert!(reason.contains("title-block draft"), "{reason}");
    assert_eq!(
        app.document_view
            .drafts
            .title_block_text(&a, field)
            .as_deref(),
        Some("TYPED"),
        "the draft stays pending"
    );
    assert!(app.document_state.tabs.iter().any(|t| t.path == a));
    assert!(
        !app.document_state.engines[&a]
            .document()
            .title_block
            .contains_key(field.key()),
        "the agent did not commit the person's text"
    );
    assert!(!app.document_state.is_document_dirty(&a));
}

/// #2546 review: the close route refuses a paper-edge draft as the request
/// gate does (`drafts.has_sheet`), and names it.
#[test]
fn the_close_route_refuses_an_agent_close_of_a_sheet_with_a_paper_edge_draft() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    let edge = crate::panels::PaperEdge::Width;
    app.document_view.drafts.set_paper_edge(&a, edge, "4");
    let command = crate::keymap::AppCommandId::new("close_active_document").unwrap();
    let operand = format!("document={}", doc("a.snxsch"));
    let args =
        crate::app::command::CommandArgs::parse_operands(&command, &[operand.as_str()]).unwrap();

    app.agent.serving = true;
    let (outcome, _task) = app.run_operands(&command, &args);
    app.agent.serving = false;

    let crate::app::command::CommandOutcome::Disabled { reason } = outcome else {
        panic!("the close was not refused: {outcome:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
    assert!(reason.contains("page-settings draft"), "{reason}");
    assert_eq!(
        app.document_view
            .drafts
            .paper_edge_text(&a, edge)
            .as_deref(),
        Some("4"),
        "the draft stays pending"
    );
    assert!(app.document_state.tabs.iter().any(|t| t.path == a));
}

#[test]
fn closing_a_sheet_the_person_is_typing_a_paper_edge_of_is_refused_and_the_draft_stays() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    app.document_view
        .drafts
        .set_paper_edge(&a, crate::panels::PaperEdge::Width, "4");
    let request = line(
        &app,
        "close_active_document",
        json!({"document": doc("a.snxsch")}),
    );
    refused_unlogged(&mut app, request, "or page settings");
    assert_eq!(
        app.document_view
            .drafts
            .paper_edge_text(&a, crate::panels::PaperEdge::Width)
            .as_deref(),
        Some("4")
    );
    assert!(app.document_state.tabs.iter().any(|t| t.path == a));
}

#[test]
fn closing_a_document_shown_in_a_window_of_its_own_is_refused_and_changes_nothing() {
    let mut app = app_at_work();
    app.ui_state.windows.insert(
        iced::window::Id::unique(),
        crate::app::state::WindowKind::UndockedTab {
            path: path("a.snxsch"),
            title: "a".to_string(),
        },
    );
    let request = line(
        &app,
        "close_active_document",
        json!({"document": doc("a.snxsch")}),
    );
    refuse_line(
        &mut app,
        request,
        "`close_active_document`",
        "is open in a window of its own",
    );
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| t.path == path("a.snxsch"))
    );
}

/// The socket needs the `document` of a save: without it the request is
/// refused and never falls back to the active tab.
#[test]
fn a_save_without_its_document_is_refused() {
    let mut app = app_at_work();
    let request = line(&app, "save_document", json!({}));
    refuse_line(
        &mut app,
        request,
        "`save_document`",
        "`save_document` needs the operand `document`",
    );
}

/// #3076: while a branch switch's checkout runs the app is modal, and an
/// agent's command, a write included, is answered with a refusal that says
/// so, not left unanswered; nothing changes.
#[test]
fn a_command_while_a_checkout_runs_is_refused_with_the_reason() {
    let mut app = app_at_work();
    app.begin_checkout("other".to_string());
    let request = line(
        &app,
        "save_document",
        json!({ "document": doc("a.snxsch") }),
    );

    refused_with(
        &mut app,
        Input::Line(request),
        "`save_document`",
        "a branch switch is running",
    );

    let _ = app.end_checkout();
    assert!(app.checkout_branch().is_none());
}

/// #3568: a run attached to project P that names a library of another open
/// project Q (here by id, with a sheet of P as its `document`) edits
/// nothing: no library row write is on the channel, whatever it names.
#[test]
fn a_library_row_write_naming_another_projects_library_is_refused() {
    let mut app = app_at_work();
    let other = uuid::Uuid::now_v7().to_string();
    for (id, extra) in [
        ("library_add_row", json!({"table": "R", "part": "R-9"})),
        (
            "library_set_row",
            json!({"part": "R-1", "field": "description", "value": "x"}),
        ),
        ("library_remove_row", json!({"part": "R-1"})),
        (
            "library_set_state",
            json!({"part": "R-1", "state": "released"}),
        ),
        ("library_set_part", json!({"part": "R-1", "mpn": "X"})),
    ] {
        let mut args = extra;
        args["library"] = json!(other);
        args["document"] = json!(doc("a.snxsch"));
        let request = line(&app, id, args);
        refused_with(
            &mut app,
            Input::Line(request),
            &format!("`{id}`"),
            "is not on the agent channel",
        );
    }
}

/// #3686: the layer strip's per-user rows write the person's preferences, so
/// the channel refuses them as the person's own config and nothing changes.
#[test]
fn the_layer_strips_preference_writes_are_refused_as_the_persons_config() {
    let mut app = app_at_work();
    for (id, args) in [
        ("delete_layer_set", json!({"name": "Signal"})),
        ("set_layer_tab_names", json!({"style": "long"})),
    ] {
        let request = line(&app, id, args);
        refused_with(
            &mut app,
            Input::Line(request),
            &format!("`{id}`"),
            "writes the person's own config",
        );
    }
}
