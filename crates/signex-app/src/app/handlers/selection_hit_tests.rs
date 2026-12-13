//! A schematic click picks through the hover hit index, not a fresh test of
//! the whole sheet (#3744).

use signex_types::schematic::{Point, SchematicSheet, Wire};

use super::super::*;

const WIRE: uuid::Uuid = uuid::Uuid::from_u128(11);

#[test]
fn a_click_builds_and_reuses_the_hover_hit_index() {
    let (mut app, _task) = Signex::new();
    let sheet = SchematicSheet {
        wires: vec![Wire {
            uuid: WIRE,
            start: Point::new(10.0, 10.0),
            end: Point::new(30.0, 10.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet_at(&sheet, 1),
        ));
    assert!(!app.interaction_state.active_canvas().has_hit_index());

    let _ = app.handle_selection_request(selection_request::SelectionRequest::HitAt {
        world_x: 20.0,
        world_y: 10.0,
    });

    let selected = &app.interaction_state.active_canvas().selected;
    assert!(selected.iter().any(|s| s.uuid == WIRE), "{selected:?}");
    assert!(app.interaction_state.active_canvas().has_hit_index());
}
