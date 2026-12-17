use std::collections::HashMap;

use super::*;
use crate::library::editor::footprint::state::FootprintContent;
use signex_library::primitive::footprint::Footprint;
use signex_library::primitive::footprint::PadShape as LibPadShape;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

/// The sketch's own parameter literals (`"1.6mm"`), as the solver
/// would hand them back unchanged.
fn resolved_from(fp: &Footprint) -> HashMap<String, f64> {
    fp.sketch
        .as_ref()
        .expect("sketch present")
        .parameters
        .iter()
        .filter_map(|(name, expr)| {
            let value = expr.strip_suffix("mm")?.parse::<f64>().ok()?;
            Some((name.clone(), value))
        })
        .collect()
}

fn point_at(fp: &Footprint, id: SketchEntityId) -> (f64, f64) {
    let entity = fp
        .sketch
        .as_ref()
        .unwrap()
        .entities
        .iter()
        .find(|e| e.id == id)
        .expect("entity present");
    match entity.kind {
        EntityKind::Point { x, y } => (x, y),
        _ => panic!("not a Point"),
    }
}

fn oval_anchor_points(fp: &Footprint, pad: &EditorPad) -> Vec<(f64, f64)> {
    (0..4)
        .map(|i| format!("oval_anchor_{i}"))
        .chain((0..2).map(|i| format!("oval_centre_{i}")))
        .map(|key| {
            let slug = pad.shape_params.get(&key).expect("sidecar present");
            let id = SketchEntityId(uuid::Uuid::parse_str(slug).unwrap());
            point_at(fp, id)
        })
        .collect()
}

#[test]
fn solving_a_tall_oval_keeps_its_size_and_vertical_layout() {
    let mut fp = Footprint::empty("test");
    let mut pad = EditorPad::new_default("1".into(), (0.0, 0.0));
    pad.size_mm = (0.6, 1.6);
    pad.shape = LibPadShape::Oval;
    mirror_add_pad_to_sketch(&mut pad, &mut fp);
    let before = oval_anchor_points(&fp, &pad);

    let resolved = resolved_from(&fp);
    let mut content = FootprintContent::empty();
    content.pads = vec![pad];
    mirror_solve_to_oval_size(&mut content, &resolved);
    let mut sketch = fp.sketch.take().unwrap();
    mirror_solve_to_oval_geometry(&content, &mut sketch, &resolved);
    fp.sketch = Some(sketch);

    let pad = &content.pads[0];
    assert_eq!(
        pad.size_mm,
        (0.6, 1.6),
        "a solve must not swap width/height"
    );
    assert_eq!(oval_anchor_points(&fp, pad), before);
}
