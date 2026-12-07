//! What the layout rules (#3665) share: the box tests and how a finding
//! names the sheet's objects. The boxes are `ErcContext::layout`'s (see
//! `crate::layout`). Every test is strict with a 1 µm slack, so boxes that
//! only touch, or meet within float noise, never count as overlapping, and an
//! object on the border line is inside it.

use signex_types::schematic::{Aabb, Point, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::context::{ErcContext, ErcSymbol};
use crate::{LayoutText, sel};

/// How far two boxes must reach into each other to overlap, in mm: 1 µm,
/// the `signex_net::pt_key` step.
pub(super) const TOUCH_MM: f64 = 1e-3;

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

/// Whether `p` lies inside `area`, its edge included.
pub(super) fn holds_point(area: &Aabb, p: &Point) -> bool {
    p.x >= area.min_x - TOUCH_MM
        && p.x <= area.max_x + TOUCH_MM
        && p.y >= area.min_y - TOUCH_MM
        && p.y <= area.max_y + TOUCH_MM
}

/// Whether `b` lies inside `area`, its edge included.
pub(super) fn holds_box(area: &Aabb, b: &Aabb) -> bool {
    holds_point(area, &Point::new(b.min_x, b.min_y))
        && holds_point(area, &Point::new(b.max_x, b.max_y))
}

pub(super) fn centre(b: &Aabb) -> Point {
    Point::new((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0)
}

fn symbol<'a>(ctx: &'a ErcContext, id: Uuid) -> Option<&'a ErcSymbol> {
    ctx.symbols.iter().find(|s| s.uuid == id)
}

/// The name a finding gives a part: its designator, a power port's net name
/// (as the power rules name it), `(unnamed)` for neither.
pub(super) fn part_name(ctx: &ErcContext, id: Uuid) -> &str {
    let Some(s) = symbol(ctx, id) else {
        return "(unnamed)";
    };
    match (s.is_power, s.value.trim(), s.reference.trim()) {
        (true, value, _) if !value.is_empty() => value,
        (_, _, "") => "(unnamed)",
        (_, _, reference) => reference,
    }
}

/// Where a part's finding sits: its anchor, else the middle of `body`.
pub(super) fn part_anchor(ctx: &ErcContext, id: Uuid, body: &Aabb) -> Point {
    symbol(ctx, id).map_or_else(|| centre(body), |s| s.position)
}

fn label_text(ctx: &ErcContext, id: Uuid) -> &str {
    ctx.labels
        .iter()
        .find(|l| l.uuid == id)
        .map_or("", |l| l.text.as_str())
}

/// A text box's owner and which of its texts it is, as the layout keys it.
pub(super) type TextKey = (Uuid, LayoutText);

/// A text as a finding opens with it: `Label 'SDA'`, `Reference of 'R1'`.
pub(super) fn text_subject(ctx: &ErcContext, (id, which): TextKey) -> String {
    match which {
        LayoutText::Label => format!("Label '{}'", label_text(ctx, id)),
        LayoutText::Reference => format!("Reference of '{}'", part_name(ctx, id)),
        LayoutText::Value => format!("Value of '{}'", part_name(ctx, id)),
    }
}

/// A text as a finding ends with it: `label 'SDA'`, `the value of 'R1'`.
pub(super) fn text_object(ctx: &ErcContext, (id, which): TextKey) -> String {
    match which {
        LayoutText::Label => format!("label '{}'", label_text(ctx, id)),
        LayoutText::Reference => format!("the reference of '{}'", part_name(ctx, id)),
        LayoutText::Value => format!("the value of '{}'", part_name(ctx, id)),
    }
}

/// The object a click on a text's finding selects.
pub(super) fn text_item((id, which): TextKey) -> SelectedItem {
    let kind = match which {
        LayoutText::Label => SelectedKind::Label,
        LayoutText::Reference => SelectedKind::SymbolRefField,
        LayoutText::Value => SelectedKind::SymbolValField,
    };
    sel(id, kind)
}

/// Which text it is, for a finding's tag: a part's reference and value
/// share its uuid, so the tag keeps their findings (and waivers) apart.
pub(super) fn text_tag(which: LayoutText) -> &'static str {
    match which {
        LayoutText::Label => "label",
        LayoutText::Reference => "reference",
        LayoutText::Value => "value",
    }
}

/// Where a text's finding sits: a label's anchor, a field's part's anchor;
/// the middle of `text_box` when the owner is not on the sheet.
pub(super) fn text_anchor(ctx: &ErcContext, (id, which): TextKey, text_box: &Aabb) -> Point {
    let anchor = match which {
        LayoutText::Label => ctx.labels.iter().find(|l| l.uuid == id).map(|l| l.position),
        LayoutText::Reference | LayoutText::Value => symbol(ctx, id).map(|s| s.position),
    };
    anchor.unwrap_or_else(|| centre(text_box))
}
