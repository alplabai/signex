//! #2199 PR C — `place_component` from operands: a library row placed at a
//! point through the click's commit, the unit and designator rules, the
//! connection rule and the refusals.

use std::path::PathBuf;

use signex_i18n::RenderTranslatable;

use serde_json::{Value, json};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig, WorkflowMode};
use signex_library::primitive::{
    Symbol as LibrarySymbol, SymbolFile, SymbolGraphic, SymbolGraphicKind, SymbolPin,
};
use signex_library::{InternalPn, LibraryAdapter, ManufacturerPart, PrimitiveRef};
use signex_types::schematic::{Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::canvas::placement_tests::{click, grid, sheet_shape};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;
use crate::library::LibraryMessage;

/// A library on disk with one two-unit symbol (`U?`; pin 1 on unit 1, pin 2
/// on unit 2, pin 3 shared) and two rows bound to it that share the
/// manufacturer part number `TWO-1`.
pub(in crate::app) struct Library {
    _dir: tempfile::TempDir,
    pub(in crate::app) snxlib: PathBuf,
    pub(in crate::app) id: Uuid,
    row: Uuid,
    /// The symbol both rows bind, as written to `symbol_file`.
    pub(super) symbol: LibrarySymbol,
    pub(super) symbol_file: PathBuf,
}

fn two_unit_symbol() -> LibrarySymbol {
    let mut symbol = LibrarySymbol::empty("TWO");
    symbol.designator = "U?".into();
    symbol.part_count = 2;
    for (number, part, y) in [("1", 1u8, 0.0), ("2", 2, 5.08), ("3", 0, 10.16)] {
        let mut pin = SymbolPin::new(number, format!("P{number}"));
        pin.position = [0.0, y];
        pin.part_number = part;
        symbol.pins.push(pin);
    }
    for part in [1u8, 2] {
        symbol.graphics.push(SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Line {
                from: [0.0, 0.0],
                to: [-2.54, 0.0],
            },
            stroke_width: 0.1,
            fill: None,
            part_number: part,
            unfilled: false,
        });
    }
    symbol
}

pub(in crate::app) fn library() -> Library {
    build(WorkflowConfig::default(), None)
}

/// [`library`] running the Team workflow, its rows at version 1.2.3, so a
/// part placed from it and stamped older is offered in Library Updates.
pub(super) fn team_library() -> Library {
    let workflow = WorkflowConfig {
        mode: WorkflowMode::Team,
        ..WorkflowConfig::default()
    };
    build(workflow, Some("1.2.3"))
}

/// The library of [`library`] under `workflow`; `version` overrides the
/// rows' version.
fn build(workflow: WorkflowConfig, version: Option<&str>) -> Library {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("tempdir");
    let snxlib = dir.path().join("lib").join("lib.snxlib");
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow,
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(&snxlib, manifest, options).expect("init");
    let id = adapter.library_id();
    let symbol = two_unit_symbol();
    let symbol_ref = PrimitiveRef::new(id, symbol.uuid);
    let symbols = snxlib.parent().expect("folder").join("symbols");
    std::fs::create_dir_all(&symbols).expect("symbols dir");
    let symbol_file = symbols.join("two.snxsym");
    let text = SymbolFile::from_symbol(symbol.clone())
        .to_toml_string()
        .expect("emit");
    std::fs::write(&symbol_file, text).expect("write symbol");
    let mut rows = Vec::new();
    for pn in ["SNX-TWO", "SNX-TWO-B"] {
        let mut row = crate::library::component_preview::test_row();
        row.internal_pn = InternalPn::new(pn);
        row.primary_mpn = ManufacturerPart::draft("Acme", "TWO-1");
        row.symbol_ref = symbol_ref;
        if let Some(version) = version {
            row.version = version.into();
        }
        rows.push(row.row_id);
        adapter.insert_row("ICs", row, "seed").expect("insert row");
    }
    drop(adapter);
    drop(LocalGitAdapter::recover_init(&snxlib).expect("recover_init"));
    Library {
        _dir: dir,
        snxlib,
        id,
        row: rows[0],
        symbol,
        symbol_file,
    }
}

fn sheet_path() -> PathBuf {
    std::env::temp_dir().join("snx-2199c").join("parts.snxsch")
}

/// A grid-snapping app with `sheet` active and the library mounted.
fn app_on(lib: &Library, sheet: SchematicSheet) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    add_sheet_with(&mut app, &sheet_path(), sheet);
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
    app
}

pub(super) fn app(lib: &Library) -> Signex {
    app_on(lib, SchematicSheet::default())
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

/// `place_component` of `lib`'s first row at `at`, plus `extra`.
pub(in crate::app) fn place(
    app: &mut Signex,
    lib: &Library,
    at: Point,
    extra: &[&str],
) -> CommandOutcome {
    let mut operands = vec![
        format!("library={}", lib.id),
        "part=SNX-TWO".to_string(),
        format!("at={}", pt(at)),
    ];
    operands.extend(extra.iter().map(|s| (*s).to_string()));
    run(app, "place_component", &operands)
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

fn symbols(app: &Signex) -> &[signex_types::schematic::Symbol] {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols
}

#[test]
fn place_component_makes_the_document_a_pick_and_click_makes() {
    let lib = library();
    let at = grid(8.0, 16.0);

    let mut clicked = app(&lib);
    let resolved = crate::library::place::resolve_placement(
        &lib.snxlib,
        "ICs",
        signex_library::RowId(lib.row),
        &[],
    )
    .expect("resolve");
    let _ = clicked.update(crate::app::Message::Library(
        LibraryMessage::LibraryComponentResolved {
            target_sheet: sheet_path(),
            arm_epoch: clicked.interaction_state.placement_epoch,
            library_path: lib.snxlib.clone(),
            result: Ok(Box::new(resolved)),
        },
    ));
    click(&mut clicked, (at.x, at.y));

    let mut by_operands = app(&lib);
    let empty = sheet_shape(&by_operands);
    let answer = answered(place(&mut by_operands, &lib, at, &[]));
    assert_ne!(sheet_shape(&by_operands), empty);
    assert_eq!(sheet_shape(&by_operands), sheet_shape(&clicked));
    assert_eq!(answer["designator"], "U1");
    assert_eq!(answer["unit"], 1);
    // The tool and the cursor are left alone.
    assert!(by_operands.interaction_state.placement.is_none());
    assert_eq!(
        by_operands.interaction_state.current_tool,
        crate::app::Tool::Select
    );
}

/// The sheet in view has a `U1` where the part goes: the designator, the
/// place and the answer are those of the named sheet.
#[test]
fn a_part_on_a_named_sheet_is_numbered_and_answered_from_that_sheet() {
    let lib = library();
    let at = grid(8.0, 16.0);
    let mut app = app(&lib);
    let front = std::env::temp_dir().join("snx-2199c-front");
    let front = front.join("front.snxsch");
    add_sheet_with(&mut app, &front, SchematicSheet::default());
    let in_view = answered(place(&mut app, &lib, at, &[]));
    assert_eq!(in_view["designator"], "U1");

    let document = format!("document={}", sheet_path().display());
    let answer = answered(place(&mut app, &lib, at, &[&document]));

    assert_eq!(answer["designator"], "U1", "not counted with the other");
    assert_eq!(answer["at"], json!([at.x, at.y]));
    let named = app.document_state.engines[&sheet_path()].document();
    assert_eq!(named.symbols.len(), 1);
    assert_eq!(symbols(&app).len(), 1, "the sheet in view");
}

#[test]
fn the_answer_lists_the_placed_units_pin_tips() {
    let lib = library();
    let at = grid(8.0, 16.0);
    let mut app = app(&lib);
    let answer = answered(place(&mut app, &lib, at, &[]));
    assert_eq!(answer["at"], json!([at.x, at.y]));
    assert_eq!(answer["lib_id"], symbols(&app)[0].lib_id);
    let pins = answer["pins"].as_array().expect("pins");
    let numbers: Vec<&str> = pins.iter().filter_map(|p| p["number"].as_str()).collect();
    // Unit 1 shows its own pin and the shared one, never unit 2's.
    assert_eq!(numbers, ["1", "3"]);
    // Pin 1's connection point is the symbol's origin.
    assert_eq!(pins[0]["at"], json!([at.x, at.y]));
    assert_eq!(pins[0]["name"], "P1");
}

#[test]
fn designator_value_rotation_and_mirror_come_from_the_operands() {
    let lib = library();
    let mut app = app(&lib);
    let extra = ["designator=U7", "value=Custom", "rotation=90", "mirror=x"];
    let answer = answered(place(&mut app, &lib, grid(8.0, 16.0), &extra));
    assert_eq!(answer["designator"], "U7");
    let symbol = &symbols(&app)[0];
    assert_eq!(
        (
            symbol.reference.as_str(),
            symbol.value.as_str(),
            symbol.rotation
        ),
        ("U7", "Custom", 90.0)
    );
    assert!(symbol.mirror_x && !symbol.mirror_y);
    // Without a designator the next free one is used, as a click numbers.
    let next = answered(place(&mut app, &lib, grid(40.0, 16.0), &[]));
    assert_eq!(next["designator"], "U8");
}

#[test]
fn unit_two_of_a_placed_part_shares_its_designator_once() {
    let lib = library();
    let mut app = app(&lib);
    answered(place(&mut app, &lib, grid(8.0, 16.0), &[]));
    let second = answered(place(
        &mut app,
        &lib,
        grid(40.0, 16.0),
        &["unit=2", "designator=U1"],
    ));
    assert_eq!(
        (second["designator"].clone(), second["unit"].clone()),
        (json!("U1"), json!(2))
    );
    let numbers: Vec<&str> = second["pins"]
        .as_array()
        .expect("pins")
        .iter()
        .filter_map(|p| p["number"].as_str())
        .collect();
    assert_eq!(numbers, ["2", "3"]);
    // Both units are one part: `U1.2` names unit 2's pin.
    let again = place(
        &mut app,
        &lib,
        grid(70.0, 16.0),
        &["unit=2", "designator=U1"],
    );
    assert!(refusal(again).contains("unit 2 of `U1` is already placed"));
    let out_of_range = place(&mut app, &lib, grid(70.0, 16.0), &["unit=3"]);
    assert!(refusal(out_of_range).contains("1 to 2"), "unit 3");
    // Another part's designator is not taken over.
    let other = run(
        &mut app,
        "place_component",
        &[
            format!("library={}", lib.id),
            "part=SNX-TWO-B".into(),
            format!("at={}", pt(grid(70.0, 16.0))),
            "unit=2".into(),
            "designator=U1".into(),
        ],
    );
    assert!(refusal(other).contains("is another part"));
    assert_eq!(symbols(&app).len(), 2);
}

#[test]
fn an_unknown_library_or_part_and_an_ambiguous_part_number_are_refused() {
    let lib = library();
    let mut app = app(&lib);
    let at = format!("at={}", pt(grid(8.0, 16.0)));
    let cases = [
        (
            format!("library={}", Uuid::now_v7()),
            "part=SNX-TWO",
            "is not open",
        ),
        (
            format!("library={}", lib.id),
            "part=NOPE",
            "has no part `NOPE`",
        ),
        (
            format!("library={}", lib.id),
            "part=TWO-1",
            "matches 2 rows",
        ),
    ];
    for (library, part, needle) in cases {
        let outcome = run(
            &mut app,
            "place_component",
            &[library, part.to_string(), at.clone()],
        );
        let reason = refusal(outcome);
        assert!(reason.contains(needle), "{part}: {reason}");
    }
    // A row id and the library's path name them too.
    let by_row = run(
        &mut app,
        "place_component",
        &[
            format!("library={}", lib.snxlib.display()),
            format!("part={}", lib.row),
            at,
        ],
    );
    assert_eq!(answered(by_row)["designator"], "U1");
}

#[test]
fn a_library_that_is_not_mounted_is_refused() {
    let lib = library();
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &sheet_path(), SchematicSheet::default());
    let outcome = place(&mut app, &lib, Point::new(0.0, 0.0), &[]);
    assert!(refusal(outcome).contains("is not open"));
}

#[test]
fn an_off_grid_point_or_a_pin_reference_for_at_is_refused() {
    let lib = library();
    let mut app = app(&lib);
    let off = place(&mut app, &lib, Point::new(1.0, 1.0), &[]);
    assert!(refusal(off).contains("is not where a click lands"));
    answered(place(&mut app, &lib, grid(8.0, 16.0), &[]));
    let by_pin = run(
        &mut app,
        "place_component",
        &[
            format!("library={}", lib.id),
            "part=SNX-TWO".into(),
            "at=U1.1".into(),
        ],
    );
    assert!(refusal(by_pin).contains("not a pin reference"));
    assert_eq!(symbols(&app).len(), 1);
}

/// The sheet in view has another grid than the named one: a point is judged
/// on the grid of the sheet the part goes to.
#[test]
fn the_point_of_a_part_is_judged_on_the_grid_of_the_named_sheet() {
    let lib = library();
    let on_grid = |grid_mm: f64| SchematicSheet {
        grid_mm,
        ..Default::default()
    };
    let mut app = app_on(&lib, on_grid(0.5));
    let front = std::env::temp_dir().join("snx-2326-front");
    add_sheet_with(&mut app, &front.join("front.snxsch"), on_grid(1.27));
    let document = format!("document={}", sheet_path().display());
    // 50.5 is on the 0.5 mm grid only, 50.8 on the 1.27 mm one only.
    let (named, in_view) = (Point::new(50.5, 50.5), Point::new(50.8, 50.8));

    let off = refusal(place(&mut app, &lib, in_view, &[&document]));
    assert!(off.contains("the 0.5 mm grid"), "{off}");
    let off = refusal(place(&mut app, &lib, named, &[]));
    assert!(off.contains("the 1.27 mm grid"), "{off}");
    let placed = answered(place(&mut app, &lib, named, &[&document]));

    assert_eq!(placed["at"], json!([50.5, 50.5]));
    assert!(symbols(&app).is_empty(), "the sheet in view");
}

#[test]
fn a_pin_tip_landing_on_a_wire_end_is_refused_with_no_escape() {
    let lib = library();
    let at = grid(8.0, 16.0);
    // Pin 1's connection point is the symbol's origin.
    let tip = at;
    let sheet = SchematicSheet {
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: tip,
            end: Point::new(tip.x + 10.16, tip.y),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut app = app_on(&lib, sheet);
    let reason = refusal(place(&mut app, &lib, at, &[]));
    assert!(reason.contains("would land on another wire"), "{reason}");
    assert!(symbols(&app).is_empty());
}

#[test]
fn one_undo_removes_a_part_placed_from_operands() {
    let lib = library();
    let mut app = app(&lib);
    let empty = sheet_shape(&app);
    answered(place(&mut app, &lib, grid(8.0, 16.0), &[]));
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
    assert_eq!(sheet_shape(&app), empty);
}

#[test]
fn a_part_and_a_wire_to_its_pin_are_one_edit_list() {
    let lib = library();
    let mut app = app(&lib);
    let path = sheet_path();
    let revision = app.document_state.engines[&path].revision();
    let at = grid(8.0, 16.0);
    let edits = json!([
        {"id": "place_component", "args": {"library": lib.id.to_string(), "part": "SNX-TWO", "at": pt(at)}},
        {"id": "place_wire", "args": {"start": "U1.1", "end": pt(grid(16.0, 16.0)), "allow_open": true}},
    ]);
    let outcome = run(
        &mut app,
        "apply_edits",
        &[
            format!("document={}", path.display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    );
    let answer = answered(outcome);
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(answer["results"][0]["designator"], "U1");
    let sheet = app.document_state.engines[&path].document();
    assert_eq!((sheet.symbols.len(), sheet.wires.len()), (1, 1));
    assert_eq!(sheet.wires[0].start, at, "the wire starts on U1.1");
}

/// A project whose open top sheet places the closed `child.snxsch`, which
/// holds unit 1 of `U1` (row `SNX-TWO` of `lib`).
fn project_with_u1_on_a_closed_sheet(lib: &Library, dir: &std::path::Path) -> Signex {
    let child = SchematicSheet {
        uuid: Uuid::now_v7(),
        symbols: vec![signex_types::schematic::Symbol {
            uuid: Uuid::now_v7(),
            lib_id: "two".into(),
            reference: "U1".into(),
            unit: 1,
            library_id: Some(lib.id),
            row_id: Some(lib.row),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    };
    let symbol = signex_engine::child_sheet_from_corners(
        Point::new(100.0, 100.0),
        Point::new(120.0, 120.0),
        "child",
        &mut signex_types::object_id::UuidV7Ids,
    )
    .expect("big enough");
    let top = SchematicSheet {
        uuid: Uuid::now_v7(),
        child_sheets: vec![symbol],
        ..Default::default()
    };
    for (name, sheet) in [("top.snxsch", top), ("child.snxsch", child)] {
        signex_engine::Engine::new_with_path(sheet, Some(dir.join(name)))
            .expect("engine")
            .save()
            .expect("write sheet");
    }
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.to_string_lossy(),
        &["top.snxsch"],
    );
    app.ui_state.snap_enabled = false;
    app.open_or_focus_sheet_path(dir.join("top.snxsch"));
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
    app
}

#[test]
fn a_unit_placed_on_a_closed_sheet_is_not_placed_again() {
    let lib = library();
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_u1_on_a_closed_sheet(&lib, dir.path());
    let again = place(&mut app, &lib, Point::new(50.8, 50.8), &["designator=U1"]);
    assert!(refusal(again).contains("unit 1 of `U1` is already placed"));
    let second = place(
        &mut app,
        &lib,
        Point::new(50.8, 50.8),
        &["designator=U1", "unit=2"],
    );
    assert_eq!(answered(second)["designator"], "U1");
    // Numbered past the closed sheet's U1.
    let next = answered(place(&mut app, &lib, Point::new(101.6, 50.8), &[]));
    assert_eq!(next["designator"], "U2");
}

#[test]
fn a_library_named_by_a_relative_or_dotted_path_is_found() {
    let lib = library();
    let (mut app, _task) = Signex::new();
    // A loose sheet beside the library's folder: a relative path is read
    // from the sheet's folder.
    let base = lib
        .snxlib
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap();
    add_sheet_with(
        &mut app,
        &base.join("loose.snxsch"),
        SchematicSheet::default(),
    );
    app.ui_state.snap_enabled = false;
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
    for named in [
        "lib/lib.snxlib".to_string(),
        "lib".to_string(),
        format!("{}/../lib/lib.snxlib", base.join("lib").display()),
    ] {
        let found = app
            .open_library_named(&named, &CommandArgs::none())
            .map(|l| l.library_id);
        assert_eq!(found, Ok(lib.id), "{named}");
    }
    assert!(
        app.open_library_named("other/lib.snxlib", &CommandArgs::none())
            .is_err()
    );
}

/// #1416: in a project on EN IEC 81346-2 full class codes, `designator=-U7`,
/// the designator as it is shown, places the part as the stored `U7`.
#[test]
fn a_designator_given_with_the_sign_is_stored_without_it() {
    use crate::app::handlers::menu::export::tests::app_workspace;
    use signex_types::designator::DesignatorStandard;
    let lib = library();
    let mut app = app(&lib);
    let sheet = sheet_path();
    let dir = sheet
        .parent()
        .expect("a folder")
        .to_string_lossy()
        .to_string();
    let mut project = app_workspace(&dir, &["parts.snxsch"])
        .document_state
        .projects
        .remove(0);
    project.id = app.document_state.mint_project_id();
    project
        .data
        .set_designator_standard(Some(DesignatorStandard::Iec81346_2Full));
    app.document_state.projects.push(project);

    let answer = answered(place(&mut app, &lib, grid(8.0, 16.0), &["designator=-U7"]));
    assert_eq!(answer["designator"], "U7");
    assert_eq!(symbols(&app)[0].reference, "U7");
}

/// `lib`'s symbol given a body text in `family`, written to its file.
fn with_body_text_in(lib: &mut Library, family: &str) {
    lib.symbol.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Text {
            position: [1.27, 1.27],
            content: "VREF".into(),
            size: 1.27,
            font_family: Some(family.to_string()),
        },
        stroke_width: 0.1,
        fill: None,
        part_number: 0,
        unfilled: false,
    });
    let text = SymbolFile::from_symbol(lib.symbol.clone())
        .to_toml_string()
        .expect("emit");
    std::fs::write(&lib.symbol_file, text).expect("write symbol");
}

/// #4435: a part placed by `place_component` whose body text names a font
/// this machine lacks raises the missing-font notice when it lands.
#[test]
fn a_part_placed_by_command_with_a_body_text_in_a_missing_font_is_said() {
    const GHOST: &str = "Ghost Sans 4435 Command";
    crate::fonts::catalog::install(
        crate::fonts::catalog::FontCatalog::from_families::<_, &str>([]),
    );
    let mut lib = library();
    with_body_text_in(&mut lib, GHOST);
    let mut app = app(&lib);
    let mark = crate::diagnostics::newest_entry_id();

    answered(place(&mut app, &lib, grid(8.0, 16.0), &[]));

    let said = (crate::diagnostics::entries_since(mark).entries.into_iter())
        .filter(|entry| entry.message.contains(GHOST))
        .count();
    assert_eq!(said, 1);
}
