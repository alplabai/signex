//! A drag's solve that lands changes the footprint draft, so its revision
//! moves (ADR-0008 D7): what a consent ticket hashes.

use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::sketch_solve_task::{dispatch_pending, run_solve, snapshot_request};
use super::updates::apply_footprint_primitive_edit;
use crate::library::messages::FootprintEditorMsg;

#[test]
fn a_drag_solve_that_lands_moves_the_drafts_revision() {
    let path = std::path::PathBuf::from("revision.snxfpt");
    let plane = PlaneId::new();
    let point = SketchEntityId::new();
    let mut fp = Footprint::empty("revision");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![Entity::new(
            point,
            plane,
            EntityKind::Point { x: 0.0, y: 0.0 },
        )],
        ..SketchData::default()
    });
    let mut editor =
        crate::app::FootprintDocument::new(path.clone(), FootprintFile::from_footprint(fp));
    let tick = FootprintEditorMsg::SketchMovePoint {
        id: point,
        dx: 1.0,
        dy: 0.0,
    };
    apply_footprint_primitive_edit(&mut editor, tick);
    let _task = dispatch_pending(&mut editor, &path);
    let ticked = editor.draft.revision();

    let solved = run_solve(snapshot_request(&editor).expect("a sketch"));
    apply_footprint_primitive_edit(&mut editor, solved);

    assert!(
        !editor.draft.content.sketch_solve.is_in_flight(),
        "it landed"
    );
    assert_ne!(editor.draft.revision(), ticked);
}
