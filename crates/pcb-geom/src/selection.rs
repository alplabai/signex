//! Click and marquee selection on a board index (#2191). Pure: it reads a
//! [`BoardIndex`] and a set of [`ItemRef`]s; the app owns the state.

use std::collections::{BTreeSet, HashMap};

use crate::index::{BoardIndex, IndexedItem, ItemRef, RectSelect};
use crate::pick_filter::{PickFilter, PickKind};
use crate::rect::RectNm;
use crate::units::PointNm;

/// How a click or marquee combines with the selection already held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// Replace the selection (no modifier).
    Replace,
    /// Add to it (Shift).
    Add,
    /// Flip each hit in or out of it (Ctrl).
    Toggle,
}

/// The selected items, in a fixed order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    items: BTreeSet<ItemRef>,
}

impl Selection {
    pub fn items(&self) -> impl Iterator<Item = ItemRef> + '_ {
        self.items.iter().copied()
    }

    pub fn contains(&self, item: ItemRef) -> bool {
        self.items.contains(&item)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Empty the selection; whether it held anything.
    pub fn clear(&mut self) -> bool {
        let had = !self.items.is_empty();
        self.items.clear();
        had
    }

    /// Apply the item a click landed on (`None`: empty board space). An
    /// empty click replaces with nothing; with Shift or Ctrl it changes
    /// nothing. Whether the selection changed.
    pub fn apply_click(&mut self, hit: Option<ItemRef>, mode: ClickMode) -> bool {
        self.apply(hit.as_slice(), mode)
    }

    /// Apply the items a marquee caught. Whether the selection changed.
    pub fn apply_marquee(&mut self, hits: &[ItemRef], mode: ClickMode) -> bool {
        self.apply(hits, mode)
    }

    /// Drop every item the index no longer holds. Whether any went.
    pub fn retain_in(&mut self, index: &BoardIndex) -> bool {
        let live: BTreeSet<ItemRef> = index.items().map(|i| i.item).collect();
        let before = self.items.len();
        self.items.retain(|item| live.contains(item));
        self.items.len() != before
    }

    fn apply(&mut self, hits: &[ItemRef], mode: ClickMode) -> bool {
        let before = self.items.clone();
        match mode {
            ClickMode::Replace => self.items = hits.iter().copied().collect(),
            ClickMode::Add => self.items.extend(hits.iter().copied()),
            ClickMode::Toggle => {
                for &hit in hits {
                    if !self.items.remove(&hit) {
                        self.items.insert(hit);
                    }
                }
            }
        }
        self.items != before
    }
}

impl Selection {
    /// The footprints a placement edit acts on: each selected footprint and
    /// the footprint of each selected pad or copper drawing (#2912), since
    /// neither moves alone.
    pub fn footprints(&self) -> BTreeSet<uuid::Uuid> {
        self.items
            .iter()
            .filter_map(|item| match *item {
                ItemRef::Footprint(id)
                | ItemRef::Pad { footprint: id, .. }
                | ItemRef::FootprintGraphic { footprint: id, .. } => Some(id),
                ItemRef::Track(_)
                | ItemRef::Via(_)
                | ItemRef::Zone { .. }
                | ItemRef::Text(_)
                | ItemRef::Arc(_)
                | ItemRef::FreePad(_)
                | ItemRef::Dimension(_)
                | ItemRef::Graphic { .. }
                // A text moves on its own (#2368); a free text (#4582)
                // takes face and mirror edits only and never moves, turns
                // or deletes its part.
                | ItemRef::FootprintText { .. }
                | ItemRef::FreeText { .. }
                // A room moves its parts by its own command (#2457).
                | ItemRef::Room(_) => None,
            })
            .collect()
    }
}

/// Where an item is drawn in the board's layer order (#2722): on the
/// active layer it is drawn over the rest, on another copper layer under
/// it. Ordered nearest the viewer first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum LayerPlace {
    OnTop,
    #[default]
    Level,
    Under,
}

/// The [`LayerPlace`] of each item of a board under one view; an item not
/// listed is [`LayerPlace::Level`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerOrder {
    places: HashMap<ItemRef, LayerPlace>,
}

impl LayerOrder {
    pub fn set(&mut self, item: ItemRef, place: LayerPlace) {
        if place == LayerPlace::Level {
            self.places.remove(&item);
        } else {
            self.places.insert(item, place);
        }
    }

    pub fn place(&self, item: ItemRef) -> LayerPlace {
        self.places.get(&item).copied().unwrap_or_default()
    }
}

/// The item under `p`: a via over a pad over a track over a board drawing
/// over a footprint body over a drawn area, then the lowest
/// [`ItemRef`], so the answer does not depend on how the tree was built.
pub fn pick(index: &BoardIndex, p: PointNm, tolerance: i64) -> Option<&IndexedItem> {
    let (filter, layers) = (PickFilter::default(), LayerOrder::default());
    pick_filtered(index, p, tolerance, &filter, &layers)
}

/// [`pick`] among the items `filter` allows: an item of a kind turned off
/// is passed over for the one under it (#2353). Of two items of one kind,
/// the one nearer the viewer in `layers` is picked (#2722).
pub fn pick_filtered<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    filter: &PickFilter,
    layers: &LayerOrder,
) -> Option<&'a IndexedItem> {
    pick_where(index, p, tolerance, layers, |item| filter.allows(item))
}

/// [`pick_filtered`] passing over designators, comments and free texts
/// (#4582, [`ItemRef::is_click_only_text`]), for a tool that
/// acts on parts (Move, Measure): a click on a part's text picks the body or
/// copper under it, or nothing (#2368).
pub fn pick_under_texts<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    filter: &PickFilter,
    layers: &LayerOrder,
) -> Option<&'a IndexedItem> {
    pick_where(index, p, tolerance, layers, |item| {
        filter.allows(item) && !item.is_click_only_text()
    })
}

/// [`pick_under_texts`] reading a part by its body only, not its own
/// keepouts (#4357): Measure measures to the object clicked, and a point
/// inside a part's keepout is not on the part.
pub fn pick_under_texts_bodies<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    filter: &PickFilter,
    layers: &LayerOrder,
) -> Option<&'a IndexedItem> {
    let keep = |item: ItemRef| filter.allows(item) && !item.is_click_only_text();
    pick_stack_with(index, p, tolerance, layers, keep, false)
        .into_iter()
        .next()
}

/// Every item under `p` that `keep` takes, in the one pick order hover,
/// click, drag and the tools share (#2722): by kind as [`pick`] ranks it,
/// then by `layers` (the active layer's item first), then by [`ItemRef`].
pub fn pick_stack<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    layers: &LayerOrder,
    keep: impl Fn(ItemRef) -> bool,
) -> Vec<&'a IndexedItem> {
    pick_stack_with(index, p, tolerance, layers, keep, true)
}

/// [`pick_stack`], with the parts' own keepouts (#4357) or by their bodies
/// only: one pick order for both.
fn pick_stack_with<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    layers: &LayerOrder,
    keep: impl Fn(ItemRef) -> bool,
    keepouts: bool,
) -> Vec<&'a IndexedItem> {
    let found = if keepouts {
        index.items_at(p, tolerance)
    } else {
        index.items_at_bodies(p, tolerance)
    };
    let mut stack: Vec<&IndexedItem> = found.into_iter().filter(|i| keep(i.item)).collect();
    // Inside a part's own keepout (#4357) the part comes last, under every
    // drawn thing there, rooms included: it is picked only when nothing
    // drawn is under the point.
    let rank_of = |i: &IndexedItem| {
        if index.is_owned_keepout(i) {
            OWNED_KEEPOUT_RANK
        } else {
            rank_at(i, p, tolerance)
        }
    };
    stack.sort_by_key(|i| (rank_of(i), layers.place(i.item), i.item));
    stack
}

/// The rank of a part picked inside its own keepout (#4357): after every
/// [`rank`], a room's included.
const OWNED_KEEPOUT_RANK: u8 = 8;

/// [`rank`] of `entry` hit at `p`: a click inside a filled board drawing,
/// off its stroke, ranks as a drawn area, under the part bodies on it
/// (#4326, as #2383 has areas); a click on its stroke keeps the drawing's
/// own rank (#2424). A text frame's box keeps a text's rank inside too.
fn rank_at(entry: &IndexedItem, p: PointNm, tolerance: i64) -> u8 {
    match entry.item {
        ItemRef::Graphic { kind, .. }
            if kind != PickKind::Texts && !entry.shape.contains(p, tolerance) =>
        {
            AREA_RANK
        }
        item => rank(item),
    }
}

/// The rank of a drawn area ([`rank`] of a zone that is not a pour).
const AREA_RANK: u8 = 5;

fn pick_where<'a>(
    index: &'a BoardIndex,
    p: PointNm,
    tolerance: i64,
    layers: &LayerOrder,
    keep: impl Fn(ItemRef) -> bool,
) -> Option<&'a IndexedItem> {
    pick_stack(index, p, tolerance, layers, keep)
        .into_iter()
        .next()
}

fn rank(item: ItemRef) -> u8 {
    match item {
        ItemRef::Via(_) => 0,
        ItemRef::Pad { .. } | ItemRef::FreePad(_) | ItemRef::FootprintGraphic { .. } => 1,
        ItemRef::Track(_) | ItemRef::Arc(_) => 2,
        // Board strings, dimensions and drawings sit over the copper they
        // label (#2373), and a drawing's thin stroke over a part's body takes
        // the click (#2424).
        // A designator or comment over its part's body takes the click too
        // (#2368).
        ItemRef::Text(_)
        | ItemRef::Dimension(_)
        | ItemRef::Graphic { .. }
        | ItemRef::FootprintText { .. }
        | ItemRef::FreeText { .. } => 3,
        // The body is under its own pads: a click on copper takes the copper.
        ItemRef::Footprint(_) => 4,
        // A drawn area is under everything on it (#2383), and a polygon
        // pour under the areas drawn on it, so a click inside a pour cutout
        // (#2871) picks the cutout.
        ItemRef::Zone {
            kind: PickKind::Polygons,
            ..
        } => 6,
        ItemRef::Zone { .. } => AREA_RANK,
        // A room is under everything, drawn areas included (#2457).
        ItemRef::Room(_) => 7,
    }
}

/// A marquee dragged left to right selects what lies wholly inside; right
/// to left (or straight up or down), what it touches.
pub fn marquee_mode(from: PointNm, to: PointNm) -> RectSelect {
    if to.x > from.x {
        RectSelect::Inside
    } else {
        RectSelect::Touching
    }
}

/// The items a marquee from `from` to `to` selects.
pub fn marquee_select(index: &BoardIndex, from: PointNm, to: PointNm) -> Vec<ItemRef> {
    index.hit_rect(&RectNm::new(from, to), marquee_mode(from, to))
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
