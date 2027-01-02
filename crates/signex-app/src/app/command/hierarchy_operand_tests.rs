//! #2199 PR C — sheet symbols, sheet entries and Sync Sheet Pins from
//! operands: one undoable edit each, no file written, the connection rule and
//! the refusals.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use serde_json::{Value, json};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::canvas::placement_tests::grid;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::sheet_hierarchy::{SheetHierarchy, SheetNode, SheetNodeKind};
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

/// A grid-snapping app with `sheet` active as `main.snxsch` in `dir`.
fn app_in(dir: &Path, sheet: SchematicSheet) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet);
    app
}

fn pt(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    app.run_operands_settled(&id, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

/// `Charger` from grid (20, 20) to (40, 40): its left border is x = 25.4.
fn sheet_symbol(app: &mut Signex, name: &str, file: &str) -> CommandOutcome {
    run(
        app,
        "place_sheet_symbol",
        &[
            format!("start={}", pt(grid(20.0, 20.0))),
            format!("end={}", pt(grid(40.0, 40.0))),
            format!("name={name}"),
            format!("file={file}"),
        ],
    )
}

fn entry(app: &mut Signex, sheet: &str, at: Point, name: &str) -> CommandOutcome {
    run(
        app,
        "place_sheet_entry",
        &[
            format!("sheet={sheet}"),
            format!("at={}", pt(at)),
            format!("name={name}"),
        ],
    )
}

/// A point on Charger's left border, `row` grid steps down.
fn left(row: f64) -> Point {
    grid(20.0, 20.0 + row)
}

#[test]
fn a_sheet_symbol_is_placed_from_corners_and_refers_to_its_file_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    let answer = answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    assert_eq!(answer["name"], "Charger");
    assert_eq!(answer["file"], "charger.snxsch");
    assert_eq!(answer["at"], json!([25.4, 25.4]));
    assert_eq!(answer["size"], json!([25.4, 25.4]));
    let placed = &doc(&app).child_sheets[0];
    assert_eq!(
        (placed.name.as_str(), placed.filename.as_str()),
        ("Charger", "charger.snxsch")
    );
    assert_eq!(placed.uuid.to_string(), answer["id"]);
    assert!(
        !dir.path().join("charger.snxsch").exists(),
        "no file is written"
    );
    // One undo takes it back.
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
    assert!(doc(&app).child_sheets.is_empty());
}

#[test]
fn a_sheet_symbol_file_outside_the_folder_or_off_grid_corners_are_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    for (file, needle) in [
        ("../outside.snxsch", "inside the project folder"),
        ("charger.txt", "must end in .snxsch"),
    ] {
        let reason = refusal(sheet_symbol(&mut app, "Charger", file));
        assert!(reason.contains(needle), "{file}: {reason}");
    }
    let off = run(
        &mut app,
        "place_sheet_symbol",
        &[
            "start=1,1".into(),
            format!("end={}", pt(grid(40.0, 40.0))),
            "name=Charger".into(),
            "file=charger.snxsch".into(),
        ],
    );
    assert!(refusal(off).contains("is not where a click lands"));
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let twice = sheet_symbol(&mut app, "Other", "charger.snxsch");
    assert!(refusal(twice).contains("one file is placed once"));
    let same_name = sheet_symbol(&mut app, "Charger", "other.snxsch");
    assert!(refusal(same_name).contains("already on this sheet"));
    assert_eq!(doc(&app).child_sheets.len(), 1);
}

fn node(dir: &Path, file: &str, children: Vec<SheetNode>) -> SheetNode {
    SheetNode {
        name: file.into(),
        filename: file.into(),
        placed_as: Some(Uuid::now_v7()),
        path: dir.join(file),
        kind: SheetNodeKind::Present,
        detail: None,
        children,
    }
}

#[test]
fn a_sheet_symbol_of_this_sheet_or_an_ancestor_is_refused_and_a_sibling_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    // In memory: top places mid, mid places main (the edited sheet) and side.
    let d = dir.path();
    let main = node(d, "main.snxsch", Vec::new());
    let mid = node(
        d,
        "mid.snxsch",
        vec![main, node(d, "side.snxsch", Vec::new())],
    );
    app.document_view.panel_ctx.navigator.hierarchy = Some(SheetHierarchy {
        root: Some(node(d, "top.snxsch", vec![mid])),
        ..Default::default()
    });
    let itself = refusal(sheet_symbol(&mut app, "Self", "main.snxsch"));
    assert!(itself.contains("`file` is this sheet"), "{itself}");
    for file in ["mid.snxsch", "top.snxsch", "./sub/../top.snxsch"] {
        let reason = refusal(sheet_symbol(&mut app, "Up", file));
        assert!(
            reason.contains("is an ancestor of this sheet"),
            "{file}: {reason}"
        );
    }
    assert!(doc(&app).child_sheets.is_empty());
    answered(sheet_symbol(&mut app, "Side", "side.snxsch"));
}

#[test]
fn an_entry_goes_on_the_border_and_a_pin_reference_finds_it_next() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let answer = answered(entry(&mut app, "Charger", left(4.0), "SDA"));
    assert_eq!(answer["name"], "SDA");
    assert_eq!(answer["direction"], "input", "the left edge's default");
    assert_eq!(answer["at"], json!([left(4.0).x, left(4.0).y]));
    let wire = run(
        &mut app,
        "place_wire",
        &[
            "start=Charger.SDA".into(),
            format!("end={}", pt(grid(10.0, 24.0))),
            "allow_open=true".into(),
        ],
    );
    assert!(matches!(wire, CommandOutcome::Answered(_)), "{wire:?}");
    let placed = &doc(&app).wires[0];
    assert!(placed.start == left(4.0) || placed.end == left(4.0));
}

#[test]
fn an_entry_off_the_border_twice_named_or_on_an_unknown_sheet_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let inside = refusal(entry(&mut app, "Charger", grid(30.0, 30.0), "SDA"));
    assert!(inside.contains("is not on the border"), "{inside}");
    let corner = refusal(entry(&mut app, "Charger", grid(20.0, 20.0), "SDA"));
    assert!(corner.contains("is not on the border"), "{corner}");
    answered(entry(&mut app, "Charger", left(4.0), "SDA"));
    let twice = refusal(entry(&mut app, "Charger", left(8.0), "SDA"));
    assert!(twice.contains("already has an entry `SDA`"));
    let unknown = refusal(entry(&mut app, "Nope", left(8.0), "SCL"));
    assert!(unknown.contains("no sheet symbol `Nope`"));
    let bad_direction = run(
        &mut app,
        "place_sheet_entry",
        &[
            "sheet=Charger".into(),
            format!("at={}", pt(left(8.0))),
            "name=SCL".into(),
            "direction=sideways".into(),
        ],
    );
    assert!(refusal(bad_direction).contains("`direction` must be"));
    assert_eq!(doc(&app).child_sheets[0].pins.len(), 1);
}

#[test]
fn an_entry_on_an_ambiguous_sheet_name_or_a_wire_end_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let symbol = |x: f64| {
        signex_engine::child_sheet_from_corners(
            grid(x, 20.0),
            grid(x + 20.0, 40.0),
            "Twin",
            &mut signex_types::object_id::UuidV7Ids,
        )
        .expect("big enough")
    };
    let sheet = SchematicSheet {
        child_sheets: vec![symbol(20.0), symbol(60.0)],
        ..Default::default()
    };
    let mut app = app_in(dir.path(), sheet);
    let twins = refusal(entry(&mut app, "Twin", left(4.0), "SDA"));
    assert!(twins.contains("2 sheet symbols"), "{twins}");

    let wired = SchematicSheet {
        child_sheets: vec![symbol(20.0)],
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: grid(10.0, 24.0),
            end: left(4.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut app = app_in(dir.path(), wired);
    let reason = refusal(entry(&mut app, "Twin", left(4.0), "SDA"));
    assert!(reason.contains("would land on another wire"), "{reason}");
}

#[test]
fn a_bus_entry_on_a_bus_or_an_entry_on_a_no_connect_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheet = SchematicSheet {
        // A vertical bus along Charger's left border, and a no-connect on it.
        buses: vec![signex_types::schematic::Bus {
            uuid: Uuid::now_v7(),
            start: left(2.0),
            end: left(10.0),
            ..Default::default()
        }],
        no_connects: vec![signex_types::schematic::NoConnect {
            uuid: Uuid::now_v7(),
            position: left(12.0),
        }],
        ..Default::default()
    };
    let mut app = app_in(dir.path(), sheet);
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let on_bus = refusal(entry(&mut app, "Charger", left(6.0), "D[0..7]"));
    assert!(on_bus.contains("would land on a bus at"), "{on_bus}");
    let on_nc = refusal(entry(&mut app, "Charger", left(12.0), "SDA"));
    assert!(
        on_nc.contains("would land on a no-connect marker"),
        "{on_nc}"
    );
    // A plain-named entry on the bus joins nothing (D5.4).
    answered(entry(&mut app, "Charger", left(6.0), "SDA"));
}

/// Write the child sheet `file` in `dir` with hierarchical labels `names`.
fn write_child(dir: &Path, file: &str, names: &[&str]) -> PathBuf {
    let path = dir.join(file);
    let labels = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            Label::new(
                *name,
                Point::new(20.0, 20.0 + 5.08 * i as f64),
                LabelType::Hierarchical,
            )
        })
        .collect();
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        labels,
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(path.clone()))
        .expect("engine")
        .save()
        .expect("write child");
    path
}

fn sync(app: &mut Signex) -> CommandOutcome {
    run(app, "sync_sheet_pins", &["sheet=Charger".into()])
}

#[test]
fn sync_sheet_pins_adds_removes_and_keeps_entries_by_the_child_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_child(dir.path(), "charger.snxsch", &["SDA", "SCL"]);
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    // No selection: the operand names the sheet symbol.
    let first = answered(sync(&mut app));
    assert_eq!(first["added"], json!(["SCL", "SDA"]));
    assert_eq!(first["removed"], json!([]));

    write_child(dir.path(), "charger.snxsch", &["SDA", "VIN"]);
    let second = answered(sync(&mut app));
    assert_eq!(second["added"], json!(["VIN"]));
    assert_eq!(second["removed"], json!(["SCL"]));
    assert_eq!(second["kept"], json!(["SDA"]));
    // One undo takes back one sync.
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
    let mut names: Vec<&str> = doc(&app).child_sheets[0]
        .pins
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["SCL", "SDA"]);
}

/// The second sync finds nothing to do: it answers and says so, and adds no
/// undo step.
#[test]
fn sync_sheet_pins_of_matching_entries_says_so_and_is_no_undo_step() {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    write_child(dir.path(), "matching_b7.snxsch", &["SDA"]);
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "matching_b7.snxsch"));
    answered(sync(&mut app));
    let again = answered(sync(&mut app));
    assert_eq!(again["added"], json!([]));
    assert_eq!(again["kept"], json!(["SDA"]));
    let line = "Sync Sheet Pins: pins for 'matching_b7.snxsch' already match its labels";
    assert!(caught.lines().iter().any(|entry| entry.message == line));
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
    assert!(doc(&app).child_sheets[0].pins.is_empty(), "the first sync");
}

/// `document` names a sheet behind the one in view: the grid, the sheet
/// symbol, the contacts and the child file are that sheet's.
#[test]
fn an_entry_and_a_sync_on_a_named_sheet_are_judged_on_that_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_child(dir.path(), "charger.snxsch", &["SDA", "SCL"]);
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let main = dir.path().join("main.snxsch");
    // The sheet in view has a coarser grid and a wire end where the entry goes.
    let front = SchematicSheet {
        grid_mm: 2.54,
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: grid(10.0, 25.0),
            end: left(5.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    add_sheet_with(&mut app, &dir.path().join("front.snxsch"), front);

    let document = format!("document={}", main.display());
    let operands = [
        "sheet=Charger".to_string(),
        format!("at={}", pt(left(5.0))),
        "name=SDA".to_string(),
        document.clone(),
    ];
    answered(run(&mut app, "place_sheet_entry", &operands));
    let operands = ["sheet=Charger".to_string(), document];
    let synced = answered(run(&mut app, "sync_sheet_pins", &operands));

    assert_eq!(synced["added"], json!(["SCL"]));
    assert_eq!(synced["kept"], json!(["SDA"]));
    let named = app.document_state.engines[&main].document();
    assert_eq!(named.child_sheets[0].pins.len(), 2);
    assert!(doc(&app).child_sheets.is_empty(), "the sheet in view");
}

/// The sheet in view is in another folder and has a `Charger` of its own:
/// the names, the files and their folder are those of the named sheet.
#[test]
fn sheet_symbols_and_their_sync_on_a_named_sheet_are_judged_on_that_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_child(dir.path(), "charger.snxsch", &["SDA", "SCL"]);
    write_child(dir.path(), "buck.snxsch", &["VIN"]);
    let mut app = app_in(dir.path(), SchematicSheet::default());
    let main = dir.path().join("main.snxsch");
    let front = dir.path().join("view").join("front.snxsch");
    add_sheet_with(&mut app, &front, SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let document = format!("document={}", main.display());

    let placed = [
        format!("start={}", pt(grid(20.0, 20.0))),
        format!("end={}", pt(grid(40.0, 40.0))),
        "name=Charger".to_string(),
        "file=charger.snxsch".to_string(),
        document.clone(),
    ];
    answered(run(&mut app, "place_sheet_symbol", &placed));
    let synced = [
        "symbol=Charger".to_string(),
        "direction=to_symbol".to_string(),
        document.clone(),
    ];
    let synced = answered(run(&mut app, "sync_sheet_entries", &synced));
    let made = [
        format!("path={}", dir.path().join("buck.snxsch").display()),
        format!("at={}", pt(grid(60.0, 20.0))),
        document,
    ];
    let made = answered(run(&mut app, "create_sheet_symbol_from_sheet", &made));

    assert_eq!(synced["added"], json!(["SCL", "SDA"]));
    assert_eq!(made["file"], "buck.snxsch");
    assert_eq!(made["entries"], json!(["VIN"]));
    let named = app.document_state.engines[&main].document();
    assert_eq!(named.child_sheets.len(), 2);
    let in_view = &doc(&app).child_sheets;
    assert_eq!(in_view.len(), 1, "the sheet in view");
    assert!(in_view[0].pins.is_empty(), "the sheet in view");
}

#[test]
fn sync_sheet_pins_of_a_missing_child_file_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let reason = refusal(sync(&mut app));
    assert!(reason.contains("child schematic not found"), "{reason}");
    let unknown = refusal(run(&mut app, "sync_sheet_pins", &["sheet=Nope".into()]));
    assert!(unknown.contains("no sheet symbol `Nope`"));
}

/// The place check of `place_sheet_symbol`: a child behind a linked folder is
/// refused, and the symbol keeps its entries.
#[cfg(unix)]
#[test]
fn sync_sheet_pins_asks_the_place_check_of_placing_a_sheet_symbol() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    let parts = project.join("parts");
    std::fs::create_dir_all(&parts).expect("the folder");
    write_child(&parts, "charger.snxsch", &["SDA"]);
    let mut app = app_in(&project, SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "parts/charger.snxsch"));
    let first = answered(sync(&mut app));
    assert_eq!(first["added"], json!(["SDA"]), "{first}");

    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(&parts, &elsewhere).expect("the folder moves");
    std::os::unix::fs::symlink(&elsewhere, &parts).expect("a link");
    write_child(&elsewhere, "charger.snxsch", &["SCL"]);
    let reason = refusal(sync(&mut app));

    assert!(
        reason.contains("the sheet must be inside the project folder"),
        "{reason}"
    );
    let pins = &doc(&app).child_sheets[0].pins;
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].name, "SDA");
}

/// A sheet symbol whose file leaves the folder: the sync is refused and
/// Messages names the file. A read-only sheet says only that it is read-only.
#[test]
fn a_sync_of_a_file_outside_the_folder_is_said_only_on_a_sheet_that_takes_edits() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), SchematicSheet::default());
    answered(sheet_symbol(&mut app, "Charger", "charger.snxsch"));
    let main = dir.path().join("main.snxsch");
    let mut outside = doc(&app).clone();
    outside.child_sheets[0].filename = "../outside.snxsch".into();
    for (newer, reason, lines) in [
        (None, "references no file ('../outside.snxsch')", 1),
        (Some("snxsch/9.9".to_string()), "read-only", 0),
    ] {
        let mut sheet = outside.clone();
        sheet.unknown.newer_minor_source = newer;
        let engine = signex_engine::Engine::new(sheet).expect("engine");
        app.document_state.engines.insert(main.clone(), engine);
        // The command is planned and refused with the app, on this thread.
        let caught = OwnLines::begin();

        let refused = refusal(sync(&mut app));

        assert!(refused.contains(reason), "{refused}");
        let said = caught.lines();
        let named = (said.iter()).filter(|line| line.message.contains("outside.snxsch"));
        assert_eq!(named.count(), lines, "{said:?}");
    }
}
