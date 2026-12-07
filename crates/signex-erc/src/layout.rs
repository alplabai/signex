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

use signex_types::schematic::Aabb;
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

impl SheetLayout {
    /// True when the layout holds nothing for a rule to check.
    pub fn is_empty(&self) -> bool {
        self.symbol_bodies.is_empty()
            && self.text_boxes.is_empty()
            && self.inner_border.is_none()
            && self.title_block.is_none()
    }
}
