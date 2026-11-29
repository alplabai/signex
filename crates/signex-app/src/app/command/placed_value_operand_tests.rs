//! #3131: a part placed from a row takes the row's Value parameter, else its
//! MPN, else the symbol's comment, on every path that places a row: the
//! agent's `place_component`, `change_component` and a picked row's click.
//! The rows share one symbol, as resistor values of a database library do.

use std::path::PathBuf;

use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::primitive::{SymbolFile, SymbolGraphic, SymbolGraphicKind, SymbolPin};
use signex_library::{
    InternalPn, LibraryAdapter, ManufacturerPart, ParamValue, PrimitiveRef, VALUE_PARAM,
};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::canvas::placement_tests::{click, grid};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;
use crate::library::LibraryMessage;

/// The comment of the symbol every row binds.
const COMMENT: &str = "RES";

/// Each row: internal PN, Value parameter, MPN.
const ROWS: [(&str, Option<&str>, &str); 4] = [
    ("R-10K", Some("10k"), "CRCW080510K0"),
    ("R-4K7", Some("4k7"), "CRCW08054K70"),
    ("R-MPN", None, "MPN-B"),
    ("R-BARE", None, ""),
];

struct Library {
    _dir: tempfile::TempDir,
    snxlib: PathBuf,
    id: Uuid,
}

fn resistor_symbol() -> signex_library::primitive::Symbol {
    let mut symbol = signex_library::primitive::Symbol::empty("RES");
    symbol.designator = "R?".into();
    symbol.comment = COMMENT.into();
    for (number, y) in [("1", 0.0), ("2", 5.08)] {
        let mut pin = SymbolPin::new(number, number);
        pin.position = [0.0, y];
        symbol.pins.push(pin);
    }
    symbol.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Line {
            from: [0.0, 0.0],
            to: [0.0, 5.08],
        },
        stroke_width: 0.1,
        fill: None,
        unfilled: false,
        part_number: 1,
    });
    symbol
}

/// A library on disk whose [`ROWS`] all bind one symbol.
fn library() -> Library {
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
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(&snxlib, manifest, options).expect("init");
    let id = adapter.library_id();
    let symbol = resistor_symbol();
    let symbol_ref = PrimitiveRef::new(id, symbol.uuid);
    let symbols = snxlib.parent().expect("folder").join("symbols");
    std::fs::create_dir_all(&symbols).expect("symbols dir");
    let text = SymbolFile::from_symbol(symbol)
        .to_toml_string()
        .expect("emit");
    std::fs::write(symbols.join("res.snxsym"), text).expect("write symbol");
    for (pn, value, mpn) in ROWS {
        let mut row = crate::library::component_preview::test_row();
        row.internal_pn = InternalPn::new(pn);
        row.primary_mpn = ManufacturerPart::draft("Acme", mpn);
        row.symbol_ref = symbol_ref;
        if let Some(value) = value {
            row.parameters
                .insert(VALUE_PARAM.into(), ParamValue::Text(value.into()));
        }
        adapter
            .insert_row("Resistors", row, "seed")
            .expect("insert row");
    }
    drop(adapter);
    drop(LocalGitAdapter::recover_init(&snxlib).expect("recover_init"));
    Library {
        _dir: dir,
        snxlib,
        id,
    }
}

fn sheet_path() -> PathBuf {
    std::env::temp_dir().join("snx-3131").join("values.snxsch")
}

fn app(lib: &Library) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    add_sheet_with(&mut app, &sheet_path(), SchematicSheet::default());
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
    app
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    app.run_operands_settled(&id, &args).0
}

fn place(app: &mut Signex, lib: &Library, part: &str, at: Point) {
    let operands = [
        format!("library={}", lib.id),
        format!("part={part}"),
        format!("at={},{}", at.x, at.y),
    ];
    let outcome = run(app, "place_component", &operands);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
}

fn symbols(app: &Signex) -> &[signex_types::schematic::Symbol] {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols
}

fn values(app: &Signex) -> Vec<&str> {
    symbols(app).iter().map(|s| s.value.as_str()).collect()
}

fn row_id(app: &Signex, pn: &str) -> Uuid {
    app.library.open_libraries[0]
        .tables
        .values()
        .flatten()
        .find(|row| row.internal_pn.as_str() == pn)
        .expect("row")
        .row_id
}

#[test]
fn the_agent_places_each_row_of_a_shared_symbol_with_its_own_value() {
    let lib = library();
    let mut app = app(&lib);
    let mut x = 8.0;
    for (pn, _, _) in ROWS {
        place(&mut app, &lib, pn, grid(x, 16.0));
        x += 16.0;
    }
    assert_eq!(values(&app), ["10k", "4k7", "MPN-B", COMMENT]);
}

#[test]
fn a_changed_component_takes_the_new_rows_value() {
    let lib = library();
    let mut app = app(&lib);
    place(&mut app, &lib, "R-10K", grid(8.0, 16.0));
    let id = symbols(&app)[0].uuid;
    for (part, want) in [("R-4K7", "4k7"), ("R-MPN", "MPN-B"), ("R-BARE", COMMENT)] {
        let operands = [
            format!("document={}", sheet_path().display()),
            format!("id={id}"),
            format!("library={}", lib.id),
            format!("part={part}"),
        ];
        let outcome = run(&mut app, "change_component", &operands);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(values(&app), [want], "changed to {part}");
    }
}

#[test]
fn a_picked_row_clicks_down_with_its_own_value() {
    let lib = library();
    for (pn, want) in [("R-10K", "10k"), ("R-4K7", "4k7"), ("R-BARE", COMMENT)] {
        let mut app = app(&lib);
        let resolved = crate::library::place::resolve_placement(
            &lib.snxlib,
            "Resistors",
            signex_library::RowId(row_id(&app, pn)),
            &[],
        )
        .expect("resolve");
        let _ = app.update(crate::app::Message::Library(
            LibraryMessage::LibraryComponentResolved {
                target_sheet: sheet_path(),
                arm_epoch: app.interaction_state.placement_epoch,
                library_path: lib.snxlib.clone(),
                result: Ok(Box::new(resolved)),
            },
        ));
        let at = grid(8.0, 16.0);
        click(&mut app, (at.x, at.y));
        assert_eq!(values(&app), [want], "{pn}");
    }
}
