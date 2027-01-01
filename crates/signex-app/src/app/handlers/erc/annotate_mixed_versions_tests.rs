//! #2209: Annotate and placement warn when units of one part end up on
//! different versions of their library symbol, once and only for the part
//! they touched.

use super::annotate_tests::{project, unit};
use crate::app::Signex;
use crate::test_scope::OwnLines;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const V1: &str = "Amplifier:LM358#00000001";
const V2: &str = "Amplifier:LM358#00000002";

fn on(mut sym: signex_types::schematic::Symbol, body: &str) -> signex_types::schematic::Symbol {
    sym.body_ref = body.to_owned();
    sym
}

/// Warnings `caught` holds that name `dir` (a unique temp directory) and
/// `reference`. `warn_mixed_version_parts` logs them on this thread.
fn warnings(caught: &OwnLines, dir: &std::path::Path, reference: &str) -> usize {
    let dir = dir.to_string_lossy().to_string();
    (caught.lines().iter())
        .filter(|e| e.message.contains(&dir) && e.message.starts_with(&format!("{reference} on ")))
        .count()
}

fn annotate(app: &mut Signex) {
    let _ = crate::diagnostics::init_logging();
    let task = app.handle_annotate(signex_engine::AnnotateMode::ResetAndRenumber);
    crate::app::path_ops::settle_task(app, task);
}

#[test]
fn annotate_joining_two_versions_into_one_part_warns_once() {
    let caught = OwnLines::begin();
    let (mut app, dir) = project(
        vec![on(unit("U?", 1, 0.0), V1), on(unit("U?", 2, 10.0), V2)],
        vec![],
    );
    annotate(&mut app);
    assert_eq!(warnings(&caught, &dir, "U1"), 1);
}

#[test]
fn unrelated_unannotated_units_on_different_versions_do_not_warn() {
    let caught = OwnLines::begin();
    let (mut app, dir) = project(
        vec![on(unit("U?", 1, 0.0), V1), on(unit("U?", 1, 10.0), V2)],
        vec![],
    );
    annotate(&mut app);
    assert_eq!(
        warnings(&caught, &dir, "U1") + warnings(&caught, &dir, "U2"),
        0
    );
}

#[test]
fn placing_an_unrelated_part_does_not_report_an_old_mixed_part_again() {
    let caught = OwnLines::begin();
    let (app, dir) = project(
        vec![
            on(unit("U1", 1, 0.0), V1),
            on(unit("U1", 2, 10.0), V2),
            on(unit("R9", 1, 20.0), V1),
        ],
        vec![],
    );
    let path = dir.join("a_root.snxsch");
    let doc = app.document_state.engines[&path].document();
    let placed: HashSet<Uuid> = [doc.symbols[2].uuid].into();
    app.warn_mixed_version_parts(&HashMap::from([(path.clone(), placed)]));
    assert_eq!(warnings(&caught, &dir, "U1"), 0, "U1 was not touched");

    let joined: HashSet<Uuid> = [doc.symbols[1].uuid].into();
    app.warn_mixed_version_parts(&HashMap::from([(path, joined)]));
    assert_eq!(warnings(&caught, &dir, "U1"), 1);
}

/// Mockup row 86: the warning names the part's sheet and its first unit, so
/// the Messages row shows the sheet and offers Show.
#[test]
fn the_warning_names_the_sheet_and_the_parts_first_unit() {
    let caught = OwnLines::begin();
    let (app, dir) = project(
        vec![on(unit("U1", 1, 0.0), V1), on(unit("U1", 2, 10.0), V2)],
        vec![],
    );
    let path = dir.join("a_root.snxsch");
    let doc = app.document_state.engines[&path].document();
    let first = doc.symbols[0].uuid;
    let joined: HashSet<Uuid> = [doc.symbols[1].uuid].into();
    app.warn_mixed_version_parts(&HashMap::from([(path.clone(), joined)]));
    let dir_text = dir.to_string_lossy().to_string();
    let found: Vec<_> = (caught.lines().into_iter())
        .filter(|e| e.message.contains(&dir_text) && e.message.starts_with("U1 on "))
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].document.as_deref(), Some(path.as_path()));
    let unit = signex_types::schematic::SelectedItem::new(
        first,
        signex_types::schematic::SelectedKind::Symbol,
    );
    assert_eq!(found[0].object, Some(unit));
}

/// #2909: another symbol that shares the designator and comes first on the
/// sheet (here a resistor also named U1) is not what Show selects; the
/// mixed part's own first unit is.
#[test]
fn show_finds_the_mixed_part_not_another_symbol_with_its_designator() {
    let caught = OwnLines::begin();
    let mut other = unit("U1", 1, -10.0);
    other.lib_id = "Device:R".into();
    let (app, dir) = project(
        vec![
            on(other, "Device:R#00000001"),
            on(unit("U1", 1, 0.0), V1),
            on(unit("U1", 2, 10.0), V2),
        ],
        vec![],
    );
    let path = dir.join("a_root.snxsch");
    let doc = app.document_state.engines[&path].document();
    let part_first = doc.symbols[1].uuid;
    let joined: HashSet<Uuid> = [doc.symbols[2].uuid].into();
    app.warn_mixed_version_parts(&HashMap::from([(path.clone(), joined)]));
    let dir_text = dir.to_string_lossy().to_string();
    let found: Vec<_> = (caught.lines().into_iter())
        .filter(|e| e.message.contains(&dir_text) && e.message.starts_with("U1 on "))
        .collect();
    assert_eq!(found.len(), 1);
    let unit = signex_types::schematic::SelectedItem::new(
        part_first,
        signex_types::schematic::SelectedKind::Symbol,
    );
    assert_eq!(found[0].object, Some(unit));
}
