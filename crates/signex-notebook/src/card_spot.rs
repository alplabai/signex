//! Where a reference card opened over the page goes (#3218, mockup row
//! 196): below its reference, unless that covers a display equation; then
//! the nearest free spot, first below the equation, then above the
//! reference, then to the side of the equation with more room, always
//! inside the visible part of the page. With no free spot it stays below
//! the reference. Pure geometry in whatever unit the caller measures in.

/// An area, `x` and `y` its top left, in one unit throughout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// True when the two share more than an edge.
    pub fn overlaps(&self, other: &Area) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// This area moved to `(x, y)`.
    fn at(self, x: f64, y: f64) -> Area {
        Area { x, y, ..self }
    }

    /// This area moved the least distance to lie inside `within`; `None`
    /// when it is larger than `within`.
    fn kept_inside(self, within: &Area) -> Option<Area> {
        if self.width > within.width || self.height > within.height {
            return None;
        }
        let x = self.x.clamp(within.x, within.right() - self.width);
        let y = self.y.clamp(within.y, within.bottom() - self.height);
        Some(self.at(x, y))
    }
}

/// Where the card goes. `card` is its default spot (below its reference,
/// at its size), `reference` the reference's area, `visible` the part of
/// the page in view, `equations` the display equations' boxes, `gap` the
/// space kept from what the card moves aside from.
pub fn card_spot(card: Area, reference: Area, visible: Area, equations: &[Area], gap: f64) -> Area {
    let covered: Vec<&Area> = equations.iter().filter(|eq| card.overlaps(eq)).collect();
    if covered.is_empty() {
        return card;
    }
    let free = |spot: Area| !equations.iter().any(|eq| spot.overlaps(eq));
    let below_equation = below_equations(card, equations, gap);
    let above_reference = card.at(card.x, reference.y - gap - card.height);
    let left = covered.iter().map(|eq| eq.x).fold(f64::INFINITY, f64::min);
    let right = covered
        .iter()
        .map(|eq| eq.right())
        .fold(f64::NEG_INFINITY, f64::max);
    let room_left = left - visible.x;
    let room_right = visible.right() - right;
    let beside = if room_right >= room_left {
        card.at(right + gap, card.y)
    } else {
        card.at(left - gap - card.width, card.y)
    };
    [below_equation, above_reference, beside]
        .into_iter()
        .filter_map(|spot| spot.kept_inside(&visible))
        .find(|spot| free(*spot))
        .unwrap_or(card)
}

/// The card moved down past every equation it would cover, each in turn.
fn below_equations(card: Area, equations: &[Area], gap: f64) -> Area {
    let mut spot = card;
    // Each pass clears at least one equation, so as many passes as there
    // are equations settle it.
    for _ in 0..equations.len() {
        let Some(lowest) = equations
            .iter()
            .filter(|eq| spot.overlaps(eq))
            .map(Area::bottom)
            .reduce(f64::max)
        else {
            break;
        };
        spot = spot.at(spot.x, lowest + gap);
    }
    spot
}
