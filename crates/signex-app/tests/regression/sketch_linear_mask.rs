//! #2688 (Caner delegated 2026-11-27): a linear pattern has a Mask field like
//! a polar one. The Properties edit writes the pattern's depopulation mask
//! and keeps its suppression list, clearing an empty mask leaves no
//! depopulation, and the bake drops the masked instances while the others
//! keep their numbers (the polar rule: numbering follows the index).

use std::collections::HashMap;
use std::path::PathBuf;

use signex_app::app::{FootprintDocument, Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::{ArrayParamField, PanelMsg};
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::solver::Solver;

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

fn sketch(app: &Signex, path: &PathBuf) -> SketchData {
    app.document_state.footprint_editors[path]
        .draft
        .file
        .footprints[0]
        .sketch
        .clone()
        .expect("the sketch")
}

fn send(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn edit_mask(app: &mut Signex, array_id: ArrayId, value: &str) {
    send(
        app,
        PanelMsg::FpEditorEditArrayParam {
            array_id,
            field: ArrayParamField::MaskExpr,
            value: value.into(),
        },
    );
}

fn baked_numbers(sketch: &SketchData) -> Vec<String> {
    let solved = Solver::default()
        .solve(sketch, &HashMap::new())
        .expect("the pattern solves");
    let (mut pads, mut warnings) = (Vec::new(), Vec::new());
    signex_bake::bake_pads(sketch, &solved, &HashMap::new(), &mut pads, &mut warnings).unwrap();
    signex_bake::bake_arrays(sketch, &solved, &HashMap::new(), &mut pads, &mut warnings).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    pads.into_iter().map(|p| p.number).collect()
}

#[test]
fn a_linear_mask_drops_its_instances_and_numbering_follows_the_index() {
    let (mut app, path, array) = app_with_linear("linear-mask");
    edit_mask(&mut app, array, "i != 1 && i != 3");

    let sketch = sketch(&app, &path);
    let mask = sketch.arrays[0]
        .kind
        .depopulation()
        .map(|d| d.mask_expr.clone());
    assert_eq!(mask.as_deref(), Some("i != 1 && i != 3"));
    assert_eq!(baked_numbers(&sketch), ["1", "3", "5"]);
}

#[test]
fn a_linear_mask_edit_keeps_the_suppression_list_and_an_empty_one_clears() {
    let (mut app, path, array) = app_with_linear("linear-mask-list");
    send(
        &mut app,
        PanelMsg::FpEditorToggleArrayInstance {
            array_id: array,
            i: 4,
            j: 0,
            value: false,
        },
    );
    edit_mask(&mut app, array, "i != 1");
    let kept = sketch(&app, &path);
    assert!(kept.arrays[0].kind.is_instance_suppressed(4, 0));
    assert_eq!(baked_numbers(&kept), ["1", "3", "4"]);

    edit_mask(&mut app, array, "");
    send(
        &mut app,
        PanelMsg::FpEditorToggleArrayInstance {
            array_id: array,
            i: 4,
            j: 0,
            value: true,
        },
    );
    let cleared = sketch(&app, &path);
    assert_eq!(
        cleared.arrays[0].kind.depopulation(),
        None,
        "no depopulation left"
    );
    assert_eq!(baked_numbers(&cleared), ["1", "2", "3", "4", "5"]);
}

/// Mockup row 126 (Caner 2026-12-02): the Instances checkboxes are gone, so
/// the Numbering Mask suppresses an instance and its chip restores it; both
/// are one undo step each.
#[test]
fn without_the_checkboxes_the_mask_suppresses_and_the_chip_restores() {
    let (mut app, path, array) = app_with_linear("linear-chips");
    send(
        &mut app,
        PanelMsg::FpEditorEditArrayParam {
            array_id: array,
            field: ArrayParamField::NumberMask,
            value: "3".into(),
        },
    );
    assert!(sketch(&app, &path).arrays[0].kind.is_instance_suppressed(2, 0));
    send(
        &mut app,
        PanelMsg::FpEditorToggleArrayInstance {
            array_id: array,
            i: 2,
            j: 0,
            value: true,
        },
    );
    assert!(!sketch(&app, &path).arrays[0].kind.is_instance_suppressed(2, 0));
}

/// Mockup row 221: Increment numbering takes a Start and a Step, stored in
/// the scheme's own `start_expr` / `step_expr`.
#[test]
fn increment_numbering_takes_a_start_and_a_step() {
    let (mut app, path, array) = app_with_linear("linear-start-step");
    for (field, value) in [
        (ArrayParamField::NumberStartExpr, "10"),
        (ArrayParamField::NumberStepExpr, "2"),
    ] {
        send(
            &mut app,
            PanelMsg::FpEditorEditArrayParam {
                array_id: array,
                field,
                value: value.into(),
            },
        );
    }
    let edited = sketch(&app, &path);
    assert_eq!(baked_numbers(&edited), ["10", "12", "14", "16", "18"]);
    assert!(matches!(
        &edited.arrays[0].numbering,
        NumberingScheme::LinearIncrement { start_expr, step_expr, .. }
            if start_expr == "10" && step_expr == "2"
    ));
}

/// Mockup row 221: right-click on a pattern instance → Suppress instance is
/// the instance's own edit, one undo step, and the menu closes; the same row
/// on a suppressed instance reads Restore and brings it back, undoable too.
#[test]
fn right_click_suppress_and_restore_are_one_undo_step_each() {
    use signex_app::library::editor::footprint::state::{
        FootprintContextAction, FootprintContextTarget, PatternInstance,
    };
    use signex_app::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

    let (mut app, path, array) = app_with_linear("linear-right-click");
    let menu = |app: &mut Signex, msg: FootprintEditorMsg| {
        let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Footprint(msg),
        }));
    };
    let instance = |is_suppressed| PatternInstance {
        array_id: array,
        i: 2,
        j: 0,
        is_suppressed,
    };
    let undo_len = |app: &Signex| {
        app.document_state.footprint_editors[&path]
            .draft
            .history
            .undo_len()
    };
    let is_suppressed = |app: &Signex| sketch(app, &path).arrays[0].kind.is_instance_suppressed(2, 0);

    // Suppress: the menu opens on the kept instance and its row suppresses.
    menu(
        &mut app,
        FootprintEditorMsg::ShowContextMenu {
            x: 10.0,
            y: 10.0,
            target: FootprintContextTarget::PatternSlot(instance(false)),
        },
    );
    assert!(app.document_state.footprint_editors[&path].gui.state.context_menu.is_some());
    let before = undo_len(&app);
    menu(
        &mut app,
        FootprintEditorMsg::ContextMenuAction(FootprintContextAction::ToggleInstance(instance(
            false,
        ))),
    );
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
    // Undo brings the instance back.
    assert!(
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .expect("editor")
            .undo()
    );
    assert!(!is_suppressed(&app), "undone");

    // Restore: on a suppressed instance the same row restores it.
    menu(
        &mut app,
        FootprintEditorMsg::ContextMenuAction(FootprintContextAction::ToggleInstance(instance(
            false,
        ))),
    );
    assert!(is_suppressed(&app));
    let before = undo_len(&app);
    menu(
        &mut app,
        FootprintEditorMsg::ContextMenuAction(FootprintContextAction::ToggleInstance(instance(
            true,
        ))),
    );
    assert!(!is_suppressed(&app), "restored");
    assert_eq!(undo_len(&app), before + 1, "one undo step");
    assert!(
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .expect("editor")
            .undo()
    );
    assert!(is_suppressed(&app), "the restore is undone");
}
