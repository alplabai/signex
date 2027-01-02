//! #1667 — the operand forms of the placement extras: the file is read off
//! the UI thread, the content lands in one undo step, the answer says what
//! was placed, and the key reaches the same handler.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use serde_json::{Value, json};
use signex_types::schematic::{
    HAlign, LibSymbol, Point, SchDrawing, SchematicSheet, Symbol, TextNote, TextProp, VAlign, Wire,
};
use uuid::Uuid;

use super::bridge::core_to_message;
use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, Message, PlacementExtrasMsg, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

fn run(app: &mut Signex, command: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(command).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands");
    app.run_operands_settled(&command, &args).0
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

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn empty_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    }
}

fn app_in(dir: &Path, sheet: SchematicSheet) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet);
    app
}

/// A block file: one wire, one text note and one line.
fn write_block(dir: &Path) -> PathBuf {
    let mut block = empty_sheet();
    block.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.16, 0.0),
        ..Default::default()
    });
    block.text_notes.push(TextNote {
        uuid: Uuid::now_v7(),
        text: "note".into(),
        position: Point::new(5.08, 5.08),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    });
    block.drawings.push(SchDrawing::Line {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 10.16),
        end: Point::new(10.16, 10.16),
        width: 0.2,
        stroke_color: None,
        locked: false,
    });
    let text = signex_types::format::SnxSchematic::new(block)
        .write_string()
        .expect("the block encodes");
    let path = dir.join("block.snxsch");
    std::fs::write(&path, text).expect("block written");
    path
}

#[test]
fn place_design_block_places_the_file_content_in_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let block = write_block(dir.path());
    let mut app = app_in(dir.path(), empty_sheet());

    let answer = answered(run(
        &mut app,
        "place_design_block",
        &[format!("path={}", block.display()), "at=50.8,50.8".into()],
    ));

    assert_eq!(answer, json!({"placed": 3, "skipped_sheet_symbols": 0}));
    assert_eq!(doc(&app).wires.len(), 1);
    assert_eq!(doc(&app).text_notes.len(), 1);
    assert_eq!(doc(&app).drawings.len(), 1);
    undo(&mut app);
    let sheet = doc(&app);
    assert!(sheet.wires.is_empty() && sheet.text_notes.is_empty() && sheet.drawings.is_empty());
}

#[test]
fn place_design_block_off_the_grid_is_refused_and_places_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let block = write_block(dir.path());
    let mut app = app_in(dir.path(), empty_sheet());

    let reason = refusal(run(
        &mut app,
        "place_design_block",
        &[format!("path={}", block.display()), "at=50.9,50.8".into()],
    ));

    assert!(reason.contains("not where a click lands"), "{reason}");
    assert!(doc(&app).wires.is_empty());
}

/// The call names a design block's file itself and only looks at it, so it is
/// read under any name.
#[test]
fn place_design_block_takes_a_file_with_another_extension() {
    let dir = tempfile::tempdir().expect("tempdir");
    let block = dir.path().join("block.txt");
    std::fs::rename(write_block(dir.path()), &block).expect("rename");
    let mut app = app_in(dir.path(), empty_sheet());

    let answer = answered(run(
        &mut app,
        "place_design_block",
        &[format!("path={}", block.display()), "at=50.8,50.8".into()],
    ));

    assert_eq!(answer, json!({"placed": 3, "skipped_sheet_symbols": 0}));
}

#[test]
fn place_design_block_of_a_missing_file_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path(), empty_sheet());
    let missing = dir.path().join("nowhere.snxsch");

    let reason = refusal(run(
        &mut app,
        "place_design_block",
        &[format!("path={}", missing.display()), "at=50.8,50.8".into()],
    ));

    assert!(reason.contains("no file"), "{reason}");
}

#[test]
fn import_graphics_places_the_drawings_and_counts_what_it_skipped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dxf = dir.path().join("logo.dxf");
    std::fs::write(
        &dxf,
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n10.16\n21\n0\n\
         0\nTEXT\n10\n0\n20\n0\n1\nhi\n0\nENDSEC\n0\nEOF\n",
    )
    .expect("dxf written");
    let mut app = app_in(dir.path(), empty_sheet());

    let answer = answered(run(
        &mut app,
        "import_graphics",
        &[format!("path={}", dxf.display()), "at=50.8,50.8".into()],
    ));

    assert_eq!(answer, json!({"placed": 1, "skipped": 1}));
    let [SchDrawing::Line { start, end, .. }] = doc(&app).drawings.as_slice() else {
        panic!("{:?}", doc(&app).drawings);
    };
    assert!((end.x - start.x - 10.16).abs() < 1e-9, "the length is kept");
    undo(&mut app);
    assert!(doc(&app).drawings.is_empty());
}

/// The line that counts what an import left out is in Messages once, and the
/// centre of the drawings is the point of the view's grid nearest to it
/// (2.54 mm here, where the sheet's own is 1.27 mm).
#[test]
fn import_graphics_says_what_it_skipped_and_centres_on_the_view_grid() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dxf = dir.path().join("short.dxf");
    std::fs::write(
        &dxf,
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n2.54\n21\n0\n\
         0\nTEXT\n10\n0\n20\n0\n1\nhi\n0\nENDSEC\n0\nEOF\n",
    )
    .expect("dxf written");
    let mut app = app_in(dir.path(), empty_sheet());
    let operands = [format!("path={}", dxf.display()), "at=50.8,50.8".into()];
    let caught = OwnLines::begin();

    answered(run(&mut app, "import_graphics", &operands));

    // Messages cuts a line at 160 bytes, which a long temp path reaches.
    let line = format!("Import graphics: 1 entit(ies) in {} are not", dxf.display());
    assert_eq!(caught.count(&line), 1, "{:?}", caught.messages());
    let [SchDrawing::Line { start, .. }] = doc(&app).drawings.as_slice() else {
        panic!("{:?}", doc(&app).drawings);
    };
    // The centre of the line, 1.27, is held at 2.54.
    assert!((start.x - 48.26).abs() < 1e-9, "{}", start.x);
}

/// A file without a drawing is refused by its name, and nothing is said of
/// what it holds instead.
#[test]
fn import_graphics_of_a_file_with_only_text_names_the_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dxf = dir.path().join("text.dxf");
    std::fs::write(
        &dxf,
        "0\nSECTION\n2\nENTITIES\n0\nTEXT\n10\n0\n20\n0\n1\nhi\n0\nENDSEC\n0\nEOF\n",
    )
    .expect("dxf written");
    let mut app = app_in(dir.path(), empty_sheet());
    let operands = [format!("path={}", dxf.display()), "at=50.8,50.8".into()];
    let caught = OwnLines::begin();

    let reason = refusal(run(&mut app, "import_graphics", &operands));

    assert_eq!(
        reason,
        format!(
            "{}: the file has no lines, circles, arcs or polylines",
            dxf.display()
        )
    );
    assert!(!caught.said("entit(ies)"), "{:?}", caught.messages());
    assert!(doc(&app).drawings.is_empty());
}

/// A DXF file with one line and the `$INSUNITS` value line `units`.
fn dxf_with_units(dir: &Path, units: &str) -> PathBuf {
    let dxf = dir.join("u.dxf");
    std::fs::write(
        &dxf,
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{units}\n0\nENDSEC\n\
             0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n10.16\n21\n0\n\
             0\nENDSEC\n0\nEOF\n"
        ),
    )
    .expect("dxf written");
    dxf
}

/// A stated `$INSUNITS` Import Graphics cannot read is the command's refusal
/// and adds no drawing (#4024).
#[test]
fn import_graphics_with_unreadable_units_is_refused_and_places_nothing() {
    for units in ["abc", "3"] {
        let dir = tempfile::tempdir().expect("tempdir");
        let dxf = dxf_with_units(dir.path(), units);
        let mut app = app_in(dir.path(), empty_sheet());
        let operands = [format!("path={}", dxf.display()), "at=50.8,50.8".into()];

        let reason = refusal(run(&mut app, "import_graphics", &operands));

        assert_eq!(
            reason,
            format!(
                "{}: the drawing units ({units}) are not supported",
                dxf.display()
            )
        );
        assert!(doc(&app).drawings.is_empty(), "units {units}");
    }
}

/// From the file dialog, the same refusal reaches Messages once and nothing
/// goes on the cursor or the sheet (#4024).
#[test]
fn import_graphics_picked_with_unreadable_units_says_so_in_messages() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dxf = dxf_with_units(dir.path(), "abc");
    let mut app = app_in(dir.path(), empty_sheet());
    let caught = OwnLines::begin();

    crate::app::path_ops::settle(
        &mut app,
        Message::Edit(EditMsg::Extras(PlacementExtrasMsg::ImportGraphicsPicked(
            Some(dxf.clone()),
        ))),
    );

    let line = crate::diagnostics::compact_message(&format!(
        "Import graphics: {}: the drawing units (abc) are not supported",
        dxf.display()
    ));
    assert_eq!(caught.count(&line), 1, "{:?}", caught.messages());
    assert!(app.interaction_state.placement.is_none());
    assert!(doc(&app).drawings.is_empty());
}

fn field(x: f64, y: f64) -> TextProp {
    TextProp {
        position: Point::new(x, y),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    }
}

#[test]
fn autoplace_fields_names_its_part_and_document() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut sheet = empty_sheet();
    let body: LibSymbol = serde_json::from_str(r#"{"id":"lib:r"}"#).unwrap();
    sheet.lib_symbols.insert(body.id.clone(), body);
    let id = Uuid::now_v7();
    sheet.symbols.push(Symbol {
        uuid: id,
        lib_id: "lib:r".into(),
        reference: "R1".into(),
        position: Point::new(50.8, 50.8),
        unit: 1,
        ref_text: Some(field(150.0, 10.0)),
        fields_user_placed: true,
        ..Default::default()
    });
    let mut app = app_in(dir.path(), sheet);
    let document = dir.path().join("main.snxsch");

    let answer = answered(run(
        &mut app,
        "autoplace_fields",
        &[
            format!("id={id}"),
            format!("document={}", document.display()),
        ],
    ));

    assert_eq!(answer, json!({"id": id.to_string(), "moved": true}));
    assert!(!doc(&app).symbols[0].fields_user_placed);

    let again = answered(run(
        &mut app,
        "autoplace_fields",
        &[
            format!("id={id}"),
            format!("document={}", document.display()),
        ],
    ));
    assert_eq!(again, json!({"id": id.to_string(), "moved": false}));

    let unknown = refusal(run(
        &mut app,
        "autoplace_fields",
        &[
            format!("id={}", Uuid::now_v7()),
            format!("document={}", document.display()),
        ],
    ));
    assert!(unknown.contains("no part"), "{unknown}");
}

/// #2959: `autoplace_fields` answers with what moved and also reports the
/// undo group of its step; one undo of that group puts the field back.
#[test]
fn autoplace_fields_reports_its_group_and_undo_takes_it_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut sheet = empty_sheet();
    let body: LibSymbol = serde_json::from_str(r#"{"id":"lib:r"}"#).unwrap();
    sheet.lib_symbols.insert(body.id.clone(), body);
    let id = Uuid::now_v7();
    sheet.symbols.push(Symbol {
        uuid: id,
        lib_id: "lib:r".into(),
        reference: "R1".into(),
        position: Point::new(50.8, 50.8),
        unit: 1,
        ref_text: Some(field(150.0, 10.0)),
        fields_user_placed: true,
        ..Default::default()
    });
    let mut app = app_in(dir.path(), sheet);
    let document = dir.path().join("main.snxsch");
    let watch = app.watch_run();

    let outcome = run(
        &mut app,
        "autoplace_fields",
        &[
            format!("id={id}"),
            format!("document={}", document.display()),
        ],
    );
    let outcome = super::RequestOutcome::of(app.commands.catalog(), "autoplace_fields", outcome);
    let outcome = app.with_landed_group(outcome, watch, super::RequestSurface::Headless);

    let group = outcome.undo_group().expect("the autoplace has a group");
    assert!(!doc(&app).symbols[0].fields_user_placed);
    let engine = app.document_state.active_engine().expect("engine");
    assert_eq!(engine.next_undo_group(), Some(group));
    undo(&mut app);
    assert!(doc(&app).symbols[0].fields_user_placed, "one undo");
}

/// The keys reach the handlers the operand forms share.
#[test]
fn the_placement_extra_ids_reach_their_messages() {
    let resolve = |id: &str| {
        let command = AppCommandId::new(id).expect("a catalog id");
        core_to_message(&command, &CommandArgs::none())
            .unwrap_or_else(|| panic!("'{id}' does not resolve"))
    };
    let extra = |message: Message| match message {
        Message::Edit(EditMsg::Extras(msg)) => msg,
        other => panic!("not a placement extra: {other:?}"),
    };
    assert!(matches!(
        extra(resolve("autoplace_fields")),
        PlacementExtrasMsg::AutoplaceFieldsRequested
    ));
    assert!(matches!(
        extra(resolve("copy_attributes_or_add_vertex")),
        PlacementExtrasMsg::CopyAttributesRequested { at: None }
    ));
    assert!(matches!(
        extra(resolve("place_design_block")),
        PlacementExtrasMsg::DesignBlockRequested
    ));
    assert!(matches!(
        extra(resolve("import_graphics")),
        PlacementExtrasMsg::ImportGraphicsRequested
    ));
}
