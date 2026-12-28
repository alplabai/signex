//! A write over several sheets lands whole or leaves nothing: a sheet that
//! refuses part-way, or one that cannot be loaded, puts the sheets before it
//! back, and a sheet loaded only for the run is let go again.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use signex_engine::{Command, EngineNotice};
use signex_types::schematic::{NetParameter, SchematicSheet};

use super::{SheetWrite, SheetWriteRefusal};
use crate::app::command::queries::tests::{app_with, path, sheet, uid};
use crate::app::{Signex, UndoGroupKind};
use crate::diagnostics::Capture;

/// The part U3 of the fixture sheet.
const U3: u128 = 7;

/// The sheets of a run, in the order it visits them: `a` open, `b` closed,
/// `c` open and in view.
struct Sheets {
    a: PathBuf,
    b: PathBuf,
    c: PathBuf,
}

fn rig() -> (Signex, Sheets) {
    let _ = crate::diagnostics::init_logging();
    let app = app_with(&[("a.snxsch", 100), ("c.snxsch", 102)]);
    let sheets = Sheets {
        a: path("a.snxsch"),
        b: path("b.snxsch"),
        c: path("c.snxsch"),
    };
    (app, sheets)
}

/// The copy of `b` the caller read.
fn read_of_b(sheets: &Sheets) -> HashMap<PathBuf, SchematicSheet> {
    HashMap::from([(sheets.b.clone(), sheet(101))])
}

fn footprint(name: &str) -> Vec<Command> {
    vec![Command::UpdateSymbolFootprint {
        symbol_id: uid(U3),
        footprint: name.to_string(),
    }]
}

/// Write `edits`, with `loaded` as the copies the caller read.
fn write(
    app: &mut Signex,
    loaded: &HashMap<PathBuf, SchematicSheet>,
    edits: BTreeMap<PathBuf, Vec<Command>>,
) -> Result<usize, SheetWriteRefusal> {
    let write = SheetWrite {
        label: "Test run",
        outcome: "written",
        kind: UndoGroupKind::Parameters,
        loaded,
    };
    app.write_sheets_as_group(&write, edits, |_, commands| commands.clone())
}

fn footprint_on(app: &Signex, path: &Path) -> String {
    let symbols = &app.document_state.engines[path].document().symbols;
    let u3 = symbols.iter().find(|s| s.uuid == uid(U3)).expect("U3");
    u3.footprint.clone()
}

/// `a` was changed and put back, `b` was loaded and let go: nothing is left
/// of the run on either.
fn assert_put_back(app: &Signex, sheets: &Sheets, a_before: u64) {
    let docs = &app.document_state;
    assert_eq!(footprint_on(app, &sheets.a), "SOIC-8", "a was put back");
    let a = &docs.engines[&sheets.a];
    assert_ne!(a.revision(), a_before, "a was changed before the refusal");
    assert!(!a.can_undo() && !a.can_redo(), "no step is left on a");
    assert!(!docs.is_document_dirty(&sheets.a), "a reads saved");
    assert!(
        !docs.engines.contains_key(&sheets.b),
        "b was loaded only for the run"
    );
    assert!(!docs.recovery_check_due.contains(&sheets.b));
    assert!(docs.undo_groups.is_empty(), "no group is recorded");
}

#[test]
fn a_sheet_that_refuses_puts_the_sheets_before_it_back() {
    let (mut app, sheets) = rig();
    let lock = Command::SetSymbolLocked {
        symbol_id: uid(U3),
        locked: true,
    };
    let c = app.document_state.engines.get_mut(&sheets.c).expect("c");
    c.execute(lock).expect("lock U3");
    let before = app.document_state.engines[&sheets.a].revision();
    let edits = [&sheets.a, &sheets.b, &sheets.c].map(|s| (s.clone(), footprint("NEW")));
    let said = Capture::begin();

    let refused = write(&mut app, &read_of_b(&sheets), BTreeMap::from(edits));

    assert_eq!(
        refused,
        Err(SheetWriteRefusal::NotChanged(sheets.c.clone()))
    );
    assert_put_back(&app, &sheets, before);
    assert_eq!(footprint_on(&app, &sheets.c), "SOIC-8");
    let mut lines = said.finish();
    lines.retain(|line| line.message.starts_with("Test run"));
    assert!(
        matches!(&lines[..], [line] if line.message.starts_with("Test run failed on '")),
        "one line says which sheet refused: {lines:?}"
    );
}

#[test]
fn a_sheet_that_cannot_be_loaded_puts_the_sheets_before_it_back() {
    let (mut app, sheets) = rig();
    let gone = path("d.snxsch");
    let before = app.document_state.engines[&sheets.a].revision();
    let edits = [&sheets.a, &sheets.b, &gone].map(|s| (s.clone(), footprint("NEW")));

    let refused = write(&mut app, &read_of_b(&sheets), BTreeMap::from(edits));

    assert_eq!(refused, Err(SheetWriteRefusal::NotLoaded(gone)));
    assert_put_back(&app, &sheets, before);
}

/// What the group records: the sheets that changed, the one loaded for the
/// run as parked, and those with no unsaved edits before it. A closed sheet
/// nothing changed on is let go.
#[test]
fn a_write_that_lands_records_the_loaded_and_the_clean_sheets() {
    let (mut app, sheets) = rig();
    let same = path("d.snxsch");
    app.document_state.mark_document_dirty(&sheets.a);
    let mut loaded = read_of_b(&sheets);
    loaded.insert(same.clone(), sheet(103));
    let edits = BTreeMap::from([
        (sheets.a.clone(), footprint("NEW")),
        (sheets.b.clone(), footprint("NEW")),
        (sheets.c.clone(), footprint("NEW")),
        (same.clone(), footprint("SOIC-8")),
    ]);

    assert_eq!(write(&mut app, &loaded, edits), Ok(3));

    let docs = &app.document_state;
    let recorded: Vec<_> = docs.undo_groups.values().collect();
    let [group] = recorded[..] else {
        panic!("one group: {recorded:?}");
    };
    assert_eq!(group.kind, UndoGroupKind::Parameters);
    let all = [sheets.a.clone(), sheets.b.clone(), sheets.c.clone()];
    assert_eq!(group.live, all);
    assert_eq!(group.parked, std::slice::from_ref(&sheets.b));
    assert_eq!(group.clean_before, [sheets.b.clone(), sheets.c.clone()]);
    assert!(all.iter().all(|sheet| docs.is_document_dirty(sheet)));
    assert!(!docs.engines.contains_key(&same), "d did not change");
}

/// What the engine says of the write is not said by the run: it waits for
/// the sheet's next edit, as it always did.
#[test]
fn a_write_leaves_the_engines_notices_for_the_sheets_next_edit() {
    let (mut app, sheets) = rig();
    let mut document = app.document_state.engines[&sheets.a].document().clone();
    let row = |value: &str| NetParameter {
        name: "Voltage".into(),
        value: value.into(),
    };
    document
        .net_parameters
        .insert("VCC".into(), vec![row("3.3"), row("12")]);
    let replace = Command::ReplaceDocument {
        document: Box::new(document),
    };
    let edits = BTreeMap::from([(sheets.a.clone(), vec![replace])]);
    let said = Capture::begin();

    assert_eq!(write(&mut app, &HashMap::new(), edits), Ok(1));

    let lines = said.finish();
    assert!(
        !lines.iter().any(|line| line.message.contains("Voltage")),
        "Messages says nothing of it: {lines:?}"
    );
    let a = app.document_state.engines.get_mut(&sheets.a).expect("a");
    assert!(
        matches!(
            a.take_notices()[..],
            [EngineNotice::NetParameterDropped { .. }]
        ),
        "the dropped row waits on the sheet"
    );
}
