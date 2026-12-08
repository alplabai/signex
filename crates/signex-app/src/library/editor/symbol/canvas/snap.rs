//! Snap ▾ on the symbol canvas (#3506, mockup row #226). While a point is
//! dragged or drawn it lands on the nearest checked snap target within the
//! grid snap's reach, else on the grid as before. A ring and a tag naming
//! the target mark the point.

use super::*;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

/// How near a target must be to take the point: half the snap grid, the
/// furthest the grid snap moves a coordinate on either axis.
pub(super) const SNAP_TARGET_REACH_MM: f64 = SNAP_GRID_MM / 2.0;
/// Screen radius and line width of the ring (the mockup's 12 px ring).
const RING_RADIUS_PX: f32 = 6.0;
const RING_LINE_PX: f32 = 1.6;
/// The tag sits this far right of and below the snap point.
const TAG_OFFSET: Point = Point::new(12.0, 10.0);
/// Caption-size tag text, its padding, and an estimated glyph advance to
/// size the tag's box (the HUD chip's way, `canvas::draw::hud_tag`).
const TAG_TEXT_PX: f32 = 11.0;
const TAG_PAD: Size = Size::new(6.0, 2.0);
const TAG_CHAR_ADVANCE: f32 = 6.2;

/// What the canvas snaps to, and the colours and words of the snap mark.
#[derive(Clone, Copy)]
pub(super) struct CanvasSnap<'a> {
    targets: state::SymbolSnapTargets,
    i18n: Option<&'a I18n>,
    look: SnapLook,
}

impl Default for CanvasSnap<'_> {
    /// No target pulls, as a canvas built without the editor's targets.
    fn default() -> Self {
        Self {
            targets: state::SymbolSnapTargets::NONE,
            i18n: None,
            look: SnapLook::of(&theme_tokens(ThemeId::GraphiteLight)),
        }
    }
}

/// The mockup's snap mark: an accent ring, and a raised tag with a border
/// and accent text.
#[derive(Debug, Clone, Copy)]
struct SnapLook {
    ring: Color,
    fill: Color,
    edge: Color,
    ink: Color,
}

impl SnapLook {
    fn of(tokens: &ThemeTokens) -> Self {
        let resolved = crate::styles::tokens::resolve(tokens);
        Self {
            ring: crate::styles::ti(tokens.accent),
            fill: resolved.raised,
            edge: crate::styles::ti(tokens.border),
            ink: resolved.accent_text,
        }
    }
}

/// Whether `item` is `selection` or one of its members.
fn carries(selection: &SymbolSelection, item: &SymbolSelection) -> bool {
    selection == item || item_in_selection(selection, item)
}

impl<'a> SymbolCanvas<'a> {
    /// Pull dragged and drawn points onto the checked `targets`, and mark
    /// a snap point in `tokens`' colours, its tag in `i18n`'s words.
    pub fn with_snap_targets(
        mut self,
        targets: state::SymbolSnapTargets,
        i18n: &'a I18n,
        tokens: &ThemeTokens,
    ) -> Self {
        self.snap = CanvasSnap {
            targets,
            i18n: Some(i18n),
            look: SnapLook::of(tokens),
        };
        self
    }

    /// The world point a press or move at screen `(sx, sy)` lands on: the
    /// nearest checked target within reach, else the grid point. Records
    /// the target for the snap mark.
    pub(in crate::library::editor::symbol::canvas) fn snapped(
        &self,
        state: &mut CanvasState,
        sx: f32,
        sy: f32,
        bounds: Rectangle,
    ) -> (f64, f64) {
        let grid = world_for(self, sx, sy, bounds);
        let hit = self.snap_hit(state, world_unsnapped(self, sx, sy, bounds));
        state.snap_hit = hit;
        hit.map_or(grid, |hit| hit.at)
    }

    /// The target that takes the point at `at`. Only a drag or a drawing
    /// tool snaps to targets; a drag's own pins and graphics never pull it.
    fn snap_hit(&self, gesture: &CanvasState, at: (f64, f64)) -> Option<state::SnapHit> {
        let dragging = gesture.dragging || gesture.dragging_handle.is_some();
        if !dragging && self.tool == SymbolTool::Select {
            return None;
        }
        let handle = gesture.dragging_handle.map(|(idx, _)| idx);
        let carried = gesture.dragging.then_some(self.selected.as_ref()).flatten();
        let pin = |idx: usize| carried.is_some_and(|sel| carries(sel, &SymbolSelection::Pin(idx)));
        let graphic = |idx: usize| {
            handle == Some(idx)
                || carried.is_some_and(|sel| carries(sel, &SymbolSelection::Graphic(idx)))
        };
        state::nearest_snap_target(
            self.symbol,
            self.view,
            self.snap.targets,
            at,
            SNAP_TARGET_REACH_MM,
            &state::SnapSkip {
                pin: &pin,
                graphic: &graphic,
            },
        )
    }

    /// The ring at the snap point and the tag naming its target.
    pub(in crate::library::editor::symbol::canvas) fn draw_snap_mark(
        &self,
        frame: &mut canvas::Frame,
        gesture: &CanvasState,
    ) {
        let Some(hit) = gesture.snap_hit else {
            return;
        };
        let cam = self.camera;
        let at = Point::new(
            cam.offset.x + hit.at.0 as f32 * cam.scale,
            cam.offset.y - hit.at.1 as f32 * cam.scale,
        );
        let look = self.snap.look;
        frame.stroke(
            &canvas::Path::circle(at, RING_RADIUS_PX),
            canvas::Stroke::default()
                .with_color(look.ring)
                .with_width(RING_LINE_PX),
        );
        let Some(tag) = self.snap.i18n.and_then(|i18n| hit.tag(self.symbol, i18n)) else {
            return;
        };
        let label = tag.into_string();
        let size = Size::new(
            label.chars().count() as f32 * TAG_CHAR_ADVANCE + 2.0 * TAG_PAD.width,
            TAG_TEXT_PX + 2.0 * TAG_PAD.height + 2.0,
        );
        let area = frame.size();
        // Kept on the canvas: a tag that would pass the right or bottom
        // edge sits left of or above the point.
        let x = if at.x + TAG_OFFSET.x + size.width > area.width {
            at.x - TAG_OFFSET.x - size.width
        } else {
            at.x + TAG_OFFSET.x
        };
        let y = if at.y + TAG_OFFSET.y + size.height > area.height {
            at.y - TAG_OFFSET.y - size.height
        } else {
            at.y + TAG_OFFSET.y
        };
        let corner = Point::new(x, y);
        let card = canvas::Path::rectangle(corner, size);
        frame.fill(&card, look.fill);
        frame.stroke(
            &card,
            canvas::Stroke::default()
                .with_color(look.edge)
                .with_width(1.0),
        );
        frame.fill_text(canvas::Text {
            content: label,
            position: Point::new(corner.x + TAG_PAD.width, corner.y + TAG_PAD.height),
            color: look.ink,
            size: iced::Pixels(TAG_TEXT_PX),
            ..canvas::Text::default()
        });
    }
}
