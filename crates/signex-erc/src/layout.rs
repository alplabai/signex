//! Where a sheet's objects sit as drawn (#3665): symbol bodies, label and
//! part text boxes, the frame's inner border and the title block, in world
//! mm (Y down).
//!
//! Plain numbers only. This crate has no fonts or templates: the caller
//! measures them (`signex_output::erc_layout::sheet_layout`, shared by Run
//! ERC and `signex-batch erc`) and hands them in through
//! [`crate::ProjectErcInput::layouts`]. An empty layout gives a layout rule
//! nothing to check.

use std::collections::BTreeMap;

use signex_types::schematic::{Aabb, Point, SelectedItem, SelectedKind};
use uuid::Uuid;

/// Which text of its owner a text box is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LayoutText {
    /// A label's own text (net, global, hierarchical or power label).
    Label,
    /// A placed part's reference designator field.
    Reference,
    /// A placed part's value field.
    Value,
    /// One shown parameter text of a placed part (#4070), by the text's own
    /// id; its owner is the part, as for the reference and value.
    Parameter(Uuid),
}

/// One sheet's layout, as drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetLayout {
    /// Each symbol's body box by symbol uuid; a symbol that draws no body
    /// (or has no library body) has none.
    pub symbol_bodies: BTreeMap<Uuid, Aabb>,
    /// Each visible text's box by its owner's uuid and which text it is.
    pub text_boxes: BTreeMap<(Uuid, LayoutText), Aabb>,
    /// The frame's inner border; `None` when the sheet draws no border or
    /// the run cannot read its template.
    pub inner_border: Option<Aabb>,
    /// The title block; `None` when the sheet shows no title block or the
    /// run cannot read its template.
    pub title_block: Option<Aabb>,
}

/// An object the sheet-border test checks (#3665, #3845): a symbol body, a
/// wire or a label's text box, with the box it is checked by. ERC's
/// `object_outside_border` and the canvas's off-sheet cue both read these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderObject {
    /// The object, as a click selects it.
    pub item: SelectedItem,
    /// The box it is checked by. A wire's is the box of its two ends: both
    /// ends lie inside a border exactly when that box does.
    pub bounds: Aabb,
}

impl BorderObject {
    /// Whether any of it lies outside `border`, its edge included as inside.
    #[must_use]
    pub fn is_outside(&self, border: &Aabb) -> bool {
        !border.holds_box(&self.bounds)
    }

    /// The object moved by `(dx, dy)` mm.
    #[must_use]
    pub fn shifted(&self, dx: f64, dy: f64) -> Self {
        let b = self.bounds;
        Self {
            item: self.item,
            bounds: Aabb {
                min_x: b.min_x + dx,
                min_y: b.min_y + dy,
                max_x: b.max_x + dx,
                max_y: b.max_y + dy,
            },
        }
    }
}

impl SheetLayout {
    /// The objects the border test checks: the symbol bodies in uuid
    /// order, then `wires` (uuid, start, end) in the order given, then the
    /// labels' text boxes in uuid order. The order ERC reports them in.
    pub fn border_objects(
        &self,
        wires: impl IntoIterator<Item = (Uuid, Point, Point)>,
    ) -> Vec<BorderObject> {
        let bodies = self.symbol_bodies.iter().map(|(&id, &body)| BorderObject {
            item: SelectedItem::new(id, SelectedKind::Symbol),
            bounds: body,
        });
        let wires = wires.into_iter().map(|(id, start, end)| BorderObject {
            item: SelectedItem::new(id, SelectedKind::Wire),
            bounds: Aabb::new(start.x, start.y, end.x, end.y),
        });
        let labels = (self.text_boxes.iter())
            .filter(|((_, which), _)| *which == LayoutText::Label)
            .map(|(&(id, _), &text)| BorderObject {
                item: SelectedItem::new(id, SelectedKind::Label),
                bounds: text,
            });
        bodies.chain(wires).chain(labels).collect()
    }
}

impl SheetLayout {
    /// True when the layout holds nothing for a rule to check.
    pub fn is_empty(&self) -> bool {
        self.symbol_bodies.is_empty()
            && self.text_boxes.is_empty()
            && self.inner_border.is_none()
            && self.title_block.is_none()
    }
}
