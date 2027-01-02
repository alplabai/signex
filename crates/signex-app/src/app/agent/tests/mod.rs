//! #1924: the agent channel. The fixture is an app with a project of two
//! sheets open, `b` the active tab with the person at work on it, and the
//! listener reported as up; a request is run as `Signex::update` runs it.

mod admission;
mod admission_journal;
mod admission_journal_sites;
mod admission_paths;
mod arrange_by_ids;
mod at_work;
mod changed_board;
mod changed_project_bodies;
mod channel_forms;
mod channel_view;
mod channel_writers;
mod check_drc;
mod check_erc;
mod check_requirements;
mod closed_connection;
mod command_log_script;
mod consent;
mod consent_project;
mod deferred;
mod edit_routes;
mod events;
mod extension_discovery;
mod extension_read;
mod footprint_gate;
mod footprint_project;
mod hello;
#[cfg(unix)]
mod hold;
#[cfg(unix)]
mod holders;
mod installed_row_admission;
mod journal;
mod layout_plan;
mod lease;
mod library_footprint_binding;
mod library_names;
mod library_placed_part;
mod library_scope;
mod library_scope_alternates;
mod library_scope_reads;
mod library_scope_updates;
#[cfg(unix)]
mod live;
mod live_drawing_edit;
#[cfg(unix)]
mod live_library_scope;
mod net_class_membership;
mod network_grant;
mod open_route;
mod open_route_edges;
mod opened;
mod opened_deferred;
mod origin;
mod owed_copper;
mod owed_copper_coverage;
mod owed_repaint;
mod owed_sketch;
mod owed_work;
mod panels_own_window;
mod permission;
mod placed_move;
#[cfg(unix)]
mod presence;
mod preview;
mod properties_after_list;
mod provenance;
mod query_surfaces;
mod readmission;
mod refusals;
mod reply_messages;
mod request_path;
mod round_trip;
mod run_rights;
mod save_settled;
mod sheet_click_commands;
mod sheet_entry_sync;
mod sheet_swap;
mod timing_draft_close;
mod update_pcb;
mod variant_edits;
mod view_rotate;
mod window_layout;
mod wire_golden;
mod written_reports;

use serde_json::{Value, json};
use signex_types::document_id::DocumentId;
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::{Point, SelectedItem, SelectedKind};

use super::{AgentCall, AgentMsg, AgentReply, Input};
use crate::app::command::interaction_snapshot_tests::interaction_snapshot;
use crate::app::command::queries::tests::{WIRE_A, path, sheet, uid};
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::state::LoadedProject;
use crate::app::{Message, Signex};

pub(super) const SHEET_A: u128 = 100;
pub(super) const SHEET_B: u128 = 101;

pub(super) fn sheet_entry(name: &str) -> SheetEntry {
    SheetEntry {
        name: name.into(),
        filename: format!("{name}.snxsch"),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    }
}

/// An app with the project `P` (sheets `a` and `b`) open, the person on
/// `b` with a wire selected, the wire tool, a wire in progress and a
/// command-palette query typed; agent connections on and listening.
pub(in crate::app) fn app_at_work() -> Signex {
    app_in(path("a.snxsch").parent().unwrap())
}

/// The person ends the fixture's wire as popping its only vertex ends it
/// (`pop_pending_vertex`): nothing is drawn on `b`, the tool stays armed.
pub(in crate::app) fn end_the_wire(app: &mut Signex) {
    let state = &mut app.interaction_state;
    state.wire_drawing = false;
    state.wire_points.clear();
    let canvas = state.active_canvas_mut();
    canvas.wire_preview.clear();
    canvas.drawing_mode = false;
}

/// The person begins a wire at `start` as its first click does
/// (`start_wire_drawing`, #3399, #3822).
pub(in crate::app) fn start_the_wire(app: &mut Signex, start: Point) {
    let start_style = app.wire_style_at(start);
    let state = &mut app.interaction_state;
    state.wire_drawing = true;
    state.wire_window = state.acting_window;
    state.wire_points = vec![start];
    state.wire_start_style = start_style;
    let canvas = state.active_canvas_mut();
    canvas.wire_preview = vec![start];
    canvas.drawing_mode = true;
}

/// [`app_in`] with the project's board `board.snxpcb` open in the app, and
/// the board's path.
pub(super) fn app_with_board(dir: &std::path::Path) -> (Signex, String) {
    let mut app = app_in(dir);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path.display().to_string())
}

/// [`app_at_work`] with the project's folder `dir`: a test that writes files
/// gives it a folder of its own.
pub(super) fn app_in(dir: &std::path::Path) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    for (name, id) in [("a.snxsch", SHEET_A), ("b.snxsch", SHEET_B)] {
        // A grid both the whole-mm points and the 1.27 mm points the tests
        // place on sit on (#2874).
        let mut sheet = sheet(id);
        sheet.grid_mm = 0.01;
        fixture::add_sheet_with(&mut app, &dir.join(name), sheet);
        app.document_state.mark_document_clean(&dir.join(name));
    }
    let id = app.document_state.mint_project_id();
    let dir = dir.to_path_buf();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("P.snxprj"),
        data: ProjectData {
            document_id: Some(DocumentId::new()),
            description: None,
            name: "P".into(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: Some("a.snxsch".into()),
            pcb_file: None,
            sheets: vec![sheet_entry("a"), sheet_entry("b")],
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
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
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.ui_state.snap_enabled = false;
    // As the window the person works in: it lists its open projects.
    app.agent.lists_projects = true;
    fixture::activate(&mut app, &dir.join("b.snxsch"));
    start_the_wire(&mut app, Point::new(1.0, 2.0));
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected = vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
    app.interaction_state.current_tool = crate::app::Tool::Wire;
    let _ = app.update(Message::CommandPalette(
        crate::app::CommandPaletteMsg::QueryChanged("wire".into()),
    ));
    app.ui_state.agent_connections_enabled = true;
    app.agent.endpoint = Some("test-endpoint".into());
    // The person trusts this project's agents fully, so the channel's
    // tests run each request at once; the permission tests pick their own
    // mode (#2274, `permission.rs`).
    app.agent.permission.project_modes.insert(
        dir.join("P.snxprj"),
        crate::keymap::permission::AgentPermissionMode::FullAuto,
    );
    app
}

/// A request line carrying the app's own token.
pub(super) fn line(app: &Signex, id: &str, args: Value) -> String {
    let token = app.agent.token().expect("a token").as_str().to_string();
    json!({"token": token, "id": id, "args": args}).to_string()
}

/// Run `input` as a request from process 4242 and read the reply.
pub(super) fn ask_raw(app: &mut Signex, input: Input) -> Value {
    ask_with_task(app, input).0
}

/// Connection `number` of a test listener; [`AgentReply::channel`]'s is
/// none of them (#3701).
pub(super) fn connection(number: u64) -> super::ConnectionId {
    super::ConnectionId::new("test", number)
}

/// Run `input` as a request from process `pid`. A test that counts log lines
/// uses a pid no other test sends, because the diagnostics ring is shared by
/// every test thread (#2227).
pub(super) fn ask_raw_as(app: &mut Signex, pid: u32, input: Input) -> Value {
    ask_with_task_as(app, pid, input).0
}

/// [`ask_raw`], and the task the request left for the app to run (a save's
/// write).
pub(super) fn ask_with_task(app: &mut Signex, input: Input) -> (Value, iced::Task<Message>) {
    ask_with_task_as(app, 4242, input)
}

/// [`ask_with_task`] from process `pid`.
fn ask_with_task_as(app: &mut Signex, pid: u32, input: Input) -> (Value, iced::Task<Message>) {
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input,
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    let line = answer
        .try_recv()
        .expect("the app did not drop the reply")
        .expect("the app answered inside update");
    (serde_json::from_str(&line).expect("a reply is JSON"), task)
}

pub(super) fn ask(app: &mut Signex, text: String) -> Value {
    ask_raw(app, Input::Line(text))
}

/// Run the command `id` with `args`, carrying the app's own token.
pub(super) fn call(app: &mut Signex, id: &str, args: Value) -> Value {
    let text = line(app, id, args);
    ask(app, text)
}

/// Open the child `power.snxsch` the fixture's sheets place, so the whole
/// project is in memory and a check that reads the project runs at once
/// instead of waiting for its closed sheets (#2549). The person stays on the
/// tab they were on.
pub(super) fn open_the_child(app: &mut Signex) {
    let person = app.document_state.active_path.clone().expect("a sheet");
    let child = path("power.snxsch");
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uid(SHEET_B + 50),
        ..Default::default()
    };
    fixture::add_sheet_with(app, &child, sheet);
    app.document_state.mark_document_clean(&child);
    fixture::activate(app, &person);
}

/// [`call`] for a command that may wait for its reads (#2199): the task it
/// leaves is driven to its end, then the reply is read.
pub(super) fn call_settled(app: &mut Signex, id: &str, args: Value) -> Value {
    let pending = call_pending(app, id, args);
    settle_pending(app, pending)
}

/// A request sent but not driven yet: what the app left to run, and where its
/// reply arrives.
pub(super) struct Pending {
    task: iced::Task<Message>,
    answer: iced::futures::channel::oneshot::Receiver<String>,
}

/// Send `id` as process 4242 and stop before its task runs, so a test can act
/// as the person while the request's reads are in flight.
pub(super) fn call_pending(app: &mut Signex, id: &str, args: Value) -> Pending {
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(line(app, id, args)),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    Pending { task, answer }
}

/// Drive `pending` to its end and read the reply.
pub(super) fn settle_pending(app: &mut Signex, pending: Pending) -> Value {
    let Pending { task, mut answer } = pending;
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the request settled");
    let line = answer
        .try_recv()
        .expect("the app did not drop the reply")
        .expect("the app answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

/// [`call`] from process `pid`.
pub(super) fn call_as(app: &mut Signex, pid: u32, id: &str, args: Value) -> Value {
    let text = line(app, id, args);
    ask_raw_as(app, pid, Input::Line(text))
}

pub(super) fn revision(app: &Signex, file: &str) -> u64 {
    app.document_state.engines[&path(file)].revision()
}

pub(super) fn snapshot(app: &Signex) -> String {
    interaction_snapshot(app)
}

/// Leave one `color_net` of process 4242 waiting for the person's approval,
/// the project back on its Manual default (#2274); for a view's test.
pub(in crate::app) fn park_a_request(app: &mut Signex) {
    app.agent.permission.project_modes.clear();
    let doc = path("b.snxsch").display().to_string();
    let args = json!({"document": doc, "at": [5, 0], "color": "#336699"});
    let _waiting = call_pending(app, "color_net", args);
    assert_eq!(app.agent.permission.pending.len(), 1, "one request waits");
}

/// Send `id` from process 4242 to an app that takes agent connections and
/// asks the person about each edit. Its reply arrives on the receiver.
pub(in crate::app) fn ask_the_person(
    app: &mut Signex,
    id: &str,
    args: Value,
) -> iced::futures::channel::oneshot::Receiver<String> {
    app.ui_state.agent_connections_enabled = true;
    app.agent.endpoint = Some("test-endpoint".into());
    app.agent.permission.project_modes.clear();
    call_pending(app, id, args).answer
}
