//! The symbol editor's snap targets (#3506, mockup row #226): the points a
//! dragged or drawn point is pulled onto, each switched by a Snap ▾ row.
//! Editor session state only: never saved, never an undo step, and a new
//! editor starts with all four on.

use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_library::{Symbol, SymbolGraphicKind};

use super::{PartView, graphic_on_part, pin_on_part};

/// The kind of point a snap target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolSnapKind {
    /// A pin's tip, its `position`.
    PinTip,
    /// Either end of a line.
    LineEnd,
    /// The centre of an arc, a pie or an elliptical arc.
    ArcCentre,
    /// A text's anchor, its `position`.
    TextOrigin,
}

impl SymbolSnapKind {
    /// The Snap ▾ rows, in menu order.
    pub const ALL: [Self; 4] = [
        Self::PinTip,
        Self::LineEnd,
        Self::ArcCentre,
        Self::TextOrigin,
    ];

    /// The label of this kind's Snap ▾ row.
    pub fn row_label(self) -> MessageId {
        match self {
            Self::PinTip => ids::EDITORS_SYMBOL_SNAP_PIN_TIPS,
            Self::LineEnd => ids::EDITORS_SYMBOL_SNAP_LINE_ENDS,
            Self::ArcCentre => ids::EDITORS_SYMBOL_SNAP_ARC_CENTRES,
            Self::TextOrigin => ids::EDITORS_SYMBOL_SNAP_TEXT_ORIGINS,
        }
    }
}

/// Which snap targets pull: one switch per [`SymbolSnapKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolSnapTargets {
    pin_tips: bool,
    line_ends: bool,
    arc_centres: bool,
    text_origins: bool,
}

impl Default for SymbolSnapTargets {
    /// All four on: what a new editor session starts with.
    fn default() -> Self {
        Self {
            pin_tips: true,
            line_ends: true,
            arc_centres: true,
            text_origins: true,
        }
    }
}

impl SymbolSnapTargets {
    /// No target pulls: the cursor lands on the grid alone.
    pub const NONE: Self = Self {
        pin_tips: false,
        line_ends: false,
        arc_centres: false,
        text_origins: false,
    };

    /// Whether `kind` pulls.
    pub fn is_on(&self, kind: SymbolSnapKind) -> bool {
        *self.switch(kind)
    }

    /// Flip `kind`'s switch.
    pub fn toggle(&mut self, kind: SymbolSnapKind) {
        let on = self.switch_mut(kind);
        *on = !*on;
    }

    fn switch(&self, kind: SymbolSnapKind) -> &bool {
        match kind {
            SymbolSnapKind::PinTip => &self.pin_tips,
            SymbolSnapKind::LineEnd => &self.line_ends,
            SymbolSnapKind::ArcCentre => &self.arc_centres,
            SymbolSnapKind::TextOrigin => &self.text_origins,
        }
    }

    fn switch_mut(&mut self, kind: SymbolSnapKind) -> &mut bool {
        match kind {
            SymbolSnapKind::PinTip => &mut self.pin_tips,
            SymbolSnapKind::LineEnd => &mut self.line_ends,
            SymbolSnapKind::ArcCentre => &mut self.arc_centres,
            SymbolSnapKind::TextOrigin => &mut self.text_origins,
        }
    }
}

/// A snap target the cursor was pulled onto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapHit {
    pub kind: SymbolSnapKind,
    /// The target's world position, mm.
    pub at: (f64, f64),
    /// The pin, for a pin tip: the tag names it.
    pub pin: Option<usize>,
}

impl SnapHit {
    /// The label drawn beside the ring, e.g. "Pin tip · pin 1 OUTA"; `None`
    /// for a pin `symbol` no longer has.
    pub fn tag(&self, symbol: &Symbol, i18n: &I18n) -> Option<Localized> {
        let pin = self.pin.and_then(|idx| symbol.pins.get(idx));
        Some(match (self.kind, pin) {
            (SymbolSnapKind::PinTip, Some(pin)) if pin.name.is_empty() => t!(
                i18n,
                ids::EDITORS_SYMBOL_SNAP_TAG_PIN_UNNAMED,
                "number" => pin.number.as_str()
            ),
            (SymbolSnapKind::PinTip, Some(pin)) => t!(
                i18n,
                ids::EDITORS_SYMBOL_SNAP_TAG_PIN,
                "number" => pin.number.as_str(),
                "name" => pin.name.as_str()
            ),
            (SymbolSnapKind::PinTip, None) => return None,
            (SymbolSnapKind::LineEnd, _) => t!(i18n, ids::EDITORS_SYMBOL_SNAP_TAG_LINE_END),
            (SymbolSnapKind::ArcCentre, _) => t!(i18n, ids::EDITORS_SYMBOL_SNAP_TAG_ARC_CENTRE),
            (SymbolSnapKind::TextOrigin, _) => {
                t!(i18n, ids::EDITORS_SYMBOL_SNAP_TAG_TEXT_ORIGIN)
            }
        })
    }
}

/// What a point being dragged carries along: its own pins and graphics
/// must not pull it.
pub struct SnapSkip<'a> {
    pub pin: &'a dyn Fn(usize) -> bool,
    pub graphic: &'a dyn Fn(usize) -> bool,
}

/// The nearest checked target of `symbol` within `reach_mm` of `at`, among
/// the pins and graphics `view` shows and `skip` leaves in; `None` when no
/// checked target is that close. The first of two equally near wins.
pub fn nearest_snap_target(
    symbol: &Symbol,
    view: PartView,
    targets: SymbolSnapTargets,
    at: (f64, f64),
    reach_mm: f64,
    skip: &SnapSkip<'_>,
) -> Option<SnapHit> {
    let mut best: Option<(f64, SnapHit)> = None;
    let mut offer = |kind: SymbolSnapKind, point: [f64; 2], pin: Option<usize>| {
        let distance = (point[0] - at.0).hypot(point[1] - at.1);
        let nearer = best.as_ref().is_none_or(|(d, _)| distance < *d);
        if targets.is_on(kind) && distance <= reach_mm && nearer {
            let hit = SnapHit {
                kind,
                at: (point[0], point[1]),
                pin,
            };
            best = Some((distance, hit));
        }
    };
    for (idx, pin) in symbol.pins.iter().enumerate() {
        if pin_on_part(pin, view) && !(skip.pin)(idx) {
            offer(SymbolSnapKind::PinTip, pin.position, Some(idx));
        }
    }
    for (idx, graphic) in symbol.graphics.iter().enumerate() {
        if !graphic_on_part(graphic, view) || (skip.graphic)(idx) {
            continue;
        }
        match &graphic.kind {
            SymbolGraphicKind::Line { from, to } => {
                offer(SymbolSnapKind::LineEnd, *from, None);
                offer(SymbolSnapKind::LineEnd, *to, None);
            }
            SymbolGraphicKind::Arc { center, .. }
            | SymbolGraphicKind::Pie { center, .. }
            | SymbolGraphicKind::EllipticalArc { center, .. } => {
                offer(SymbolSnapKind::ArcCentre, *center, None);
            }
            SymbolGraphicKind::Text { position, .. } => {
                offer(SymbolSnapKind::TextOrigin, *position, None);
            }
            _ => {}
        }
    }
    best.map(|(_, hit)| hit)
}
