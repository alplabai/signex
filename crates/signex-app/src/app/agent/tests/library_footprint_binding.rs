//! #4076: `query_footprint_assignments` answers a part by the footprint its
//! own library row binds, run as a caller runs it. Library A, project A's
//! own, and library B, project B's, each have one row that offers exactly
//! one footprint. A part from each sits on project A's sheet `a`.

use std::path::Path;

use serde_json::{Value, json};
use signex_library::{PrimitiveKind, PrimitiveRef, PrimitiveSummary};
use signex_types::schematic::Symbol;
use uuid::Uuid;

use super::call_settled;
use super::library_scope::{doc, two_projects};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// Gives `library`'s one row exactly one footprint, listed as `name`, as
/// the library's footprint files would after a read. The row's id and the
/// footprint's address.
fn one_footprint_row(app: &mut Signex, library: Uuid, name: &str) -> (Uuid, PrimitiveRef) {
    let open = (app.library.open_libraries.iter_mut())
        .find(|open| open.library_id == library)
        .expect("mounted");
    let footprint = PrimitiveRef::new(library, Uuid::now_v7());
    open.cached_footprints.push(PrimitiveSummary {
        uuid: footprint.uuid,
        name: name.into(),
        kind: PrimitiveKind::Footprint,
        used_by_count: 0,
        file: None,
    });
    let row = open.tables.values_mut().flatten().next().expect("a row");
    row.footprint_ref = Some(footprint);
    row.alternate_footprints.clear();
    assert_eq!(row.footprint_bindings().len(), 1, "one footprint offered");
    (row.row_id, footprint)
}

/// Places `designator` from `library`'s row `row` on sheet `a` of the
/// project in `dir`, its footprint text the listed `name`.
fn part_on_sheet_a(app: &mut Signex, dir: &Path, placed: (&str, Uuid, Uuid, &str)) {
    let (designator, library, row, name) = placed;
    let path = dir.join("a.snxsch");
    let engine = app.document_state.engines.get_mut(&path).expect("open");
    let mut sheet = engine.document().clone();
    sheet.symbols.push(Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: designator.into(),
        footprint: name.into(),
        unit: 1,
        library_id: Some(library),
        row_id: Some(row),
        ..Symbol::default()
    });
    engine.set_document(sheet);
}

/// The answer for `designator` among `parts`.
fn part<'a>(parts: &'a Value, designator: &str) -> &'a Value {
    (parts.as_array().expect("parts").iter())
        .find(|p| p["designator"] == designator)
        .unwrap_or_else(|| panic!("{designator} not answered: {parts}"))
}

/// Project A with X41 (library A) and X42 (library B) on sheet `a`; the
/// footprint each row binds.
fn two_parts(a: &Path, b: &Path) -> (Signex, PrimitiveRef, PrimitiveRef) {
    let (mut app, id_a, id_b) = two_projects(a, b);
    let (row_a, fp_a) = one_footprint_row(&mut app, id_a, "Chip-A");
    let (row_b, fp_b) = one_footprint_row(&mut app, id_b, "Chip-B");
    part_on_sheet_a(&mut app, a, ("X41", id_a, row_a, "Chip-A"));
    part_on_sheet_a(&mut app, a, ("X42", id_b, row_b, "Chip-B"));
    (app, fp_a, fp_b)
}

/// A part whose project-library row offers one footprint is answered with
/// that footprint and resolves, over the command channel.
#[test]
fn a_project_library_row_with_one_footprint_binds_its_part() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, fp_a, _) = two_parts(a.path(), b.path());
    let reply = call_settled(
        &mut app,
        "query_footprint_assignments",
        json!({"document": doc(a.path())}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    let x41 = part(&reply["data"]["parts"], "X41");
    let binding = format!("{}:{}", fp_a.library_id, fp_a.uuid);
    assert_eq!(x41["binding"], binding, "{x41}");
    assert_eq!(x41["footprint"], "Chip-A", "{x41}");
    assert_eq!(x41["resolves"], true, "{x41}");
}

/// On the channel a part whose library the request may not use answers no
/// binding and does not resolve. In the window the same part is bound, so
/// the null comes from the scope, not from a row without a footprint.
#[test]
fn on_the_channel_a_part_of_another_projects_library_has_no_binding() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, fp_b) = two_parts(a.path(), b.path());
    let reply = call_settled(
        &mut app,
        "query_footprint_assignments",
        json!({"document": doc(a.path())}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    let x42 = part(&reply["data"]["parts"], "X42");
    assert!(x42["binding"].is_null(), "{x42}");
    assert_eq!(x42["resolves"], false, "{x42}");
    assert!(
        !reply.to_string().contains(&fp_b.uuid.to_string()),
        "library B's footprint leaked: {reply}"
    );

    app.agent.serving = false;
    let command = AppCommandId::new("query_footprint_assignments").expect("a catalog id");
    let document = format!("document={}", doc(a.path()));
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    let CommandOutcome::Answered(window) = app.run_query(&command, &args).expect("a query").0
    else {
        panic!("not answered in the window");
    };
    let x42 = part(&window["parts"], "X42");
    let binding = format!("{}:{}", fp_b.library_id, fp_b.uuid);
    assert_eq!(x42["binding"], binding, "{x42}");
    assert_eq!(x42["resolves"], true, "{x42}");
}
