//! Footprints not fitted in the shown variant (#3152, laptop call Q6): their
//! pads and drawings draw faint, as copper off the active layer does, and a
//! cross in the DRC error colour runs corner to corner over their pads, as a
//! sheet greys a not-fitted part and crosses it out (#1294). Which footprints
//! are not fitted is the app's decision; this module only draws them. Rule:
//! `docs/RENDERING_RULES.md`, "pcb-not-fitted".

use std::collections::HashSet;

use signex_gfx::primitive::line::LineSegment;
use signex_gfx::scene::Scene;
use signex_gfx::style::ColorSlot;
use signex_types::pcb::{Footprint, PcbBoard};
use uuid::Uuid;

use super::graphics::GraphicInput;
use super::layer_view::{Emphasis, footprint_pads};
use super::{PadInput, PcbLayerView, PcbSnapshot};
use crate::theme::ResolvedTheme;

/// Room between the pads and the cross's ends, mm.
const MARGIN_MM: f32 = 0.25;
/// Width of the cross's strokes, mm.
const STROKE_MM: f32 = 0.2;

/// The cross over one not-fitted footprint: the box around its pads, in
/// board mm, which the cross runs corner to corner.
#[derive(Clone, Debug, PartialEq)]
pub struct NotFittedInput {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl PcbSnapshot {
    /// The snapshot of `board` as `view` shows it, with the footprints
    /// `not_fitted` (by uuid) drawn faint under a cross.
    pub fn from_board_fitted(
        board: &PcbBoard,
        view: &PcbLayerView,
        not_fitted: &HashSet<Uuid>,
    ) -> Self {
        Self::from_board_filtered(board, Some(view), not_fitted)
    }
}

/// Draw `pads`, a not-fitted footprint's, faint and under the rest.
pub(super) fn dim_pads(pads: &mut [(Emphasis, PadInput)]) {
    for (how, pad) in pads {
        *how = Emphasis::Dimmed;
        pad.dimmed = true;
    }
}

/// Draw `graphics`, a not-fitted footprint's drawings, faint.
pub(super) fn dim_graphics(graphics: &mut [GraphicInput]) {
    for graphic in graphics {
        graphic.dimmed = true;
    }
}

/// The crosses of the footprints of `board` named in `not_fitted`, in board
/// order. A footprint without pads gets none.
pub(super) fn crosses(board: &PcbBoard, not_fitted: &HashSet<Uuid>) -> Vec<NotFittedInput> {
    if not_fitted.is_empty() {
        return Vec::new();
    }
    board
        .footprints
        .iter()
        .filter(|footprint| not_fitted.contains(&footprint.uuid))
        .filter_map(cross_of)
        .collect()
}

/// The cross over `footprint`: the box around every one of its pads,
/// whatever layer the view hides, widened by [`MARGIN_MM`].
fn cross_of(footprint: &Footprint) -> Option<NotFittedInput> {
    let pads = footprint_pads(footprint, None);
    let mut points = pads.iter().flat_map(|(_, pad)| pad.outline.iter());
    let first = *points.next()?;
    let (min, max) = points.fold((first, first), |(min, max), p| {
        (
            [min[0].min(p[0]), min[1].min(p[1])],
            [max[0].max(p[0]), max[1].max(p[1])],
        )
    });
    Some(NotFittedInput {
        min: [min[0] - MARGIN_MM, min[1] - MARGIN_MM],
        max: [max[0] + MARGIN_MM, max[1] + MARGIN_MM],
    })
}

/// The two strokes of each cross, in the overlay over the copper.
pub(super) fn emit(crosses: &[NotFittedInput], theme: &ResolvedTheme, scene: &mut Scene) {
    let color = theme.color(ColorSlot::DrcError);
    for cross in crosses {
        let strokes = [
            (cross.min, cross.max),
            ([cross.min[0], cross.max[1]], [cross.max[0], cross.min[1]]),
        ];
        for (p0, p1) in strokes {
            scene.overlay_lines.push(LineSegment {
                p0,
                p1,
                width: STROKE_MM,
                color,
                style: 0,
                _pad: 0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::ThemeId;

    /// R1 at x 0 and R2 at x 20, two SMD pads each, on Top Copper.
    fn board() -> PcbBoard {
        let footprint = |uuid: &str, reference: &str, x: f64| {
            format!(
                r#"{{
                  "uuid": "{uuid}", "reference": "{reference}", "value": "",
                  "footprint_id": "", "position": {{"x": {x}, "y": 10.0}}, "rotation": 0.0,
                  "layer": "TopCopper", "locked": false,
                  "pads": [
                    {{ "uuid": "{uuid}", "number": "1", "pad_type": "smd", "shape": "rect",
                       "position": {{"x": -1.0, "y": 0.0}}, "size": {{"x": 1.0, "y": 1.0}},
                       "drill": null, "layers": ["TopCopper"], "net": null, "roundrect_ratio": 0.0 }},
                    {{ "uuid": "{uuid}", "number": "2", "pad_type": "smd", "shape": "rect",
                       "position": {{"x": 1.0, "y": 0.0}}, "size": {{"x": 1.0, "y": 1.0}},
                       "drill": null, "layers": ["TopCopper"], "net": null, "roundrect_ratio": 0.0 }}
                  ],
                  "graphics": [], "properties": []
                }}"#
            )
        };
        let footprints = format!(
            "[{}, {}]",
            footprint("8e98ba95-1d0f-4d9f-84e0-27ddf90e10b1", "R1", 0.0),
            footprint("8e98ba95-1d0f-4d9f-84e0-27ddf90e10b2", "R2", 20.0),
        );
        let mut board: PcbBoard = serde_json::from_str(
            r#"{
              "uuid": "8d15b2f9-8f86-41d7-9ec4-0f54a4f3a651", "version": 1,
              "generator": "test", "thickness": 1.6, "outline": [],
              "layers": [
                { "id": 0, "name": "TopCopper", "layer_type": "signal" },
                { "id": 31, "name": "BottomCopper", "layer_type": "signal" }
              ],
              "setup": null, "nets": [], "footprints": [],
              "segments": [], "vias": [], "zones": [], "graphics": [], "texts": []
            }"#,
        )
        .expect("a board");
        board.footprints = serde_json::from_str(&footprints).expect("two footprints");
        board
    }

    /// The footprint left out draws its pads faint under one cross, over
    /// its own pads; the other footprint draws as before.
    #[test]
    fn a_not_fitted_footprint_draws_faint_under_a_cross() {
        let board = board();
        let view = PcbLayerView::default();
        let r1 = board.footprints[0].uuid;
        let all = PcbSnapshot::from_board_fitted(&board, &view, &HashSet::new());
        assert!(all.not_fitted.is_empty());
        assert!(all.pads.iter().all(|p| !p.dimmed));

        let left_out = PcbSnapshot::from_board_fitted(&board, &view, &HashSet::from([r1]));
        assert_eq!(left_out.not_fitted.len(), 1);
        let cross = &left_out.not_fitted[0];
        assert!(
            cross.min[0] < -1.5 && cross.max[0] > 1.5 && cross.max[0] < 10.0,
            "the cross is over R1's pads: {cross:?}"
        );
        let dimmed = |pads: &[PadInput]| pads.iter().filter(|p| p.dimmed).count();
        assert_eq!(dimmed(&left_out.pads), 2, "R1's two pads");
        assert_eq!(left_out.pads.len(), all.pads.len(), "nothing is hidden");
    }

    /// The cross is two strokes in the overlay, in the DRC error colour.
    #[test]
    fn the_cross_is_two_strokes_in_the_overlay() {
        let board = board();
        let r2 = board.footprints[1].uuid;
        let snapshot =
            PcbSnapshot::from_board_fitted(&board, &PcbLayerView::default(), &HashSet::from([r2]));
        let theme = ResolvedTheme::from_theme_id(ThemeId::GraphiteLight);
        let mut scene = Scene::default();
        emit(&snapshot.not_fitted, &theme, &mut scene);
        assert_eq!(scene.overlay_lines.len(), 2);
        let error = theme.color(ColorSlot::DrcError);
        assert!(scene.overlay_lines.iter().all(|line| line.color == error));
    }
}
