//! Mockup row 221: the menu on a pattern instance. A suppressed slot offers
//! Restore instance, a pad of a pattern gets Suppress instance on top of its
//! own menu, and a plain pad's menu has neither.

use std::path::PathBuf;

use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::tests::{editor_with_menu, keymap_with, rows};
use crate::app::{FootprintDocument, Message, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::state::{
    FootprintContextAction, FootprintContextTarget, PatternInstance,
};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

fn instance(is_suppressed: bool) -> PatternInstance {
    PatternInstance {
        array_id: ArrayId::new(),
        i: 3,
        j: 1,
        is_suppressed,
    }
}

fn toggles(row: &(String, Option<FootprintEditorMsg>), want: PatternInstance) -> bool {
    matches!(
        row.1,
        Some(FootprintEditorMsg::ContextMenuAction(
            FootprintContextAction::ToggleInstance(got)
        )) if got == want
    )
}

#[test]
fn a_suppressed_slot_offers_restore_instance_only() {
    let at = instance(true);
    let editor = editor_with_menu(FootprintContextTarget::PatternSlot(at), None);
    let rows = rows(&editor, &keymap_with(Vec::new()));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "Restore instance");
    assert!(toggles(&rows[0], at));
}

#[test]
fn a_kept_slot_offers_suppress_instance() {
    let at = instance(false);
    let editor = editor_with_menu(FootprintContextTarget::PatternSlot(at), None);
    let rows = rows(&editor, &keymap_with(Vec::new()));
    assert_eq!(rows[0].0, "Suppress instance");
    assert!(toggles(&rows[0], at));
}

#[test]
fn a_pad_of_a_pattern_keeps_its_menu_and_gains_suppress_instance_on_top() {
    let at = instance(false);
    let keymap = keymap_with(Vec::new());
    let plain = rows(
        &editor_with_menu(FootprintContextTarget::Pad(0), None),
        &keymap,
    );
    let patterned = rows(
        &editor_with_menu(
            FootprintContextTarget::PatternPad {
                pad: 0,
                instance: at,
            },
            None,
        ),
        &keymap,
    );
    assert!(plain.iter().all(|r| r.0 != "Suppress instance"));
    assert_eq!(patterned[0].0, "Suppress instance");
    assert!(toggles(&patterned[0], at));
    let rest: Vec<&String> = patterned[1..].iter().map(|r| &r.0).collect();
    let plain_labels: Vec<&String> = plain.iter().map(|r| &r.0).collect();
    assert_eq!(rest, plain_labels, "the pad menu is otherwise unchanged");
}

/// An open footprint editor whose sketch has a pad and a 5-long linear
/// pattern of it.
fn app_with_linear(stem: &str) -> (Signex, PathBuf, ArrayId) {
    let plane = PlaneId::new();
    let source = SketchEntityId::new();
    let mut point = Entity::new(source, plane, EntityKind::Point { x: 0.0, y: 0.0 });
    point.pad = Some(PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: "0.3mm".into(),
        size_y_expr: "0.3mm".into(),
        ..PadAttr::default()
    });
    let array = ArrayId::new();
    let mut fp = Footprint::empty(stem);
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![point],
        arrays: vec![Array {
            id: array,
            kind: ArrayKind::Linear {
                source,
                count_expr: "5".into(),
                dx_expr: "1mm".into(),
                dy_expr: "0mm".into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: Default::default(),
        }],
        ..SketchData::default()
    });
    let path = PathBuf::from(format!("{stem}.snxfpt"));
    let editor = FootprintDocument::new(path.clone(), FootprintFile::from_footprint(fp));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: stem.to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    (app, path, array)
}

/// Mockup row 221: right-click on a pattern instance → Suppress instance is
/// the instance's own edit, one undo step, and the menu closes; the same row
/// on a suppressed instance reads Restore and brings it back, undoable too.
#[test]
fn right_click_suppress_and_restore_are_one_undo_step_each() {
    let (mut app, path, array) = app_with_linear("linear-right-click");
    let menu = |app: &mut Signex, msg: FootprintEditorMsg| {
        let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Footprint(msg),
        }));
    };
    let at = |is_suppressed| PatternInstance {
        array_id: array,
        i: 2,
        j: 0,
        is_suppressed,
    };
    let toggle = |is_suppressed| {
        FootprintEditorMsg::ContextMenuAction(FootprintContextAction::ToggleInstance(at(
            is_suppressed,
        )))
    };
    let undo_len = |app: &Signex| {
        app.document_state.footprint_editors[&path]
            .draft
            .history
            .undo_len()
    };
    let is_suppressed = |app: &Signex| {
        app.document_state.footprint_editors[&path]
            .draft
            .file
            .footprints[0]
            .sketch
            .as_ref()
            .expect("the sketch")
            .arrays[0]
            .kind
            .is_instance_suppressed(2, 0)
    };
    let undo = |app: &mut Signex| {
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .expect("editor")
            .undo()
    };

    // Suppress: the menu opens on the kept instance and its row suppresses.
    menu(
        &mut app,
        FootprintEditorMsg::ShowContextMenu {
            x: 10.0,
            y: 10.0,
            target: FootprintContextTarget::PatternSlot(at(false)),
        },
    );
    assert!(
        app.document_state.footprint_editors[&path]
            .gui
            .state
            .context_menu
            .is_some()
    );
    let before = undo_len(&app);
    menu(&mut app, toggle(false));
    assert!(is_suppressed(&app), "suppressed");
    assert_eq!(undo_len(&app), before + 1, "one undo step");
    assert!(
        app.document_state.footprint_editors[&path]
            .gui
            .state
            .context_menu
            .is_none(),
        "the menu closes"
    );
    assert!(undo(&mut app));
    assert!(!is_suppressed(&app), "undone");

    // Restore: on a suppressed instance the same row restores it.
    menu(&mut app, toggle(false));
    assert!(is_suppressed(&app));
    let before = undo_len(&app);
    menu(&mut app, toggle(true));
    assert!(!is_suppressed(&app), "restored");
    assert_eq!(undo_len(&app), before + 1, "one undo step");
    assert!(undo(&mut app));
    assert!(is_suppressed(&app), "the restore is undone");
}
