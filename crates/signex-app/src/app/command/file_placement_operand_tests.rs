//! The commands that place the content of a file (#1667, #1283, #1116), from
//! operands: how the parts of a block are numbered, what Messages says of it,
//! which folder a snippet comes from, and a relink over an open and a closed
//! sheet.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::paste_designators::PasteDesignators;
use signex_types::reuse::ReuseKind;
use signex_types::schematic::{
    ChildSheet, FillType, LibSymbol, Point, SchDrawing, SchImage, SchematicSheet, Symbol, Wire,
};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::PasteCounters;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::{OwnLines, TestScope};

const SHEET: &str = "main.snxsch";
const AT: &str = "at=50.8,50.8";

fn empty_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    }
}

/// `unit` of the part `reference`, drawn with the body `version` of its
/// library symbol.
fn sheet_with_part(reference: &str, unit: u32, version: &str) -> SchematicSheet {
    let mut body: LibSymbol = serde_json::from_str(r#"{"id":"lib:dual"}"#).expect("a body");
    body.description = version.to_string();
    let mut sheet = empty_sheet();
    let body_ref = sheet.embed_body(body).expect("one body");
    sheet.symbols.push(Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "lib:dual".into(),
        body_ref,
        reference: reference.into(),
        unit,
        position: Point::new(25.4, 25.4),
        ..Default::default()
    });
    sheet
}

/// A wire 2.54 mm long and a sheet symbol, which a block leaves out.
fn wire_and_sheet_symbol() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 0.0),
        end: Point::new(2.54, 0.0),
        ..Default::default()
    });
    sheet.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "Power".into(),
        filename: "power.snxsch".into(),
        position: Point::new(50.8, 50.8),
        size: (25.4, 25.4),
        stroke_width: 0.15,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    sheet
}

fn write_sheet(file: &Path, sheet: SchematicSheet) {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("the sheet encodes");
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(file, text).expect("the sheet is written");
}

/// The project in `dir` with `sheet` open in it as its first sheet.
fn app_in(dir: &Path, listed: &[&str], sheet: SchematicSheet) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), listed);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    let path = dir.join(SHEET);
    add_sheet_with(&mut app, &path, sheet);
    (app, path)
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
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

/// `block` as the snippet `ldo` of the project in `dir`, and the two calls
/// that place it.
fn block_in(dir: &Path, block: SchematicSheet) -> [(&'static str, String); 2] {
    let file = ReuseKind::Snippet.entry_path(dir, "ldo");
    write_sheet(&file, block);
    [
        ("place_design_block", format!("path={}", file.display())),
        ("place_snippet", "name=ldo".to_string()),
    ]
}

/// The parts of a block are numbered as a paste onto the sheet is: by the
/// preference, by the rule the window's last Smart Paste was given, and by
/// the numbers on the project's sheets now, not those an earlier paste of the
/// window read (#4445).
#[test]
fn the_parts_of_a_block_are_numbered_as_a_paste_is() {
    use PasteDesignators::{Keep, KeepIfFree, NextFree, Reset};
    for (saved, chosen, read_for, expected) in [
        (KeepIfFree, None, None, "R2"),
        (Keep, None, None, "R1"),
        (Reset, None, None, "R?"),
        (KeepIfFree, Some(Keep), None, "R1"),
        (Keep, Some(KeepIfFree), None, "R2"),
        (NextFree, None, Some(SHEET), "R2"),
        (NextFree, None, Some("other.snxsch"), "R2"),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        for (id, from) in block_in(dir.path(), sheet_with_part("R1", 1, "a")) {
            let (mut app, sheet) = app_in(dir.path(), &[SHEET], sheet_with_part("R1", 1, "a"));
            app.document_state.settings.paste_designators = saved;
            app.interaction_state.paste_designators_override = chosen;
            app.interaction_state.paste_counters = read_for.map(|file| {
                Box::new(PasteCounters {
                    target: dir.path().join(file),
                    counters: HashMap::from([("R".to_string(), 7)]),
                    used: HashSet::from(["R7".to_string()]),
                    ..PasteCounters::default()
                })
            });
            let there = app.document_state.engines[&sheet].document().symbols[0].uuid;

            let answer = answered(run(&mut app, id, &[&from, AT]));

            assert_eq!(answer["placed"], 1, "{id} {saved:?} {chosen:?}");
            let symbols = &app.document_state.engines[&sheet].document().symbols;
            let new: Vec<&str> = (symbols.iter())
                .filter(|symbol| symbol.uuid != there)
                .map(|symbol| symbol.reference.as_str())
                .collect();
            assert_eq!(new, [expected], "{id} {saved:?} {chosen:?} {read_for:?}");
        }
    }
}

/// The sheet symbols a block leaves out are counted in the answer and said
/// once; the centre of what it does carry is held on the grid in view
/// (2.54 mm here, where the sheet's own is 1.27 mm).
#[test]
fn a_block_says_which_sheet_symbols_it_left_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = ReuseKind::Snippet.entry_path(dir.path(), "ldo");
    for (id, from) in block_in(dir.path(), wire_and_sheet_symbol()) {
        let (mut app, sheet) = app_in(dir.path(), &[SHEET], empty_sheet());
        let caught = OwnLines::begin();

        let answer = answered(run(&mut app, id, &[&from, AT]));

        assert_eq!(answer["placed"], 1, "{id}");
        assert_eq!(answer["skipped_sheet_symbols"], 1, "{id}");
        // Messages cuts a line at 160 bytes, which a long temp path reaches.
        let line = "Place design block: 1 sheet symbol(s) in ";
        assert_eq!(caught.count(line), 1, "{id}: {:?}", caught.messages());
        let named = file.display().to_string();
        let start: String = named.chars().take(40).collect();
        assert!(caught.said(&format!("{line}{start}")), "{id}: {named}");
        let sheet = app.document_state.engines[&sheet].document();
        assert!(sheet.child_sheets.is_empty(), "{id}");
        // The centre of the wire, 1.27, is held at 2.54.
        assert!((sheet.wires[0].start.x - 48.26).abs() < 1e-9, "{id}");
    }
}

/// A unit that joins a part drawn with another version of its library symbol
/// is warned about once the block is on the sheet.
#[test]
fn a_block_whose_unit_has_another_version_of_its_part_is_warned_about() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (id, from) in block_in(dir.path(), sheet_with_part("U1", 2, "new")) {
        for (version, warnings) in [("old", 1), ("new", 0)] {
            let (mut app, _) = app_in(dir.path(), &[SHEET], sheet_with_part("U1", 1, version));
            app.document_state.settings.paste_designators = PasteDesignators::Keep;
            let caught = OwnLines::begin();

            answered(run(&mut app, id, &[&from, AT]));

            let said = (caught.messages().iter())
                .filter(|line| line.starts_with("U1 on "))
                .count();
            assert_eq!(said, warnings, "{id} {version}: {:?}", caught.messages());
        }
    }
}

/// A snippet comes from the project of the sheet, or from the user's library
/// when the call says so; the answer names the folder's own file.
#[test]
fn a_snippet_is_placed_from_the_folder_its_scope_names() {
    let scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let library = scope.config_root().join("library");
    let in_library = ReuseKind::Snippet.entry_path(&library, "ldo");
    let in_project = ReuseKind::Snippet.entry_path(dir.path(), "ldo");
    write_sheet(&in_library, sheet_with_part("R1", 1, "a"));
    write_sheet(&in_project, wire_and_sheet_symbol());
    for (operand, token, file, parts) in [
        ("scope=library", "library", &in_library, 1),
        ("scope=project", "project", &in_project, 0),
    ] {
        let (mut app, sheet) = app_in(dir.path(), &[SHEET], empty_sheet());

        let answer = answered(run(&mut app, "place_snippet", &["name=ldo", operand, AT]));

        assert_eq!(
            answer,
            json!({
                "name": "ldo",
                "scope": token,
                "file": file,
                "placed": 1,
                "skipped_sheet_symbols": 1 - parts,
            })
        );
        let sheet = app.document_state.engines[&sheet].document();
        assert_eq!(sheet.symbols.len(), parts, "{token}");
    }
}

/// Without a project the project scope has no folder, and an unknown name is
/// refused by the scope it was looked up in.
#[test]
fn a_snippet_that_is_not_there_is_refused_by_its_scope() {
    let _scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _) = app_in(dir.path(), &[SHEET], empty_sheet());
    for (operand, words) in [
        ("scope=project", "the project has no snippet named gone"),
        ("scope=library", "the library has no snippet named gone"),
        (
            "scope=team",
            "`scope` is `project` or `library`, not `team`",
        ),
    ] {
        let reason = refusal(run(&mut app, "place_snippet", &["name=gone", operand, AT]));
        assert_eq!(reason, words);
    }

    let (mut loose, _task) = Signex::new();
    loose.ui_state.snap_enabled = true;
    loose.ui_state.grid_size_mm = 2.54;
    add_sheet_with(&mut loose, &dir.path().join("loose.snxsch"), empty_sheet());
    let reason = refusal(run(&mut loose, "place_snippet", &["name=ldo", AT]));
    assert_eq!(
        reason,
        "no project is open; keep it in the `library` scope instead"
    );
}

/// What each operand of Place Graphic is refused for, in this order: the
/// point, the width, then the file.
#[test]
fn a_picture_is_refused_by_its_point_then_its_width_then_its_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let notes = dir.path().join("notes.png");
    std::fs::write(&notes, b"hello").expect("written");
    let path = format!("path={}", notes.display());
    let (mut app, sheet) = app_in(dir.path(), &[SHEET], empty_sheet());
    for (operands, words) in [
        (["at=50.9,50.8", "width=wide"], "not where a click lands"),
        (
            [AT, "width=wide"],
            "`width` must be a length in mm, got `wide`",
        ),
        ([AT, "width=0"], "`width` must be above zero, got `0`"),
        (
            [AT, "width=10"],
            "the file is not a PNG, JPEG, GIF or SVG image",
        ),
    ] {
        let reason = refusal(run(
            &mut app,
            "place_graphic",
            &[&path, operands[0], operands[1]],
        ));
        assert!(reason.contains(words), "{operands:?}: {reason}");
    }
    assert!(
        app.document_state.engines[&sheet]
            .document()
            .drawings
            .is_empty()
    );
    assert!(app.document_state.image_copies.is_empty());
}

const OLD: &str = "assets/images/old.png";

fn sheet_with_image(id: u128) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.drawings.push(SchDrawing::Image(SchImage::new(
        Uuid::from_u128(id),
        Point::new(25.4, 25.4),
        (20.0, 10.0),
        OLD.into(),
        "aa".into(),
    )));
    sheet
}

/// The files the images of the open sheet at `path` name.
fn image_files(app: &Signex, path: &Path) -> Vec<String> {
    (app.document_state.engines[path].document().drawings.iter())
        .filter_map(|drawing| match drawing {
            SchDrawing::Image(image) => Some(image.file.clone()),
            _ => None,
        })
        .collect()
}

/// Relink by file reaches the project's closed sheet too: both change as one
/// undo step, the closed one is left unsaved, and its file is not written.
/// By `id` only the sheet named changes.
#[test]
fn a_relink_changes_the_open_and_the_closed_sheet_as_one_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("tempdir");
    let picture = outside.path().join("new.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="4" height="2"/></svg>"#;
    std::fs::write(&picture, svg).expect("written");
    let closed = dir.path().join("closed.snxsch");
    write_sheet(&closed, sheet_with_image(2));
    let on_disk = std::fs::read(&closed).expect("the closed sheet");
    let (mut app, open) = app_in(dir.path(), &[SHEET, "closed.snxsch"], sheet_with_image(1));
    let path = format!("path={}", picture.display());

    let by_id = format!("id={}", Uuid::from_u128(1));
    let answer = answered(run(&mut app, "relink_image", &[&path, &by_id]));
    assert_eq!(answer["sheets"], json!([open]));
    assert!(!app.document_state.engines.contains_key(&closed));
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(image_files(&app, &open), [OLD]);

    let by_file = format!("file={OLD}");
    let answer = answered(run(&mut app, "relink_image", &[&path, &by_file]));

    let new = "assets/images/new.svg";
    assert_eq!(answer["relinked"], 2);
    assert_eq!(answer["sheets"], json!([closed, open]));
    assert_eq!(answer["copied_on_save"], true);
    assert_eq!(image_files(&app, &open), [new]);
    assert_eq!(image_files(&app, &closed), [new]);
    assert!(app.document_state.is_document_dirty(&closed));
    assert_eq!(std::fs::read(&closed).expect("still there"), on_disk);
    assert_eq!(app.document_state.image_copies.len(), 1);

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(image_files(&app, &open), [OLD], "one undo step");
    // The closed sheet is as its file again, so the step holds it no longer.
    let docs = &app.document_state;
    assert!(!docs.engines.contains_key(&closed), "one undo step");
    assert!(!docs.is_document_dirty(&closed), "one undo step");
    assert_eq!(std::fs::read(&closed).expect("still there"), on_disk);
}
