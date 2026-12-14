//! #3933: an Undo (or a restore, which goes through the same `restore`) in
//! the middle of a shape takes the pending tool step back to `Idle` when it
//! names an entity the restored sketch lacks, so the next click never
//! submits a shape built on a missing Point. A step whose entities are all
//! still there stays.

use std::path::PathBuf;

use signex_library::primitive::footprint::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::state::{SketchTool, ToolPending};
use super::updates::apply_footprint_primitive_edit;
use crate::app::FootprintDocument;
use crate::library::messages::FootprintEditorMsg;

/// A footprint editor on an empty sketch with one plane, `tool` armed.
fn editor_with(tool: SketchTool) -> FootprintDocument {
    let mut fp = Footprint::empty("test");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: PlaneId::new(),
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    });
    let file = FootprintFile::from_footprint(fp);
    let mut editor = FootprintDocument::new(PathBuf::from("pending-step.snxfpt"), file);
    editor.gui.state.active_tool = tool;
    editor
}

fn click(editor: &mut FootprintDocument, x_mm: f64, y_mm: f64) {
    let msg = FootprintEditorMsg::SketchToolClick {
        x_mm,
        y_mm,
        snap_id: None,
    };
    apply_footprint_primitive_edit(editor, msg);
}

fn entities(editor: &FootprintDocument) -> Vec<Entity> {
    let sketch = editor.primitive().sketch.as_ref();
    sketch.map(|s| s.entities.clone()).unwrap_or_default()
}

fn has(editor: &FootprintDocument, id: SketchEntityId) -> bool {
    entities(editor).iter().any(|e| e.id == id)
}

/// The circles of the sketch, each by its centre.
fn circle_centres(editor: &FootprintDocument) -> Vec<SketchEntityId> {
    (entities(editor).iter())
        .filter_map(|e| match e.kind {
            EntityKind::Circle { center, .. } => Some(center),
            _ => None,
        })
        .collect()
}

/// The lines of the sketch, each by its two ends.
fn line_ends(editor: &FootprintDocument) -> Vec<(SketchEntityId, SketchEntityId)> {
    (entities(editor).iter())
        .filter_map(|e| match e.kind {
            EntityKind::Line { start, end } => Some((start, end)),
            _ => None,
        })
        .collect()
}

#[test]
fn undo_after_a_circle_centre_resets_the_step_and_submits_no_circle() {
    let mut editor = editor_with(SketchTool::Circle);
    click(&mut editor, 0.0, 0.0);
    let ToolPending::CircleCenter { center } = editor.gui.state.tool_pending else {
        panic!("the first click places the centre");
    };
    assert!(has(&editor, center));
    assert!(editor.undo(), "the centre's step is undone");
    assert!(!has(&editor, center), "undo removes the centre Point");
    assert!(
        matches!(editor.gui.state.tool_pending, ToolPending::Idle),
        "the step naming the missing centre is reset: {:?}",
        editor.gui.state.tool_pending
    );
    click(&mut editor, 3.0, 0.0);
    assert!(
        circle_centres(&editor).is_empty(),
        "no circle names the missing centre"
    );
    assert!(
        matches!(
            editor.gui.state.tool_pending,
            ToolPending::CircleCenter { center: next } if next != center && has(&editor, next)
        ),
        "the click places a new centre: {:?}",
        editor.gui.state.tool_pending
    );
}

#[test]
fn undo_after_a_line_start_resets_the_step_and_submits_no_line() {
    let mut editor = editor_with(SketchTool::Line);
    click(&mut editor, 0.0, 0.0);
    let ToolPending::LineFirst { first } = editor.gui.state.tool_pending else {
        panic!("the first click places the start");
    };
    assert!(has(&editor, first));
    assert!(editor.undo(), "the start's step is undone");
    assert!(!has(&editor, first), "undo removes the start Point");
    assert!(
        matches!(editor.gui.state.tool_pending, ToolPending::Idle),
        "the step naming the missing start is reset: {:?}",
        editor.gui.state.tool_pending
    );
    click(&mut editor, 3.0, 0.0);
    assert!(
        line_ends(&editor).is_empty(),
        "no line names the missing start"
    );
    assert!(
        matches!(
            editor.gui.state.tool_pending,
            ToolPending::LineFirst { first: next } if next != first && has(&editor, next)
        ),
        "the click places a new start: {:?}",
        editor.gui.state.tool_pending
    );
}

/// A sketch holding the Points `ids`.
fn sketch_of(ids: &[SketchEntityId]) -> SketchData {
    let plane = PlaneId::new();
    let point = |id: &SketchEntityId| Entity::new(*id, plane, EntityKind::Point { x: 0.0, y: 0.0 });
    SketchData {
        entities: ids.iter().map(point).collect(),
        ..SketchData::default()
    }
}

#[test]
fn a_step_whose_entities_all_remain_stays_and_one_missing_any_resets() {
    let (center, start) = (SketchEntityId::new(), SketchEntityId::new());
    let mut kept = ToolPending::ArcStart { center, start };
    kept.settle_after_restore(Some(&sketch_of(&[center, start])));
    assert!(matches!(kept, ToolPending::ArcStart { .. }), "{kept:?}");
    let mut partial = ToolPending::ArcStart { center, start };
    partial.settle_after_restore(Some(&sketch_of(&[center])));
    assert!(matches!(partial, ToolPending::Idle), "{partial:?}");
    let mut no_sketch = ToolPending::SlotFirst { a: center };
    no_sketch.settle_after_restore(None);
    assert!(matches!(no_sketch, ToolPending::Idle), "{no_sketch:?}");
    let mut idle = ToolPending::Idle;
    idle.settle_after_restore(None);
    assert!(matches!(idle, ToolPending::Idle));
}
