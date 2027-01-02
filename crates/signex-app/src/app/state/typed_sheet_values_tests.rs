//! Which typed values land, what one does to its sheet, and what a recovery
//! copy holds while one is typed.

use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_types::schematic::{FillType, Point, SchDrawing, SchematicSheet};

use super::{DrawingValueEnd, LandsFirst};
use crate::app::core::rail_rename::RailRename;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::DocumentState;

const SAVED_RIGHT: f64 = 20.0;

fn p(path: &str) -> PathBuf {
    PathBuf::from(path)
}

fn rect(id: uuid::Uuid, right: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: id,
        start: Point::new(0.0, 0.0),
        end: Point::new(right, 10.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

/// The project in `/w/p` with its sheet `a` open, and `/w/other/x` open
/// beside it, both as read from their files. Each holds one rectangle.
fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/p", &["a.snxsch", "b.snxsch"]).document_state;
    for path in ["/w/p/a.snxsch", "/w/other/x.snxsch"] {
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            drawings: vec![rect(uuid::Uuid::now_v7(), SAVED_RIGHT)],
            ..Default::default()
        };
        open_with(&mut docs, &p(path), sheet);
        docs.mark_installed_engine_saved(&p(path), true);
        assert!(docs.engines[&p(path)].is_at_save_point());
    }
    docs
}

fn type_right(docs: &mut DocumentState, sheet: &Path, right: f64) {
    let engine = docs.engines.get_mut(sheet).expect("open");
    let id = engine.document().drawings[0].uuid();
    let _ = engine.preview_drawing(rect(id, right)).expect("previewed");
}

fn right_of(sheet: &SchematicSheet) -> f64 {
    match &sheet.drawings[0] {
        SchDrawing::Rect { end, .. } => end.x,
        other => panic!("not a rectangle: {other:?}"),
    }
}

fn right_on(docs: &DocumentState, sheet: &Path) -> f64 {
    right_of(docs.engines[sheet].document())
}

#[test]
fn a_projects_typed_values_land_with_it_and_an_export_lands_its_own_sheet_too() {
    let docs = docs();
    let project = docs.projects[0].id;
    let (a, b, x) = (
        p("/w/p/a.snxsch"),
        p("/w/p/b.snxsch"),
        p("/w/other/x.snxsch"),
    );
    let typed = || vec![a.clone(), x.clone(), b.clone()];

    let own = [a.clone(), b.clone()];
    assert_eq!(docs.typed_sheets_of_project(typed(), project), own);
    assert_eq!(docs.typed_sheets_read_with(typed(), &a), own);
    assert_eq!(
        docs.typed_sheets_read_with(typed(), &x),
        std::slice::from_ref(&x),
        "a sheet of no project goes alone"
    );
}

/// Close Project goes by the tabs and the folder, not by what the project
/// lists (#4569).
#[test]
fn the_typed_values_of_every_sheet_that_closes_with_a_project_land_first() {
    use crate::app::{TabInfo, TabKind};
    let mut docs = docs();
    let project = docs.projects[0].id;
    let (loose, below, shown) = (
        p("/w/p/loose.snxsch"),
        p("/w/p/sub/below.snxsch"),
        p("/w/other/x.snxsch"),
    );
    for path in [&loose, &below, &shown] {
        assert!(docs.document_project(path).is_none(), "{path:?}");
    }
    let typed = || vec![loose.clone(), below.clone(), shown.clone()];
    let lands = |docs: &DocumentState| docs.typed_sheets_of_project(typed(), project);
    assert_eq!(lands(&docs), std::slice::from_ref(&loose), "in its folder");

    docs.tabs.push(TabInfo {
        title: "x".into(),
        path: shown.clone(),
        project_id: Some(project),
        kind: TabKind::Schematic,
    });
    assert_eq!(lands(&docs), [loose.clone(), shown.clone()], "in its tab");

    // Another open project lists the sheet of the folder: it stays open.
    let mut other = app_workspace("/w/q", &["/w/p/loose.snxsch"]).document_state;
    let mut other = other.projects.remove(0);
    other.id = docs.mint_project_id();
    let other_id = other.id;
    docs.projects.push(other);
    let owner = docs.document_project(&loose).map(|owner| owner.id);
    assert_eq!(owner, Some(other_id), "fixture");
    assert_eq!(lands(&docs), std::slice::from_ref(&shown));
}

#[test]
fn what_was_typed_for_a_sheet_no_longer_held_is_dropped() {
    let mut docs = docs();
    let (a, b) = (p("/w/p/a.snxsch"), p("/w/p/b.snxsch"));
    let rename = |sheet: &PathBuf| {
        let (old, new) = ("VCC".to_string(), "VDD".to_string());
        RailRename::new(sheet.clone(), uuid::Uuid::nil(), old, new)
    };
    docs.rail_rename.queue.extend([rename(&a), rename(&b)]);

    assert!(docs.takes_typed_values(&a) && !docs.takes_typed_values(&b));
    let gone = docs.typed_sheets_gone(vec![a.clone(), b.clone()]);
    assert_eq!(gone, std::slice::from_ref(&b));
    assert_eq!(docs.rail_renames_gone(), [rename(&b)]);
}

#[test]
fn only_a_save_lands_the_drawing_value_and_an_edit_without_a_document_the_one_in_view() {
    let docs = docs();
    let (a, x) = (p("/w/p/a.snxsch"), p("/w/other/x.snxsch"));
    let named = || Some(x.clone());
    let shown = Some(a.as_path());

    let save = docs.typed_values_before("save_document", named, shown);
    assert_eq!(save.drawing_value.as_ref(), Some(&x));
    assert_eq!(save.timing_source.as_ref(), Some(&x));
    let edit = docs.typed_values_before("set_timing_diagram", named, shown);
    assert_eq!(edit.drawing_value, None);
    assert_eq!(edit.timing_source.as_ref(), Some(&x));
    let in_view = docs.typed_values_before("delete_selection", || None, shown);
    assert_eq!(in_view.timing_source.as_ref(), Some(&a));
    let other = docs.typed_values_before("place_symbol", named, shown);
    assert_eq!(other, LandsFirst::default());
}

#[test]
fn a_typed_value_is_a_step_of_its_sheet_and_one_without_a_sheet_says_so() {
    let mut docs = docs();
    let x = p("/w/other/x.snxsch");
    let drawn_by = |value: &str| Command::SetTitleBlockField {
        key: "drawn_by".into(),
        value: value.into(),
    };

    let landed = docs.land_typed_value(&x, drawn_by("X"));
    assert_eq!(landed.dropped, None);
    assert!(docs.is_document_dirty(&x) && docs.engines[&x].can_undo());
    docs.mark_document_clean(&x);
    let same = docs.land_typed_value(&x, drawn_by("X"));
    assert_eq!(same.dropped, None);
    assert!(!docs.is_document_dirty(&x), "the sheet holds it already");

    let closed = p("/w/p/b.snxsch");
    let why = docs.land_typed_value(&closed, drawn_by("X")).dropped;
    let said = format!(
        "A pending edit of {} was dropped: the sheet is no longer open.",
        closed.display()
    );
    assert_eq!(why, Some(said));
    assert!(!docs.is_document_dirty(&closed));
}

#[test]
fn a_drawing_value_lands_as_one_step_or_the_sheet_goes_back_clean() {
    let mut docs = docs();
    let (a, x) = (p("/w/p/a.snxsch"), p("/w/other/x.snxsch"));
    for sheet in [&a, &x] {
        type_right(&mut docs, sheet, 30.0);
        type_right(&mut docs, sheet, 45.0);
        assert!(docs.shows_typed_drawing_value(sheet));
    }

    let landed = docs.end_drawing_value(&a, true);
    assert!(matches!(landed, DrawingValueEnd::Landed), "{landed:?}");
    assert!(docs.is_document_dirty(&a) && docs.engines[&a].can_undo());
    assert!(!docs.engines[&a].is_at_save_point());
    assert!((right_on(&docs, &a) - 45.0).abs() < 1e-9);

    let back = docs.end_drawing_value(&x, false);
    assert!(
        matches!(back, DrawingValueEnd::PutBack(Some(_))),
        "{back:?}"
    );
    assert!(!docs.is_document_dirty(&x) && !docs.engines[&x].can_undo());
    assert!(docs.engines[&x].is_at_save_point());
    assert!((right_on(&docs, &x) - SAVED_RIGHT).abs() < 1e-9);

    // Nothing is open any more: a refused end has nothing to put back.
    let none = docs.end_drawing_value(&x, false);
    assert!(matches!(none, DrawingValueEnd::Landed), "{none:?}");
}

#[test]
fn a_recovery_copy_holds_the_sheet_without_the_value_being_typed() {
    let mut docs = docs();
    let x = p("/w/other/x.snxsch");
    type_right(&mut docs, &x, 45.0);

    let copy = docs.sheet_copy_due(&x, |_| None).expect("due");
    let copy = copy.expect("encoded");
    let text = String::from_utf8(copy.bytes).expect("text");
    let kept = signex_types::format::SnxSchematic::parse(&text).expect("reopens");
    assert!((right_of(&kept.sheet) - SAVED_RIGHT).abs() < 1e-9);

    // The next keystroke moves the revision, not what the copy holds.
    docs.autosave.begin(&x);
    docs.autosave.finish(&x, copy.stamp, true);
    type_right(&mut docs, &x, 46.0);
    assert!(docs.sheet_copy_due(&x, |_| None).is_none());
    // Landed, the value is an edit: a copy is due again.
    let _ = docs.end_drawing_value(&x, true);
    let copy = docs.sheet_copy_due(&x, |_| None).expect("due");
    let revision = docs.engines[&x].revision();
    assert_eq!(copy.expect("encoded").stamp.revision, revision);
}

#[test]
fn a_renamed_sheet_takes_its_engine_channel_and_rail_renames_along() {
    let mut docs = docs();
    let (a, new) = (p("/w/p/a.snxsch"), p("/w/p/new.snxsch"));
    docs.show_channel(a.clone(), Some(2));
    let (old_name, new_name) = ("VCC".to_string(), "VDD".to_string());
    let rename = RailRename::new(a.clone(), uuid::Uuid::nil(), old_name, new_name);
    docs.rail_rename.queue.push_back(rename);

    docs.rekey_sheet(&a, &new);

    assert!(!docs.takes_typed_values(&a) && docs.takes_typed_values(&new));
    assert_eq!(docs.engines[&new].path(), Some(new.as_path()));
    assert_eq!(docs.compiled_design.channel_views.get(&new), Some(&2));
    assert_eq!(docs.compiled_design.channel_views.get(&a), None);
    assert_eq!(docs.rail_rename.queue[0].sheet, new);
}
