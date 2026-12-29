//! #3076: an Update of every placement also makes the body its project's
//! current one, so a held project file refuses the whole Update before any
//! sheet is written: no sheet changes, the table is as it was, and the
//! reason is said once however many symbols the Update carries. Released,
//! the same Update lands.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol,
};

use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, Signex};
use crate::library::drift::{ClosedRead, SymbolRead, SymbolsRead};
use crate::library::messages::LibraryMessage;

const DIR: &str = "/p3076";
const LIB_IDS: [&str; 2] = ["Lib3076:A", "Lib3076:B"];

/// A one-unit library symbol whose pin is on the unit its part is placed
/// as, so an Update to it is not refused as removing that unit.
fn body(lib_id: &str, description: &str) -> LibSymbol {
    let mut symbol: LibSymbol =
        serde_json::from_value(json!({ "id": lib_id, "description": description }))
            .expect("lib symbol");
    symbol.pins.push(LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "A".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
            inside_mark: None,
        },
    });
    symbol
}

/// A sheet placing one part of each of [`LIB_IDS`] with the old body.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    for (n, lib_id) in LIB_IDS.iter().enumerate() {
        let key = sheet.embed_body(body(lib_id, "old")).expect("embed");
        sheet.symbols.push(Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: (*lib_id).into(),
            body_ref: key,
            reference: format!("U{}", n + 1),
            ..Default::default()
        });
    }
    sheet
}

/// A project named `project` listing `listed`, every one open, its project
/// file held by an extension; and the holder's book.
fn rig(
    project: &str,
    listed: &[&str],
) -> (
    Signex,
    std::sync::Arc<std::sync::Mutex<crate::app::document_lease::tests::LeaseBook>>,
) {
    let (host, book) = holder_host();
    let mut app = app_workspace(DIR, listed).with_extensions(host);
    let project_path = Path::new(DIR).join(project);
    app.document_state.projects[0].path = project_path.clone();
    for name in listed {
        open_with(&mut app.document_state, &Path::new(DIR).join(name), sheet());
    }
    hold(&book, &project_path);
    (app, book)
}

/// Apply's completion for `sheet`: every one of [`LIB_IDS`] read fresh, an
/// Update of every placement.
fn whole_update(app: &Signex, sheet: &Path) -> Message {
    let reads = LIB_IDS
        .iter()
        .map(|lib_id| SymbolRead {
            lib_id: (*lib_id).into(),
            symbol: Ok(body(lib_id, "new")),
            stamps: Vec::new(),
            skipped: Vec::new(),
            part_syncs: Vec::new(),
            held_back: false,
            pictures: Vec::new(),
        })
        .collect();
    let read = SymbolsRead {
        sheet: sheet.to_path_buf(),
        engine_instance: app.document_state.engines[sheet].instance_id(),
        any_unchecked: false,
        scan_failed: false,
        tracks_pending: false,
        problem: None,
        reads,
        only: None,
        closed: ClosedRead::default(),
    };
    Message::Library(LibraryMessage::LibraryUpdateSymbolsRead(Box::new(read)))
}

/// Each open sheet's revision and whether it is unsaved.
fn sheets(app: &Signex) -> Vec<(PathBuf, u64, bool)> {
    let state = &app.document_state;
    let mut sheets: Vec<_> = (state.engines.iter())
        .map(|(path, engine)| {
            let dirty = state.is_document_dirty(path);
            (path.clone(), engine.revision(), dirty)
        })
        .collect();
    sheets.sort();
    sheets
}

fn current_refs(app: &Signex) -> Vec<Option<String>> {
    let table = &app.document_state.projects[0].data.lib_symbols;
    (LIB_IDS.iter())
        .map(|lib_id| table.current_ref(lib_id).map(str::to_owned))
        .collect()
}

fn project_dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

/// The Update refused while held, and landed once released.
fn refused_then_landed(project: &str, listed: &[&str]) {
    let (mut app, book) = rig(project, listed);
    let a = Path::new(DIR).join(listed[0]);
    let before = sheets(&app);
    let _ = crate::diagnostics::init_logging();
    let since = crate::diagnostics::newest_entry_id();

    let _ = app.update(whole_update(&app, &a));
    assert_eq!(sheets(&app), before, "no sheet is written");
    assert_eq!(current_refs(&app), [None, None], "the table is as it was");
    assert!(!project_dirty(&app), "the project stays clean");
    let lines: Vec<String> = crate::diagnostics::entries_since(since)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|message| message.contains(project))
        .collect();
    assert_eq!(lines.len(), 1, "said once for the whole Update: {lines:?}");
    assert!(lines[0].contains(HELD_REASON), "{lines:?}");

    release(&book);
    let _ = app.update(whole_update(&app, &a));
    let after = sheets(&app);
    assert!(
        (after.iter().zip(&before)).all(|(now, then)| now.1 != then.1),
        "released, every sheet is updated: {after:?}"
    );
    assert!(
        current_refs(&app).iter().all(Option::is_some),
        "and the table takes the bodies"
    );
}

#[test]
fn a_held_project_file_refuses_a_project_wide_update_before_any_sheet() {
    refused_then_landed("Upd3076Wide.snxprj", &["a.snxsch", "b.snxsch"]);
}

#[test]
fn a_held_project_file_refuses_a_one_sheet_update_of_every_placement() {
    refused_then_landed("Upd3076One.snxprj", &["a.snxsch"]);
}
