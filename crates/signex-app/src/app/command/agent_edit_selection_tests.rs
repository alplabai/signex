//! #4150 part 4: an edit a command client places, in an `apply_edits` list
//! or as one placement command, sent through the command channel
//! (`run_command_request` on the agent surface), leaves the person's
//! selection and editor state as they were: no placed wire, part or label
//! becomes selected, what the person had selected stays selected in the main
//! window and an undocked one, and the tool, the placement on the cursor, a
//! paused placement and an open text edit are untouched.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind, Symbol};

use super::interaction_snapshot_tests::interaction_snapshot;
use super::part_operand_tests::{Library, app as parts_app, library};
use super::queries::tests::{WIRE_A, app_with_grid, path, uid};
use super::{
    AgentGatePassed, CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::agent::Origin;
use crate::app::handlers::canvas::placement_tests::grid;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::state::{PlacementKind, SheetPlacementPause};
use crate::app::{Signex, TextEditState, Tool};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

const SHEET: u128 = 100;

/// Run `name` with `operands` as a command client sends it: through the
/// request path on the agent surface, under a client's origin with the
/// journals on (as `handle_agent_request` runs it), its tasks and any read
/// it waits on settled. `Err` with the reason when it did not run.
fn through_channel(app: &mut Signex, name: &str, operands: &[String]) -> Result<(), String> {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    app.agent.journals_on = true;
    let client = Origin::agent(Some(std::process::id()));
    let (outcome, task) = app.with_origin(client, |app| {
        app.run_command_request(agent, subject, CommandRequest::new(command, args))
    });
    match outcome {
        RequestOutcome::Waiting { ticket } => match app.settle_deferred(ticket, task).0 {
            CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
            CommandOutcome::Ran | CommandOutcome::Answered(_) => Ok(()),
            other => Err(format!("{other:?}")),
        },
        RequestOutcome::Refused { reason, .. } | RequestOutcome::Failed(reason) => Err(reason),
        RequestOutcome::Ran { .. } | RequestOutcome::Answered { .. } => {
            TaskDriver::new()
                .settle(app, task)
                .expect("the tasks settle");
            Ok(())
        }
    }
}

/// `apply_edits` of `edits` on the sheet at `sheet`, at its revision.
fn list_through_channel(app: &mut Signex, sheet: &Path, edits: Value) {
    let revision = app.document_state.engines[sheet].revision();
    let operands = [
        format!("document={}", sheet.display()),
        format!("expect_revision={revision}"),
        format!("edits={edits}"),
    ];
    if let Err(reason) = through_channel(app, "apply_edits", &operands) {
        panic!("the list did not land: {reason}");
    }
}

/// Open a project that lists the sheet at `sheet`, and `library` when given:
/// a command client reaches only an open project's documents (#1924) and
/// the libraries that project lists (#3571).
fn in_project(app: &mut Signex, sheet: &Path, library: Option<&Library>) {
    let dir = sheet.parent().expect("the sheet's folder");
    let name = sheet.file_name().expect("the sheet's file name");
    let name = name.to_string_lossy();
    crate::app::handlers::menu::export::tests::add_project(
        app,
        &dir.to_string_lossy(),
        &[name.as_ref()],
    );
    if let Some(library) = library {
        let project = app.document_state.projects.last_mut().expect("the project");
        project.data.libraries.push(LibraryEntry {
            path: library.snxlib.clone(),
            kind: LibraryEntryKind::Shared,
            library_id: Some(library.id),
            unknown: Default::default(),
        });
    }
}

/// The parts app's sheet in a project that lists `lib`.
fn parts_app_in_project(lib: &Library) -> Signex {
    let mut app = parts_app(lib);
    let sheet = active_sheet(&app);
    in_project(&mut app, &sheet, Some(lib));
    app
}

/// One clean sheet of a project on whole-mm grid, active in the main window
/// and shown in an undocked window too. Its child `power.snxsch` is open
/// (empty), so the project reads completely: a power port reaches the other
/// sheets, and in a project that cannot be read completely it would need
/// `allow_merge` (#2199).
fn app_on_sheet() -> (Signex, iced::window::Id) {
    let mut app = app_with_grid(&[("a.snxsch", SHEET)], 1.0);
    let child = SchematicSheet {
        uuid: uid(SHEET + 1),
        grid_mm: 1.0,
        ..SchematicSheet::default()
    };
    fixture::add_sheet_with(&mut app, &path("power.snxsch"), child);
    app.document_state
        .mark_document_clean(&path("power.snxsch"));
    in_project(&mut app, &path("a.snxsch"), None);
    app.ui_state.snap_enabled = false;
    fixture::activate(&mut app, &path("a.snxsch"));
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: path("a.snxsch"),
            title: "a".into(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::default());
    (app, window)
}

/// Wires, a power port (a part with a pin), a label and a junction.
fn placements() -> Value {
    json!([
        {"id": "place_wire", "args": {"start": [20, 20], "end": [30, 20], "allow_open": true}},
        {"id": "place_wire", "args": {"start": [30, 20], "end": [30, 30], "allow_open": true}},
        {"id": "place_power_symbol", "args": {"at": [40, 40], "net_name": "VCC", "lib_id": "power:VCC"}},
        {"id": "place_net_label", "args": {"at": [24, 24], "text": "PENDING"}},
        {"id": "place_junction", "args": {"at": [50, 50]}},
    ])
}

fn selections(app: &Signex, window: iced::window::Id) -> (Vec<SelectedItem>, Vec<SelectedItem>) {
    (
        app.interaction_state.active_canvas().selected.clone(),
        app.interaction_state.canvases[&window].selected.clone(),
    )
}

/// How many parts and wires the sheet at `sheet` holds.
fn counts(app: &Signex, sheet: &Path) -> (usize, usize) {
    let doc = app.document_state.engines[sheet].document();
    (doc.symbols.len(), doc.wires.len())
}

#[test]
fn a_command_clients_list_selects_nothing_it_placed() {
    let (mut app, window) = app_on_sheet();
    let sheet = path("a.snxsch");
    assert_eq!(selections(&app, window), (Vec::new(), Vec::new()));
    let before = counts(&app, &sheet);
    list_through_channel(&mut app, &sheet, placements());
    let after = counts(&app, &sheet);
    assert!(
        after.0 > before.0 && after.1 > before.1,
        "{before:?} -> {after:?}"
    );

    assert_eq!(
        selections(&app, window),
        (Vec::new(), Vec::new()),
        "nothing placed through the command channel is selected"
    );
}

#[test]
fn a_command_clients_edits_leave_the_persons_selection_as_it_was() {
    let (mut app, window) = app_on_sheet();
    let sheet = path("a.snxsch");
    let person = vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
    app.interaction_state.active_canvas_mut().selected = person.clone();
    if let Some(slot) = app.interaction_state.canvases.get_mut(&window) {
        slot.selected = person.clone();
    }

    list_through_channel(&mut app, &sheet, placements());
    assert_eq!(
        selections(&app, window),
        (person.clone(), person.clone()),
        "after a list"
    );

    let document = format!("document={}", sheet.display());
    let before = counts(&app, &sheet);
    let lone = [
        "at=60,60".to_string(),
        "net_name=AUX".into(),
        "lib_id=power:AUX".into(),
        document.clone(),
    ];
    through_channel(&mut app, "place_power_symbol", &lone).expect("a lone placement runs");
    let wire = [
        "start=70,70".to_string(),
        "end=80,70".into(),
        "allow_open=true".into(),
        document,
    ];
    through_channel(&mut app, "place_wire", &wire).expect("a lone wire runs");
    let after = counts(&app, &sheet);
    assert!(
        after.0 > before.0 && after.1 > before.1,
        "{before:?} -> {after:?}"
    );
    assert_eq!(
        selections(&app, window),
        (person.clone(), person),
        "after lone placement commands"
    );
}

/// Everything of the person's editor state a command client's edit must
/// leave alone, as one comparable string: what `interaction_snapshot` reads
/// (tool, selection, text edit, wire, Tab form...) and the placement on the
/// cursor, its pause and the pending power port.
fn editor_state(app: &Signex) -> String {
    let state = &app.interaction_state;
    let session = state.placement.as_ref().map(|session| {
        let kind = match &session.kind {
            PlacementKind::Part { prefix } => format!("Part({prefix})"),
            PlacementKind::Paste => "Paste".to_string(),
            PlacementKind::Stamp => "Stamp".to_string(),
        };
        (
            session.target_sheet.clone(),
            session.reference_override.clone(),
            kind,
            session.designators,
            format!("{:?}", session.payload.fragment().symbols),
        )
    });
    let mut undocked_paused: Vec<String> = state
        .canvases
        .iter()
        .map(|(window, slot)| format!("{window:?}={}", slot.placement_paused))
        .collect();
    undocked_paused.sort();
    format!(
        "{}\ntool={:?}\nsession={session:?}\npause={:?}\ncanvas_paused={}\n\
         undocked_paused={undocked_paused:?}\npending_power={:?}\nediting_text={:?}\n\
         placement_epoch={}",
        interaction_snapshot(app),
        state.current_tool,
        state.placement_pause,
        state.canvas.placement_paused,
        state.pending_power,
        state.editing_text,
        state.placement_epoch,
    )
}

/// The active sheet of `app`.
fn active_sheet(app: &Signex) -> PathBuf {
    app.document_state
        .active_path
        .clone()
        .expect("an active sheet")
}

/// The parts app's sheet, with a text note placed through the channel and
/// the person typing into it.
fn typing_into_a_note(lib: &Library) -> (Signex, PathBuf) {
    let mut app = parts_app_in_project(lib);
    let sheet = active_sheet(&app);
    let at = grid(40.0, 40.0);
    let note = [format!("at={},{}", at.x, at.y), "text=NOTE".to_string()];
    through_channel(&mut app, "place_text", &note).expect("the note lands");
    let uuid = app.document_state.engines[&sheet]
        .document()
        .text_notes
        .iter()
        .find(|n| n.text == "NOTE")
        .expect("the note")
        .uuid;
    app.interaction_state.editing_text = Some(TextEditState {
        uuid,
        kind: SelectedKind::TextNote,
        text: "NOTE typed".into(),
        original_text: "NOTE".into(),
        world_x: at.x,
        world_y: at.y,
        sheet: Some(sheet.clone()),
        placement: None,
    });
    (app, sheet)
}

/// `x,y` of grid point `(i, j)`.
fn at(i: f64, j: f64) -> String {
    let p = grid(i, j);
    format!("{},{}", p.x, p.y)
}

/// A part from `lib` at grid `(i, j)` of `sheet`, as `place_component`
/// operands; the `document` scopes the library to the sheet's project.
fn part_operands(lib: &Library, sheet: &Path, i: f64, j: f64, designator: &str) -> Vec<String> {
    vec![
        format!("document={}", sheet.display()),
        format!("library={}", lib.id),
        "part=SNX-TWO".into(),
        format!("at={}", at(i, j)),
        format!("designator={designator}"),
    ]
}

/// A list with a part, a wire and a label, on the parts app's grid.
fn list_with_a_part(lib: &Library) -> Value {
    json!([
        {"id": "place_component", "args": {
            "library": lib.id.to_string(), "part": "SNX-TWO",
            "at": at(8.0, 16.0), "designator": "U7"}},
        {"id": "place_wire", "args": {
            "start": at(8.0, 30.0), "end": at(16.0, 30.0), "allow_open": true}},
        {"id": "place_net_label", "args": {"at": at(12.0, 34.0), "text": "PENDING"}},
    ])
}

/// Run a lone `place_component` and a list with a part through the channel,
/// and check after each that the editor state is as it was.
fn place_and_compare(app: &mut Signex, sheet: &Path, lib: &Library, why: &str) {
    let before = editor_state(app);
    let parts = counts(app, sheet).0;
    let lone = part_operands(lib, sheet, 24.0, 16.0, "U5");
    if let Err(reason) = through_channel(app, "place_component", &lone) {
        panic!("{why}: the part did not land: {reason}");
    }
    assert!(counts(app, sheet).0 > parts, "{why}: the part landed");
    assert_eq!(editor_state(app), before, "{why}: after place_component");

    let parts = counts(app, sheet).0;
    list_through_channel(app, sheet, list_with_a_part(lib));
    assert!(
        counts(app, sheet).0 > parts,
        "{why}: the list's part landed"
    );
    assert_eq!(editor_state(app), before, "{why}: after apply_edits");
}

/// The Select tool with a text edit open: both stay.
#[test]
fn a_command_clients_part_leaves_select_and_an_open_text_edit_alone() {
    let lib = library();
    let (mut app, sheet) = typing_into_a_note(&lib);
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.interaction_state.editing_text.is_some());
    place_and_compare(&mut app, &sheet, &lib, "select and typing");
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(
        app.interaction_state.editing_text.is_some(),
        "the text edit stays open"
    );
}

/// A part the person has on the cursor, paused by Tab with a designator
/// typed: the armed tool, the session and the pause all stay.
#[test]
fn a_command_clients_part_leaves_an_armed_and_paused_placement_alone() {
    let lib = library();
    let mut app = parts_app_in_project(&lib);
    let sheet = active_sheet(&app);
    let fragment = SchematicSheet {
        symbols: vec![Symbol {
            lib_id: "lib:r".into(),
            reference: "R?".into(),
            value: "10k".into(),
            unit: 1,
            ..Default::default()
        }],
        ..SchematicSheet::default()
    };
    app.arm_placement_session(
        signex_engine::PlacementPayload::new(fragment),
        &sheet,
        PlacementKind::Part { prefix: "R".into() },
    );
    let armed = app.interaction_state.current_tool;
    assert_ne!(armed, Tool::Select, "a placement tool is armed");
    if let Some(session) = app.interaction_state.placement.as_mut() {
        session.reference_override = Some("R9".into());
    }
    // As typing the designator does: the part on the cursor shows it.
    app.refresh_placement_reference();
    app.interaction_state.placement_pause = Some(SheetPlacementPause::Sheet {
        before: None,
        at_pause: None,
        reference_override: Some("R9".into()),
        window: None,
    });
    app.interaction_state.canvas.placement_paused = true;
    // An undocked canvas frozen by the pause, and a power port picked for
    // the next click: a client must leave both alone too.
    let mut undocked = crate::canvas::CanvasSlot::default();
    undocked.placement_paused = true;
    (app.interaction_state.canvases).insert(iced::window::Id::unique(), undocked);
    app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));

    place_and_compare(&mut app, &sheet, &lib, "armed and paused");
    assert_eq!(
        app.interaction_state.pending_power,
        Some(("GND".to_string(), "power:GND".to_string())),
        "the picked power port stays"
    );
    let state = &app.interaction_state;
    assert_eq!(state.current_tool, armed, "the tool stays armed");
    assert!(state.placement.is_some(), "the part stays on the cursor");
    assert!(state.placement_pause.is_some(), "the pause stays");
    assert!(state.canvas.placement_paused);
}
