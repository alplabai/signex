//! The role of a whole closed profile (mockup row 190). A profile takes the
//! Pad role through a centre Point with a custom shape traced from the loop;
//! any other role is set on every edge and releases that pad. Each pick is
//! one undo step. Rules: `docs/FOOTPRINT_SKETCH.md`, "Roles".

use signex_bake::closed_profiles::{ClosedProfile, profile_of, profile_pad};
use signex_bake::profile::trace_closed_profile;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;
use signex_types::sketch::SketchAction;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_conflict::mutate_solve_or_revert;
use crate::library::editor::footprint::sketch_dispatch::{
    apply_sketch_edit_with_warnings, report_solve_failure, set_entity_role,
};
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::library::messages::{FootprintEditorMsg, RoleTag};

/// The Role picker on one line or arc speaks for its profile: Pad makes the
/// loop a pad, and another role on a pad's loop releases the pad.
pub(in crate::library::editor::footprint::updates) fn route_role_pick(
    editor: &mut FootprintDocument,
    msg: FootprintEditorMsg,
) -> FootprintEditorMsg {
    let FootprintEditorMsg::SketchSetRole { id, role } = msg else {
        return msg;
    };
    let Some(sketch) = editor.primitive().sketch.as_ref() else {
        return msg;
    };
    let is_edge = sketch
        .entities
        .iter()
        .any(|e| e.id == id && matches!(e.kind, EntityKind::Line { .. } | EntityKind::Arc { .. }));
    if !is_edge {
        return msg;
    }
    if role == RoleTag::Pad {
        // Minting goes through the row's path, which clears the edge roles.
        // Everything else (a pad to select, a refusal to say) is the tool's.
        let mints = profile_of(sketch, id)
            .is_some_and(|profile| profile_pad(sketch, &profile).is_none())
            && can_mint_pad(editor, id);
        if mints {
            return FootprintEditorMsg::SketchProfileRolePicked { seed: id, role };
        }
        editor.gui.state.selected_sketch = Some(id);
        return FootprintEditorMsg::SketchMakePadFromProfile;
    }
    let is_pad_loop =
        profile_of(sketch, id).is_some_and(|profile| profile_pad(sketch, &profile).is_some());
    if is_pad_loop {
        return FootprintEditorMsg::SketchProfileRolePicked { seed: id, role };
    }
    msg
}

pub(in crate::library::editor::footprint::updates) fn apply(
    editor: &mut FootprintDocument,
    seed: SketchEntityId,
    role: RoleTag,
) {
    editor.record_edit(None, |editor| {
        let before = editor.primitive().sketch.clone();
        set_profile_role(editor, seed, role);
        let changed = editor.primitive().sketch != before;
        if changed {
            editor.mark_dirty();
        }
        changed
    });
    editor.gui.canvas_cache.clear();
}

/// The Name field of a profile's Bake as: Pad row (mockup row 219): the pad
/// of the profile through `seed` takes `name`. Typing coalesces into one
/// undo step; the name is not baked, so nothing re-solves.
pub(in crate::library::editor::footprint::updates) fn set_pad_name(
    editor: &mut FootprintDocument,
    seed: SketchEntityId,
    name: String,
) {
    let Some(centre) = editor.primitive().sketch.as_ref().and_then(|sketch| {
        let profile = profile_of(sketch, seed)?;
        profile_pad(sketch, &profile).map(|entity| entity.id)
    }) else {
        return;
    };
    editor.record_edit(Some(("pad_name", seed.0.as_u128())), |editor| {
        let attr = editor
            .primitive_mut()
            .sketch
            .as_mut()
            .and_then(|sketch| sketch.entities.iter_mut().find(|e| e.id == centre))
            .and_then(|entity| entity.pad.as_mut());
        let Some(attr) = attr.filter(|attr| attr.name != name) else {
            return false;
        };
        attr.name = name;
        editor.mark_dirty();
        true
    });
}

fn set_profile_role(editor: &mut FootprintDocument, seed: SketchEntityId, role: RoleTag) {
    let Some(sketch) = editor.primitive().sketch.as_ref() else {
        return;
    };
    let Some(profile) = profile_of(sketch, seed) else {
        return;
    };
    let pad = profile_pad(sketch, &profile).map(|entity| entity.id);
    if role == RoleTag::Pad {
        // A circle has no loop to trace: see decisions on #2835.
        let can_mint = !profile.is_circle(sketch) && can_mint_pad(editor, profile.seed);
        if pad.is_none() && can_mint {
            make_pad(editor, &profile);
        }
        return;
    }
    if let Some(centre) = pad {
        editor.with_parts(|state, content, fp| {
            apply_sketch_edit_with_warnings(state, content, fp, SketchEdit::DeleteEntity(centre));
        });
    }
    let solved = editor.with_parts(|state, content, fp| {
        mutate_solve_or_revert(state, content, fp, |fp| {
            for &edge in &profile.edges {
                set_entity_role(fp, edge, role);
            }
        })
    });
    if let Err(error) = &solved {
        editor.with_parts(|state, _, _| report_solve_failure(state, error));
    }
}

/// Whether the mint will succeed, asked before [`make_pad`] clears the roles:
/// this host has pads and the loop through `seed` traces to a real shape.
fn can_mint_pad(editor: &FootprintDocument, seed: SketchEntityId) -> bool {
    let (Some(solve), Some(sketch)) = (
        editor.draft.content.last_solve.as_ref(),
        editor.primitive().sketch.as_ref(),
    ) else {
        return false;
    };
    editor
        .gui
        .state
        .sketch_host()
        .offers(SketchAction::MakePadFromProfile)
        && trace_closed_profile(sketch, solve, seed).is_ok_and(|vertices| vertices.len() >= 3)
}

/// Clear the loop's edge roles and mint its pad.
fn make_pad(editor: &mut FootprintDocument, profile: &ClosedProfile) {
    editor.with_parts(|_, _, fp| {
        for &edge in &profile.edges {
            set_entity_role(fp, edge, RoleTag::Unassigned);
        }
    });
    editor.gui.state.selected_sketch = Some(profile.seed);
    editor.gui.state.selected_sketch_secondary = None;
    editor.gui.state.selected_sketch_extra.clear();
    super::pad_bridge::make_pad_from_profile(editor);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_library::primitive::footprint::PadShape as LibPadShape;
    use signex_library::{Footprint, FootprintFile};
    use signex_sketch::Solver;
    use signex_sketch::attr::CourtyardAttr;
    use signex_sketch::entity::Entity;
    use signex_sketch::parameter::resolve;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    use signex_sketch::sketch::SketchData;

    use super::*;
    use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;

    /// A footprint whose sketch is one closed square, solved once.
    fn square() -> (FootprintDocument, Vec<SketchEntityId>) {
        let plane = PlaneId::new();
        let mut sketch = SketchData::default();
        sketch.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        let mut add = |kind| {
            let id = SketchEntityId::new();
            sketch.entities.push(Entity::new(id, plane, kind));
            id
        };
        let corners = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];
        let p: Vec<_> = corners
            .iter()
            .map(|&(x, y)| add(EntityKind::Point { x, y }))
            .collect();
        let edges: Vec<_> = (0..4)
            .map(|i| {
                add(EntityKind::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
            })
            .collect();
        let params = resolve(&sketch.parameters).unwrap();
        let solve = Solver::default().solve(&sketch, &params).unwrap();
        let mut fp = Footprint::empty("t");
        fp.sketch = Some(sketch);
        let mut editor =
            FootprintDocument::new(PathBuf::from("t.snxfpt"), FootprintFile::from_footprint(fp));
        editor.draft.content.last_solve = Some(solve);
        (editor, edges)
    }

    fn pick(editor: &mut FootprintDocument, seed: SketchEntityId, role: RoleTag) {
        apply_footprint_primitive_edit(
            editor,
            FootprintEditorMsg::SketchProfileRolePicked { seed, role },
        );
    }

    /// DECISIONS 2026-11-22, mockup row 190: a closed profile can take the
    /// Pad role in one undo step. Mockup row 219: a plain rectangle bakes
    /// as a standard Rect pad, not a custom one.
    #[test]
    fn a_closed_profile_takes_the_pad_role_and_a_plain_rectangle_bakes_as_rect() {
        let (mut editor, edges) = square();
        let before = editor.primitive().sketch.clone();

        pick(&mut editor, edges[1], RoleTag::Pad);

        let pads = &editor.primitive().pads;
        assert_eq!(pads.len(), 1);
        assert!(matches!(pads[0].shape, LibPadShape::Rect));
        assert_eq!(pads[0].position, [1.0, 1.0]);
        assert!(editor.undo(), "one undo step");
        assert_eq!(editor.primitive().sketch, before);
        assert!(!editor.draft.history.can_undo(), "and only one");
    }

    #[test]
    fn picking_pad_again_on_another_edge_does_not_mint_a_second_pad() {
        let (mut editor, edges) = square();
        pick(&mut editor, edges[0], RoleTag::Pad);

        apply_footprint_primitive_edit(
            &mut editor,
            FootprintEditorMsg::SketchSetRole {
                id: edges[2],
                role: RoleTag::Pad,
            },
        );

        assert_eq!(editor.primitive().pads.len(), 1);
    }

    #[test]
    fn another_role_on_a_pad_profile_releases_the_pad_and_tags_every_edge() {
        let (mut editor, edges) = square();
        pick(&mut editor, edges[0], RoleTag::Pad);

        pick(&mut editor, edges[0], RoleTag::Courtyard);

        assert!(editor.primitive().pads.is_empty());
        let sketch = editor.primitive().sketch.as_ref().unwrap();
        assert!(sketch.entities.iter().all(|e| e.pad.is_none()));
        for id in &edges {
            let edge = sketch.entities.iter().find(|e| e.id == *id).unwrap();
            assert_eq!(edge.courtyard, Some(CourtyardAttr {}));
        }
    }

    /// `docs/FOOTPRINT_SKETCH.md`, Roles: Pad on one edge does what the row
    /// does, so the loop's old role goes with it.
    #[test]
    fn pad_picked_on_one_edge_clears_the_role_of_the_whole_loop() {
        let (mut editor, edges) = square();
        pick(&mut editor, edges[0], RoleTag::Courtyard);
        let steps = editor.draft.history.undo_len();
        let before = editor.primitive().sketch.clone();

        apply_footprint_primitive_edit(
            &mut editor,
            FootprintEditorMsg::SketchSetRole {
                id: edges[2],
                role: RoleTag::Pad,
            },
        );

        assert_eq!(editor.primitive().pads.len(), 1);
        let sketch = editor.primitive().sketch.as_ref().unwrap();
        for id in &edges {
            let edge = sketch.entities.iter().find(|e| e.id == *id).unwrap();
            assert_eq!(edge.courtyard, None, "{id:?} keeps no courtyard");
        }
        assert_eq!(editor.draft.history.undo_len(), steps + 1, "one undo step");
        assert!(editor.undo());
        assert_eq!(editor.primitive().sketch, before);
    }

    /// A forked loop is no profile, so the menu path refuses it too rather
    /// than minting a pad from whichever edge happened to close it.
    #[test]
    fn a_forked_loop_mints_no_pad_from_any_edge() {
        let (mut editor, edges) = square();
        let sketch = editor.primitive_mut().sketch.as_mut().unwrap();
        let plane = sketch.planes[0].id;
        let EntityKind::Line { start: fork, .. } = sketch
            .entities
            .iter()
            .find(|e| e.id == edges[0])
            .unwrap()
            .kind
        else {
            unreachable!("a square edge is a line");
        };
        let tip = SketchEntityId::new();
        sketch.entities.push(Entity::new(
            tip,
            plane,
            EntityKind::Point { x: -1.0, y: -1.0 },
        ));
        sketch.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line {
                start: fork,
                end: tip,
            },
        ));
        let solved = {
            let sketch = editor.primitive().sketch.as_ref().unwrap();
            let params = resolve(&sketch.parameters).unwrap();
            Solver::default().solve(sketch, &params).unwrap()
        };
        editor.draft.content.last_solve = Some(solved);

        for id in &edges {
            apply_footprint_primitive_edit(
                &mut editor,
                FootprintEditorMsg::SketchSetRole {
                    id: *id,
                    role: RoleTag::Pad,
                },
            );
        }

        assert!(editor.primitive().pads.is_empty());
    }

    /// A board sketch editor over the rectangle and slot fixture, solved.
    fn board() -> (
        FootprintDocument,
        crate::library::editor::footprint::sketch_mode::roles::fixtures::RectAndSlot,
    ) {
        use crate::library::editor::footprint::BoardBackdrop;
        use crate::library::editor::footprint::sketch_mode::roles::fixtures::rect_and_slot;
        let f = rect_and_slot();
        let mut fp = Footprint::empty("board");
        fp.sketch = Some(f.sketch.clone());
        let mut editor =
            FootprintDocument::new(PathBuf::from("b.snxpcb"), FootprintFile::from_footprint(fp));
        editor.gui.state.board_backdrop = Some(std::sync::Arc::new(BoardBackdrop::default()));
        editor.draft.content.last_solve = Some(f.solve.clone());
        (editor, f)
    }

    /// DECISIONS 2026-11-24, mockup row 179: a Bake as pick on a board
    /// tags every edge of the profile, in one undo step.
    #[test]
    fn a_board_bake_as_pick_tags_the_profile_in_one_undo_step() {
        let (mut editor, f) = board();
        let before = editor.primitive().sketch.clone();
        let steps = editor.draft.history.undo_len();

        pick(&mut editor, f.rect[0], RoleTag::Keepout);

        let sketch = editor.primitive().sketch.as_ref().unwrap();
        for id in &f.rect {
            let edge = sketch.entities.iter().find(|e| e.id == *id).unwrap();
            assert!(edge.keepout.is_some(), "{id:?} is a keepout");
        }
        for id in &f.slot {
            let edge = sketch.entities.iter().find(|e| e.id == *id).unwrap();
            assert!(edge.keepout.is_none(), "the slot keeps its role");
        }
        assert_eq!(editor.draft.history.undo_len(), steps + 1, "one undo step");
        assert!(editor.undo());
        assert_eq!(editor.primitive().sketch, before);
    }

    #[test]
    fn slot_picked_on_a_board_slot_profile_tags_all_four_edges() {
        let (mut editor, f) = board();

        pick(&mut editor, f.slot[1], RoleTag::Slot);

        let sketch = editor.primitive().sketch.as_ref().unwrap();
        for id in &f.slot {
            let edge = sketch.entities.iter().find(|e| e.id == *id).unwrap();
            assert!(edge.board_slot.is_some(), "{id:?} is a slot edge");
        }
        assert!(editor.primitive().pads.is_empty(), "a board mints no pad");
    }

    /// DECISIONS 2026-11-22, mockup row 190: a Point stays a simple pad.
    #[test]
    fn a_point_still_takes_the_pad_role_as_a_simple_pad() {
        let (mut editor, _) = square();
        let point = editor.primitive().sketch.as_ref().unwrap().entities[0].id;

        apply_footprint_primitive_edit(
            &mut editor,
            FootprintEditorMsg::SketchSetRole {
                id: point,
                role: RoleTag::Pad,
            },
        );

        let pads = &editor.primitive().pads;
        assert_eq!(pads.len(), 1);
        assert!(matches!(pads[0].shape, LibPadShape::Rect));
    }

    /// Mockup row 219: a profile pad takes a name beside its number; typing
    /// it is one undo step and the baked pad is untouched.
    #[test]
    fn a_profile_pad_takes_a_name_in_one_undo_step() {
        let (mut editor, edges) = square();
        pick(&mut editor, edges[0], RoleTag::Pad);
        let pads = editor.primitive().pads.clone();
        let steps = editor.draft.history.undo_len();

        for name in ["G", "GN", "GND"] {
            apply_footprint_primitive_edit(
                &mut editor,
                FootprintEditorMsg::SketchProfilePadNameEdited {
                    seed: edges[1],
                    name: name.into(),
                },
            );
        }

        let sketch = editor.primitive().sketch.as_ref().unwrap();
        let named = sketch.entities.iter().find_map(|e| e.pad.as_ref()).unwrap();
        assert_eq!(named.name, "GND");
        assert!(sketch.has_pad_name());
        assert_eq!(editor.primitive().pads, pads, "the name is not baked");
        assert_eq!(
            editor.draft.history.undo_len(),
            steps + 1,
            "typing is one step"
        );
        assert!(editor.undo());
        let sketch = editor.primitive().sketch.as_ref().unwrap();
        assert!(!sketch.has_pad_name());
    }
}
