//! The label a pin's tip carries to name its net: where it sits and which
//! way it reads, decided once for every caller (Take from the board, Pin
//! Assignment import).

use signex_types::schematic::{HAlign, Label, LabelType, Point};
use uuid::Uuid;

/// A label `id` of `kind` reading `text`, anchored on a pin's `tip` and
/// reading away from the part along `outward` (a unit vector from the pin's
/// body end to its tip, sheet space, Y down).
pub fn pin_label(
    id: Uuid,
    kind: LabelType,
    text: impl Into<String>,
    tip: Point,
    outward: (f64, f64),
) -> Label {
    let (ox, oy) = outward;
    let (rotation, justify) = if ox.abs() >= oy.abs() {
        (
            0.0,
            if ox >= 0.0 {
                HAlign::Left
            } else {
                HAlign::Right
            },
        )
    } else {
        // Sheet space is Y down: a pin pointing up reads bottom to top.
        (
            90.0,
            if oy <= 0.0 {
                HAlign::Left
            } else {
                HAlign::Right
            },
        )
    };
    Label {
        rotation,
        justify,
        ..Label::with_id(id, text, tip, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(outward: (f64, f64)) -> Label {
        pin_label(
            Uuid::nil(),
            LabelType::Net,
            "N",
            Point::new(1.0, 2.0),
            outward,
        )
    }

    #[test]
    fn a_label_reads_away_from_the_part() {
        let right = at((1.0, 0.0));
        assert_eq!((right.rotation, right.justify), (0.0, HAlign::Left));
        let left = at((-1.0, 0.0));
        assert_eq!((left.rotation, left.justify), (0.0, HAlign::Right));
        let up = at((0.0, -1.0));
        assert_eq!((up.rotation, up.justify), (90.0, HAlign::Left));
        let down = at((0.0, 1.0));
        assert_eq!((down.rotation, down.justify), (90.0, HAlign::Right));
        assert_eq!(right.position, Point::new(1.0, 2.0));
        assert_eq!(right.text, "N");
    }
}
