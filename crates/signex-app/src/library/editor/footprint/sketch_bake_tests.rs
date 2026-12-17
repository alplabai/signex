//! #1544 — an empty bake of a sketch-owned kind clears that kind.

use crate::library::editor::footprint::state::FootprintContent;
use signex_library::LayerId;
use signex_library::primitive::footprint::{Footprint, FpGraphic, FpGraphicKind, FpPour, Polygon};
use signex_sketch::SketchData;
use signex_sketch::attr::{BoardCutoutAttr, CourtyardAttr, PourAttr, SilkAttr};
use signex_sketch::baked_kinds::BakedKind;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};

use super::sketch_dispatch::apply_sketch_edit;
use super::sketch_mode::SketchEdit;
use super::sketch_warning::SketchWarning;
use super::state::FootprintEditorState;

/// A closed 5 mm square. Returns the footprint, the four edges and the
/// plane, so a test can tag, open or delete them.
pub(super) fn square() -> (Footprint, [SketchEntityId; 4], PlaneId) {
    let plane = PlaneId::new();
    let pts: Vec<_> = (0..4).map(|_| SketchEntityId::new()).collect();
    let xy = [(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)];
    let mut entities: Vec<Entity> = pts
        .iter()
        .zip(xy)
        .map(|(id, (x, y))| Entity::new(*id, plane, EntityKind::Point { x, y }))
        .collect();
    let edges: [SketchEntityId; 4] = std::array::from_fn(|_| SketchEntityId::new());
    for (i, id) in edges.iter().enumerate() {
        let (start, end) = (pts[i], pts[(i + 1) % 4]);
        entities.push(Entity::new(*id, plane, EntityKind::Line { start, end }));
    }
    let mut fp = Footprint::empty("bake");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities,
        ..SketchData::default()
    });
    (fp, edges, plane)
}

pub(super) fn entity_mut(fp: &mut Footprint, id: SketchEntityId) -> &mut Entity {
    fp.sketch
        .as_mut()
        .unwrap()
        .entities
        .iter_mut()
        .find(|e| e.id == id)
        .unwrap()
}

pub(super) fn rebuild(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    fp: &mut Footprint,
) {
    apply_sketch_edit(state, content, fp, SketchEdit::ForceRebuild).unwrap();
}

fn pour_attr() -> PourAttr {
    PourAttr {
        layer: PcbLayer::Copper(CopperLayer::Top),
        net: None,
        fill_type: Default::default(),
        thermal_relief: Default::default(),
        clearance_expr: None,
        min_thickness_expr: None,
        priority: 0,
        corners: Default::default(),
        corner_size: 0.0,
    }
}

#[test]
fn breaking_a_pour_profile_clears_the_baked_pour() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).pour = Some(pour_attr());
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.pours.len(), 1);

    // Dropping one edge opens the chain; the bake skips the pour.
    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::DeleteEntity(edges[2]),
    )
    .unwrap();
    assert!(fp.pours.is_empty(), "stale pour survived an open profile");
    assert!(
        state
            .solve_warnings
            .contains(&SketchWarning::Cleared(BakedKind::Pours)),
        "{:?}",
        state.solve_warnings
    );
}

#[test]
fn deleting_the_pour_entity_clears_the_baked_pour() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).pour = Some(pour_attr());
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.pours.len(), 1);

    entity_mut(&mut fp, edges[0]).pour = None;
    rebuild(&mut state, &mut content, &mut fp);
    assert!(fp.pours.is_empty());
}

#[test]
fn breaking_or_removing_a_cutout_clears_it() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).board_cutout = Some(BoardCutoutAttr {
        edge_radius_expr: None,
        through: true,
        ..BoardCutoutAttr::default()
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.cutouts.len(), 1);

    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::DeleteEntity(edges[2]),
    )
    .unwrap();
    assert!(
        fp.cutouts.is_empty(),
        "stale cutout survived an open profile"
    );
}

#[test]
fn a_silk_tag_that_stops_baking_clears_the_baked_silk() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.silk_f.len(), 1);

    // Retarget the tag to a non-silk layer: the bake skips it.
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Copper(CopperLayer::Top),
    });
    rebuild(&mut state, &mut content, &mut fp);
    assert!(fp.silk_f.is_empty(), "stale silk survived");
}

#[test]
fn silk_drawn_by_hand_survives_a_sketch_with_no_silk_entity() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).pour = Some(pour_attr());
    fp.silk_f.push(FpGraphic {
        kind: FpGraphicKind::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
        },
        stroke_width: 0.15,
        filled: false,
        sketch_entity: None,
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.silk_f.len(), 1, "hand-drawn silk must be kept");
}

pub(super) fn hand_text() -> FpGraphic {
    FpGraphic {
        kind: FpGraphicKind::Text {
            position: [0.0, 0.0],
            content: "REF".into(),
            size: 1.0,
            frame: None,
        },
        stroke_width: 0.0,
        filled: false,
        sketch_entity: None,
    }
}

#[test]
fn bottom_silk_entity_leaves_hand_placed_top_text_alone() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenBottom),
    });
    fp.silk_f.push(hand_text());
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.silk_b.len(), 1);
    assert_eq!(fp.silk_f.len(), 1, "top silk text must survive");
}

#[test]
fn hand_authored_pours_survive_a_sketch_without_pour_entities() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
    });
    fp.pours.push(FpPour {
        boundary: Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        layer: LayerId::new("F.Cu"),
        net: Default::default(),
        fill_type: Default::default(),
        thermal_relief: Default::default(),
        clearance: 0.0,
        min_thickness: 0.0,
        priority: 0,
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.pours.len(), 1, "hand-authored pour must be kept");
    assert!(!fp.sketch.as_ref().unwrap().was_baked(BakedKind::Pours));
}

#[test]
fn deleting_the_last_silk_entity_clears_the_baked_outline() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.silk_f.len(), 1);
    // #1718: silk is owned entry by entry (the marker), not by a record.
    assert_eq!(fp.silk_f[0].sketch_entity, Some(edges[0]));
    assert!(!fp.sketch.as_ref().unwrap().was_baked(BakedKind::SilkF));

    entity_mut(&mut fp, edges[0]).silk = None;
    rebuild(&mut state, &mut content, &mut fp);
    assert!(fp.silk_f.is_empty(), "deleted outline survived Save");
}

#[test]
fn deleting_the_courtyard_entity_clears_and_reports_it() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).courtyard = Some(CourtyardAttr {});
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert!(!fp.courtyard.points.is_empty());

    entity_mut(&mut fp, edges[0]).courtyard = None;
    rebuild(&mut state, &mut content, &mut fp);
    assert!(fp.courtyard.points.is_empty());
    assert!(
        state
            .solve_warnings
            .contains(&SketchWarning::Cleared(BakedKind::Courtyard)),
        "{:?}",
        state.solve_warnings
    );
}

/// Select-all + delete: the whole sketch goes in one edit, so no
/// intermediate bake sees a half-emptied sketch.
pub(super) fn delete_all_entities(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    fp: &mut Footprint,
) {
    let sketch = fp.sketch.as_mut().unwrap();
    sketch.entities.clear();
    sketch.constraints.clear();
    sketch.arrays.clear();
    rebuild(state, content, fp);
}

#[test]
fn deleting_every_entity_clears_what_the_sketch_baked_and_drops_the_record() {
    let (mut fp, edges, _) = square();
    entity_mut(&mut fp, edges[0]).pour = Some(pour_attr());
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.pours.len(), 1);

    delete_all_entities(&mut state, &mut content, &mut fp);
    assert!(
        fp.pours.is_empty(),
        "stale pour survived select-all + delete"
    );
    assert!(fp.sketch.as_ref().unwrap().baked_kinds.is_empty());
}

#[test]
fn hand_text_survives_after_the_sketch_was_emptied() {
    let (mut fp, edges, plane) = square();
    entity_mut(&mut fp, edges[0]).silk = Some(SilkAttr {
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(fp.silk_f.len(), 1);
    delete_all_entities(&mut state, &mut content, &mut fp);
    assert!(fp.silk_f.is_empty());

    // Hand text in Pads mode, then any non-silk entity in the sketch.
    fp.silk_f.push(hand_text());
    let point = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Point { x: 1.0, y: 1.0 },
    );
    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::add_entity(point),
    )
    .unwrap();
    assert_eq!(fp.silk_f.len(), 1, "hand text wiped by a stale record");
}

#[test]
fn an_emptied_sketch_clears_its_pads_but_a_never_baked_one_keeps_literal_pads() {
    use signex_library::primitive::footprint::Pad;
    use signex_sketch::attr::PadAttr;

    // Never baked: literal pads stay on an empty sketch.
    let (mut fp, _, _) = square();
    fp.sketch.as_mut().unwrap().entities.clear();
    fp.pads.push(Pad {
        number: "L1".into(),
        ..Pad::default()
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert_eq!(
        fp.pads.len(),
        1,
        "literal pad of a never-sketched footprint"
    );

    // Baked pads go when the sketch is emptied.
    let (mut fp, _, plane) = square();
    fp.sketch.as_mut().unwrap().entities.clear();
    let mut pad = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Point { x: 0.0, y: 0.0 },
    );
    pad.pad = Some(PadAttr {
        number: "1".into(),
        size_x_expr: "1mm".into(),
        size_y_expr: "0.5mm".into(),
        ..PadAttr::default()
    });
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);
    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::add_entity(pad),
    )
    .unwrap();
    assert_eq!(fp.pads.len(), 1);
    delete_all_entities(&mut state, &mut content, &mut fp);
    assert!(fp.pads.is_empty(), "stale pad survived");
    assert!(content.pads.is_empty());
}

/// A field bake that fails after the pads were replaced must still leave the
/// sketch owning them, or a later delete-all keeps them as stale pads.
#[test]
fn a_failed_field_bake_on_a_first_bake_still_records_the_pads() {
    use signex_library::primitive::footprint::Pad;
    use signex_sketch::SketchError;
    use signex_sketch::attr::PadAttr;

    let (mut fp, _, plane) = square();
    fp.sketch.as_mut().unwrap().entities.clear();
    fp.pads.push(Pad {
        number: "L1".into(),
        ..Pad::default()
    });
    let mut pad = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Point { x: 0.0, y: 0.0 },
    );
    pad.pad = Some(PadAttr {
        number: "1".into(),
        size_x_expr: "1mm".into(),
        size_y_expr: "0.5mm".into(),
        ..PadAttr::default()
    });
    fp.sketch.as_mut().unwrap().entities.push(pad);
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content =
        crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);

    let sketch = fp.sketch.as_ref().unwrap();
    let resolved = signex_sketch::parameter::resolve(&sketch.parameters).unwrap();
    let out = content.sketch_solver.solve(sketch, &resolved).unwrap();
    assert!(!sketch.was_baked(BakedKind::Pads), "a first-ever bake");

    let failed = super::sketch_bake::bake_solution_with(
        &mut state,
        &mut content,
        &mut fp,
        &resolved,
        out,
        |_, _, _, _| {
            Err(SketchError::ParameterNotFound(
                "injected field-bake failure".into(),
            ))
        },
    );
    assert!(failed.is_err());
    assert_eq!(fp.pads.len(), 1);
    assert_eq!(fp.pads[0].number, "1");
    assert!(
        fp.sketch.as_ref().unwrap().was_baked(BakedKind::Pads),
        "the sketch-baked pads have no record"
    );

    delete_all_entities(&mut state, &mut content, &mut fp);
    assert!(fp.pads.is_empty(), "stale pad survived the delete-all");
}

/// [`square`] drawn on a BodyTop plane, baked once so the sketch set the
/// 3D body outline.
fn baked_body_square() -> (
    Footprint,
    [SketchEntityId; 4],
    FootprintEditorState,
    FootprintContent,
) {
    let (mut fp, edges, _) = square();
    fp.sketch.as_mut().unwrap().planes[0].kind = PlaneKind::BodyTop {
        offset_z_expr: "1mm".into(),
    };
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content = FootprintContent::from_footprint(&fp);
    rebuild(&mut state, &mut content, &mut fp);
    assert!(fp.body_3d.outline.is_some(), "the body profile bakes");
    (fp, edges, state, content)
}

/// Save `fp` and read the saved bytes back.
fn save_and_reload(fp: &Footprint) -> Footprint {
    use signex_library::primitive::footprint::FootprintFile;
    let saved = FootprintFile::from_footprint(fp.clone())
        .to_toml_string()
        .expect("serialise");
    let mut file = FootprintFile::from_toml_str(&saved).expect("reparse");
    file.footprints.remove(0)
}

#[test]
fn opening_the_body_profile_drops_the_outline_from_the_saved_file() {
    let (mut fp, edges, mut state, mut content) = baked_body_square();
    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::DeleteEntity(edges[2]),
    )
    .unwrap();
    let reopened = save_and_reload(&fp);
    assert_eq!(
        reopened.body_3d.outline, None,
        "stale 3D body outline survived Save"
    );
}

#[test]
fn removing_the_body_profile_drops_the_outline_from_the_saved_file() {
    let (mut fp, _, mut state, mut content) = baked_body_square();
    delete_all_entities(&mut state, &mut content, &mut fp);
    let reopened = save_and_reload(&fp);
    assert_eq!(
        reopened.body_3d.outline, None,
        "stale 3D body outline survived Save"
    );
}

/// An outline the sketch did not set (the 3D Body mint from the
/// courtyard) is kept when the BodyTop profile then opens.
#[test]
fn a_courtyard_minted_body_outline_survives_an_open_body_chain() {
    let (mut fp, edges, mut state, mut content) = baked_body_square();
    fp.courtyard = Polygon::new(vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]);
    super::body3d_mint::mint_box_from_courtyard(&mut fp);
    apply_sketch_edit(
        &mut state,
        &mut content,
        &mut fp,
        SketchEdit::DeleteEntity(edges[2]),
    )
    .unwrap();
    let reopened = save_and_reload(&fp);
    assert_eq!(reopened.body_3d.outline, Some(fp.courtyard.clone()));
}
