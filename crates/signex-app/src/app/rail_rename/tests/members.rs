//! #4071: a rail rename changes what the netlist joins to the rail by name,
//! so the nets are the same pins after it, and nothing the netlist keeps off
//! the rail. Read on the shared #4046 sheets (`signex_net::join_cases`).

use signex_net::join_cases::label_port_join::{
    self as fixture, GND, LABEL_R2_2, LABEL_R3_2, PWR1, Project, R1, R2, R3, R4, SHEET_A, SHEET_B,
};
use signex_net::{build_netlist, build_project_netlist};
use signex_types::net::{Net, Netlist};
use signex_types::schematic::{Label, LabelType, Point, SchDirective, SchematicSheet};
use uuid::Uuid;

use super::{CLOSED_PORT, PORT, power_port, project, read_sheet, rename, value, write_sheet};
use crate::app::rail_rename::rail_commands;
use crate::app::{EditMsg, Message, Signex};

const NEW: &str = "AGND";

/// `sheet` after the rail GND is renamed to [`NEW`] on it.
fn renamed(sheet: SchematicSheet) -> SchematicSheet {
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    let commands = rail_commands(engine.document(), GND, NEW);
    engine
        .execute_batch_grouped(commands, None)
        .expect("the edits apply");
    engine.document().clone()
}

/// `project` after the rename on every sheet.
fn renamed_project(mut project: Project) -> Project {
    project.sheets = (project.sheets.into_iter())
        .map(|(key, sheet)| (key, renamed(sheet)))
        .collect();
    project
}

fn net_of(netlist: &Netlist, symbol: Uuid) -> &Net {
    (netlist.nets.iter())
        .find(|net| has_pin_2(net, symbol))
        .unwrap_or_else(|| panic!("{symbol}.2 is on no net: {netlist:?}"))
}

fn has_pin_2(net: &Net, symbol: Uuid) -> bool {
    (net.terminals.iter()).any(|t| t.symbol == symbol && t.pin == "2")
}

fn label_text(sheet: &SchematicSheet, id: Uuid) -> &str {
    let label = sheet.labels.iter().find(|l| l.uuid == id).expect("label");
    &label.text
}

/// The issue's steps: the GND port on R1.2, local GND labels on R2.2 and R3.2.
#[test]
fn a_rename_keeps_a_local_label_and_its_sheets_port_on_one_net() {
    let netlist = build_netlist(&renamed(fixture::one_sheet()));
    let rail = net_of(&netlist, R1);
    assert_eq!(rail.name, NEW);
    for symbol in [R2, R3] {
        assert!(has_pin_2(rail, symbol), "{symbol}.2 split off: {netlist:?}");
    }
}

/// The netlist joins names without their outer spaces (#3682), and so does
/// the rename.
#[test]
fn a_padded_label_is_renamed_with_the_rail() {
    let mut sheet = fixture::one_sheet();
    for label in &mut sheet.labels {
        label.text = format!(" {GND} ");
    }
    let netlist = build_netlist(&renamed(sheet));
    let rail = net_of(&netlist, R1);
    assert!(has_pin_2(rail, R2) && has_pin_2(rail, R3), "{netlist:?}");
}

/// Sheet A has local GND labels and no carrier of the name: its own net,
/// which the rename of sheet B's rail leaves alone.
#[test]
fn a_local_label_on_a_sheet_without_the_rail_keeps_its_name() {
    assert!(rail_commands(&fixture::labels_only(), GND, NEW).is_empty());

    let stitched = build_project_netlist(&renamed_project(fixture::apart_project()).graph());
    let local = net_of(&stitched.netlist, R2);
    assert_eq!(local.name, GND);
    assert!(has_pin_2(local, R3));
    assert_eq!(net_of(&stitched.netlist, R4).name, NEW);
}

/// Sheet A holds the rail only through a Port (global label) on R2.2. It joins
/// sheet B's port by name, and sheet A's local label with it.
#[test]
fn a_port_label_takes_its_sheet_onto_the_renamed_rail() {
    let mut a = fixture::labels_only();
    for label in a.labels.iter_mut().filter(|l| l.uuid == LABEL_R2_2) {
        label.label_type = LabelType::Global;
    }
    let pages = vec![(SHEET_A, a), (SHEET_B, fixture::port_sheet())];
    let project = Project::of_pages(pages);
    let assert_joined = |netlist: &Netlist, name: &str| {
        let rail = net_of(netlist, R4);
        assert_eq!(rail.name, name);
        assert!(has_pin_2(rail, R2) && has_pin_2(rail, R3), "{netlist:?}");
    };
    assert_joined(&build_project_netlist(&project.graph()).netlist, GND);

    let project = renamed_project(project);

    assert_joined(&build_project_netlist(&project.graph()).netlist, NEW);
}

/// A port that only touches a port of another value joins nothing by name,
/// and neither does a port under a Compile Mask: the local label is another
/// net and keeps its name, while the port itself is renamed.
#[test]
fn a_port_that_names_no_net_takes_no_local_label_along() {
    let mut masked = fixture::one_sheet();
    masked.directives.push(SchDirective::CompileMask {
        uuid: Uuid::from_u128(0x4071),
        start: Point::new(34.0, 19.0),
        end: Point::new(36.0, 21.0),
    });
    for sheet in [fixture::touching_ports(), masked] {
        let sheet = renamed(sheet);
        let port = sheet.symbols.iter().find(|s| s.uuid == PWR1);
        assert_eq!(port.expect("the port").value, NEW);
        assert_eq!(label_text(&sheet, LABEL_R3_2), GND);
    }
}

const PORT_LABEL: Uuid = Uuid::from_u128(0x81);
const LOCAL_LABEL: Uuid = Uuid::from_u128(0x82);

/// The closed child of [`project`], without a +3V3 port, with `labels` added.
fn project_with_child_labels(
    dir: &tempfile::TempDir,
    labels: Vec<Label>,
) -> (Signex, std::path::PathBuf) {
    let (app, _top, child) = project(dir, power_port(CLOSED_PORT, "+5V"));
    let mut sheet = read_sheet(&child);
    sheet.labels.extend(labels);
    write_sheet(&child, sheet);
    (app, child)
}

fn local_label() -> Label {
    Label::with_id(LOCAL_LABEL, "+3V3", Point::new(80.0, 90.0), LabelType::Net)
}

/// A closed sheet on the rail only through a Port is read and changed, its
/// local label too.
#[test]
fn a_closed_sheet_on_the_rail_through_a_port_label_is_renamed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let at = Point::new(80.0, 80.0);
    let port = Label::with_id(PORT_LABEL, "+3V3", at, LabelType::Global);
    let (mut app, child) = project_with_child_labels(&dir, vec![port, local_label()]);

    rename(&mut app, "+3V3_MCU");

    let sheet = app.document_state.engines[&child].document();
    for id in [PORT_LABEL, LOCAL_LABEL] {
        assert_eq!(label_text(sheet, id), "+3V3_MCU");
    }
    assert_eq!(value(&app, &child, CLOSED_PORT), "+5V");
}

/// The closed sheet's labels change in the rename's one undo step, so one
/// undo puts the sheet back to its file.
#[test]
fn one_undo_takes_back_the_labels_of_a_closed_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let at = Point::new(80.0, 80.0);
    let port = Label::with_id(PORT_LABEL, "+3V3", at, LabelType::Global);
    let (mut app, child) = project_with_child_labels(&dir, vec![port, local_label()]);
    let top = dir.path().join("top.snxsch");
    let on_disk = std::fs::read(&child).expect("child");
    rename(&mut app, "+3V3_MCU");
    assert!(app.document_state.is_document_dirty(&child));

    let _ = app.update(Message::Edit(EditMsg::Undo));

    assert_eq!(value(&app, &top, PORT), "+3V3");
    assert!(!app.document_state.engines[&top].can_undo(), "one step");
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    assert_eq!(std::fs::read(&child).expect("child"), on_disk);
}

/// A closed sheet with only a local label of the name is not on the rail: the
/// rename runs and leaves it closed.
#[test]
fn a_closed_sheet_with_only_a_local_label_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, child) = project_with_child_labels(&dir, vec![local_label()]);
    let top = dir.path().join("top.snxsch");

    rename(&mut app, "+3V3_MCU");

    assert_eq!(value(&app, &top, PORT), "+3V3_MCU");
    assert!(!app.document_state.engines.contains_key(&child));
}
