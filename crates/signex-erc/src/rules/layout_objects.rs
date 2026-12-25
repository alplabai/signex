//! What the layout rules (#3665) share: the box tests and how a finding
//! names the sheet's objects. The boxes are `ErcContext::layout`'s (see
//! `crate::layout`). Every test is strict with a 1 µm slack, so boxes that
//! only touch, or meet within float noise, never count as overlapping, and an
//! object on the border line is inside it. The inside test is
//! `Aabb::holds_box` / `Aabb::holds_point`, shared with the canvas (#3845).

use std::collections::HashMap;

use signex_types::schematic::{Aabb, Point, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::context::{ErcContext, ErcLabel, ErcSymbol};
use crate::{LayoutText, sel};

// How far two boxes must reach into each other to overlap, in mm.
pub(super) use signex_types::schematic::LAYOUT_TOUCH_MM as TOUCH_MM;

/// The area `a` and `b` share; `None` when they only touch or are apart.
pub(super) fn shared_area(a: &Aabb, b: &Aabb) -> Option<Aabb> {
    let min_x = a.min_x.max(b.min_x);
    let max_x = a.max_x.min(b.max_x);
    let min_y = a.min_y.max(b.min_y);
    let max_y = a.max_y.min(b.max_y);
    (max_x - min_x > TOUCH_MM && max_y - min_y > TOUCH_MM).then_some(Aabb {
        min_x,
        min_y,
        max_x,
        max_y,
    })
}

pub(super) fn centre(b: &Aabb) -> Point {
    Point::new((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0)
}

/// The sheet's parts and labels by uuid, built once per rule run so naming
/// a finding's objects is a lookup, not a walk of the sheet.
pub(super) struct Owners<'a> {
    symbols: HashMap<Uuid, &'a ErcSymbol>,
    labels: HashMap<Uuid, &'a ErcLabel>,
}

impl<'a> Owners<'a> {
    /// The first symbol and label of each uuid, as a walk would find them.
    pub(super) fn of(ctx: &'a ErcContext) -> Self {
        let mut symbols = HashMap::with_capacity(ctx.symbols.len());
        for s in &ctx.symbols {
            symbols.entry(s.uuid).or_insert(s);
        }
        let mut labels = HashMap::with_capacity(ctx.labels.len());
        for l in &ctx.labels {
            labels.entry(l.uuid).or_insert(l);
        }
        Self { symbols, labels }
    }

    /// The name a finding gives a part: its designator, a power port's net
    /// name (as the power rules name it), `(unnamed)` for neither.
    pub(super) fn part_name(&self, id: Uuid) -> &'a str {
        let Some(s) = self.symbols.get(&id) else {
            return "(unnamed)";
        };
        match (s.is_power, s.value.trim(), s.reference.trim()) {
            (true, value, _) if !value.is_empty() => value,
            (_, _, "") => "(unnamed)",
            (_, _, reference) => reference,
        }
    }

    /// Where a part's finding sits: its anchor, else the middle of `body`.
    pub(super) fn part_anchor(&self, id: Uuid, body: &Aabb) -> Point {
        self.symbols
            .get(&id)
            .map_or_else(|| centre(body), |s| s.position)
    }

    fn label_text(&self, id: Uuid) -> &'a str {
        self.labels.get(&id).map_or("", |l| l.text.as_str())
    }

    /// A text as a finding opens with it: `Label 'SDA'`, `Reference of 'R1'`.
    pub(super) fn text_subject(&self, (id, which): TextKey) -> String {
        match which {
            LayoutText::Label => format!("Label '{}'", self.label_text(id)),
            LayoutText::Reference => format!("Reference of '{}'", self.part_name(id)),
            LayoutText::Value => format!("Value of '{}'", self.part_name(id)),
            LayoutText::Parameter(_) => format!("Parameter text of '{}'", self.part_name(id)),
        }
    }

    /// A text as a finding ends with it: `label 'SDA'`, `the value of 'R1'`.
    pub(super) fn text_object(&self, (id, which): TextKey) -> String {
        match which {
            LayoutText::Label => format!("label '{}'", self.label_text(id)),
            LayoutText::Reference => format!("the reference of '{}'", self.part_name(id)),
            LayoutText::Value => format!("the value of '{}'", self.part_name(id)),
            LayoutText::Parameter(_) => {
                format!("a parameter text of '{}'", self.part_name(id))
            }
        }
    }

    /// Where a text's finding sits: a label's anchor, a field's part's
    /// anchor; the middle of `text_box` when the owner is not on the sheet.
    pub(super) fn text_anchor(&self, (id, which): TextKey, text_box: &Aabb) -> Point {
        let anchor = match which {
            LayoutText::Label => self.labels.get(&id).map(|l| l.position),
            LayoutText::Reference | LayoutText::Value | LayoutText::Parameter(_) => {
                self.symbols.get(&id).map(|s| s.position)
            }
        };
        anchor.unwrap_or_else(|| centre(text_box))
    }
}

/// A text box's owner and which of its texts it is, as the layout keys it.
pub(super) type TextKey = (Uuid, LayoutText);

/// The object a click on a text's finding selects.
pub(super) fn text_item((id, which): TextKey) -> SelectedItem {
    let kind = match which {
        LayoutText::Label => SelectedKind::Label,
        LayoutText::Reference => SelectedKind::SymbolRefField,
        LayoutText::Value => SelectedKind::SymbolValField,
        // A parameter text's finding keeps its part, so the waiver
        // fingerprint stays.
        LayoutText::Parameter(_) => SelectedKind::Symbol,
    };
    sel(id, kind)
}

/// Which text it is, for a finding's tag: a part's reference, value and
/// parameter texts share its uuid, so the tag keeps their findings (and
/// waivers) apart; a parameter text's tag names the text's own id.
pub(super) fn text_tag(which: LayoutText) -> String {
    match which {
        LayoutText::Label => "label".to_string(),
        LayoutText::Reference => "reference".to_string(),
        LayoutText::Value => "value".to_string(),
        LayoutText::Parameter(text) => format!("parameter:{text}"),
    }
}
