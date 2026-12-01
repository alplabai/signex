//! Footprints not fitted in the shown variant (#3152, laptop call Q6), drawn
//! in the project's not-fitted style (#3393), as the sheets draw the part.
//! By default (Grey + cross) their pads and drawings draw faint, as copper
//! off the active layer does, and a cross in the DRC error colour runs corner
//! to corner over their pads (#1294). Hidden and Outline leave the pads and
//! drawings out (Hidden its texts too); Outline marks the pads' box with a
//! dashed frame, Fitted, marked with a solid one, Normal + Δ with a small
//! triangle at its top right corner. Which footprints are not fitted is the
//! app's decision; this module only draws them. Rule:
//! `docs/RENDERING_RULES.md`, "pcb-not-fitted".

use std::collections::HashSet;

use signex_gfx::primitive::line::LineSegment;
use signex_gfx::scene::Scene;
use signex_gfx::style::ColorSlot;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::schematic::{NotFittedBadge, NotFittedStyle};
use uuid::Uuid;

use super::graphics::GraphicInput;
use super::layer_view::{Emphasis, footprint_pads};
use super::{PadInput, PcbLayerView, PcbSnapshot};
use crate::theme::ResolvedTheme;

/// Room between the pads and the cross's ends, mm.
const MARGIN_MM: f32 = 0.25;
/// Width of the cross's strokes, mm.
const STROKE_MM: f32 = 0.2;
/// Side of the Δ mark, mm.
const DELTA_MM: f32 = 1.0;

/// What a not-fitted footprint's style draws over the box around its pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotFittedMark {
    /// Corner to corner (Cross, Grey + cross).
    Cross,
    /// A dashed frame where the footprint was (Outline).
    DashedBox,
    /// A solid frame (Fitted, marked).
    Frame,
    /// A small triangle at the box's top right corner (Normal + Δ).
    Delta,
}

impl NotFittedMark {
    /// The mark `style` draws; none for Hidden and Greyed.
    #[must_use]
    pub fn of(style: NotFittedStyle) -> Option<Self> {
        if style.crosses() {
            Some(Self::Cross)
        } else if style.outlines() {
            Some(Self::DashedBox)
        } else {
            style.badge().map(|badge| match badge {
                NotFittedBadge::NotFitted => Self::Frame,
                NotFittedBadge::Delta => Self::Delta,
            })
        }
    }
}

/// The mark over one not-fitted footprint: the box around its pads, in
/// board mm, and what is drawn on it.
#[derive(Clone, Debug, PartialEq)]
pub struct NotFittedInput {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub mark: NotFittedMark,
}

impl PcbSnapshot {
    /// The snapshot of `board` as `view` shows it, with the footprints
    /// `not_fitted` (by uuid) drawn faint under a cross.
    pub fn from_board_fitted(
        board: &PcbBoard,
        view: &PcbLayerView,
        not_fitted: &HashSet<Uuid>,
    ) -> Self {
        Self::from_board_fitted_in(board, view, not_fitted, NotFittedStyle::default())
    }

    /// [`Self::from_board_fitted`] with the footprints `not_fitted` drawn in
    /// the project's `style` (#3393).
    pub fn from_board_fitted_in(
        board: &PcbBoard,
        view: &PcbLayerView,
        not_fitted: &HashSet<Uuid>,
        style: NotFittedStyle,
    ) -> Self {
        Self::from_board_filtered(board, Some(view), not_fitted, style)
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

/// The marks `style` sets on the footprints of `board` named in
/// `not_fitted`, in board order. A footprint without pads gets none, and a
/// style without a mark none at all.
pub(super) fn marks(
    board: &PcbBoard,
    not_fitted: &HashSet<Uuid>,
    style: NotFittedStyle,
) -> Vec<NotFittedInput> {
    let Some(mark) = NotFittedMark::of(style).filter(|_| !not_fitted.is_empty()) else {
        return Vec::new();
    };
    board
        .footprints
        .iter()
        .filter(|footprint| not_fitted.contains(&footprint.uuid))
        .filter_map(|footprint| mark_of(footprint, mark))
        .collect()
}

/// `mark` over `footprint`: the box around every one of its pads, whatever
/// layer the view hides, widened by [`MARGIN_MM`].
fn mark_of(footprint: &Footprint, mark: NotFittedMark) -> Option<NotFittedInput> {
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
        mark,
    })
}

/// The strokes of each mark, in the overlay over the copper: the cross and
/// the frames in the DRC error colour, the Δ in the selection colour.
pub(super) fn emit(marks: &[NotFittedInput], theme: &ResolvedTheme, scene: &mut Scene) {
    let error = theme.color(ColorSlot::DrcError);
    for input in marks {
        let (min, max) = (input.min, input.max);
        let frame = [
            (min, [max[0], min[1]]),
            ([max[0], min[1]], max),
            (max, [min[0], max[1]]),
            ([min[0], max[1]], min),
        ];
        let (strokes, style, color): (Vec<_>, u32, [f32; 4]) = match input.mark {
            NotFittedMark::Cross => (
                vec![(min, max), ([min[0], max[1]], [max[0], min[1]])],
                0,
                error,
            ),
            NotFittedMark::DashedBox => (frame.to_vec(), LineSegment::STYLE_DASHED, error),
            NotFittedMark::Frame => (frame.to_vec(), 0, error),
            NotFittedMark::Delta => {
                // Board y grows down: the apex is above the base.
                let (x, y) = (max[0], min[1]);
                let left = [x, y];
                let right = [x + DELTA_MM, y];
                let apex = [x + DELTA_MM / 2.0, y - DELTA_MM];
                (
                    vec![(left, right), (right, apex), (apex, left)],
                    0,
                    theme.color(ColorSlot::Selection),
                )
            }
        };
        for (p0, p1) in strokes {
            scene.overlay_lines.push(LineSegment {
                p0,
                p1,
                width: STROKE_MM,
                color,
                style,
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

    /// #3393: the board draws R1, not fitted, in each of the project's
    /// styles; R2 draws as before in every one.
    #[test]
    fn each_not_fitted_style_draws_its_look_on_the_board() {
        let board = board();
        let view = PcbLayerView::default();
        let r1 = board.footprints[0].uuid;
        let left_out = HashSet::from([r1]);
        let theme = ResolvedTheme::from_theme_id(ThemeId::GraphiteLight);
        let all = PcbSnapshot::from_board_fitted(&board, &view, &HashSet::new());
        let dimmed = |pads: &[PadInput]| pads.iter().filter(|p| p.dimmed).count();
        let lines = |snapshot: &PcbSnapshot| {
            let mut scene = Scene::default();
            emit(&snapshot.not_fitted, &theme, &mut scene);
            scene.overlay_lines
        };
        for style in NotFittedStyle::ALL {
            let drawn = PcbSnapshot::from_board_fitted_in(&board, &view, &left_out, style);
            let pads = if style.draws_body() {
                all.pads.len()
            } else {
                all.pads.len() - 2
            };
            assert_eq!(drawn.pads.len(), pads, "{style:?}: R1's pads");
            let faint = if style.greys() { 2 } else { 0 };
            assert_eq!(dimmed(&drawn.pads), faint, "{style:?}");
            let marks = lines(&drawn);
            let dashed = marks.iter().filter(|line| line.is_dashed()).count();
            let (count, dashes) = match style {
                NotFittedStyle::Hidden | NotFittedStyle::Greyed => (0, 0),
                NotFittedStyle::Cross | NotFittedStyle::GreyCross => (2, 0),
                NotFittedStyle::Outline => (4, 4),
                // A solid frame.
                NotFittedStyle::Marked => (4, 0),
                // A triangle.
                NotFittedStyle::Delta => (3, 0),
            };
            assert_eq!(marks.len(), count, "{style:?}");
            assert_eq!(dashed, dashes, "{style:?}");
        }
        let delta =
            PcbSnapshot::from_board_fitted_in(&board, &view, &left_out, NotFittedStyle::Delta);
        let accent = theme.color(ColorSlot::Selection);
        assert!(lines(&delta).iter().all(|line| line.color == accent));
    }
}
