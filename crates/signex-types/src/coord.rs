use std::fmt;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Unit enum
// ---------------------------------------------------------------------------
//
// The live in-memory model stores schematic/PCB positions as `f64` mm
// (`schematic::Point`). Integer nanometres exist only at the on-disk wire
// format boundary (`format/units.rs`), not as a workspace-wide coordinate
// type — this module used to also carry an `i64`-nm `Coord`/`Vec2` pair for
// that purpose, but nothing outside this module ever consumed them; deleted
// (#394).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Mm,
    Mil,
    Inch,
    Micrometer,
}

impl Unit {
    /// The units a schematic offers (#3476): micrometres mean nothing on a
    /// sheet.
    pub const SCHEMATIC: [Unit; 3] = [Unit::Mm, Unit::Mil, Unit::Inch];

    /// The units a board and the footprint editor offer (#3476).
    pub const BOARD: [Unit; 3] = [Unit::Mm, Unit::Mil, Unit::Micrometer];

    /// `self` when `set` offers it, else mm. A schematic last used in
    /// micrometres reads in mm through this.
    pub fn settled_in(self, set: &[Unit]) -> Unit {
        if set.contains(&self) { self } else { Unit::Mm }
    }

    /// The unit after `self` in `set`, wrapping round; the first unit of
    /// `set` when `set` does not offer `self`, and `self` when `set` is
    /// empty.
    pub fn next_in(self, set: &[Unit]) -> Unit {
        match set.iter().position(|unit| *unit == self) {
            Some(at) => set[(at + 1) % set.len()],
            None => set.first().copied().unwrap_or(self),
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unit::Mm => write!(f, "mm"),
            Unit::Mil => write!(f, "mil"),
            Unit::Inch => write!(f, "in"),
            Unit::Micrometer => write!(f, "um"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Unit;

    #[test]
    fn a_schematic_offers_mm_mils_inch_and_a_board_mm_mils_um() {
        assert_eq!(Unit::SCHEMATIC, [Unit::Mm, Unit::Mil, Unit::Inch]);
        assert_eq!(Unit::BOARD, [Unit::Mm, Unit::Mil, Unit::Micrometer]);
    }

    #[test]
    fn a_unit_the_set_lacks_reads_as_mm() {
        assert_eq!(Unit::Micrometer.settled_in(&Unit::SCHEMATIC), Unit::Mm);
        assert_eq!(Unit::Inch.settled_in(&Unit::BOARD), Unit::Mm);
        assert_eq!(Unit::Mil.settled_in(&Unit::SCHEMATIC), Unit::Mil);
        assert_eq!(Unit::Micrometer.settled_in(&Unit::BOARD), Unit::Micrometer);
    }

    #[test]
    fn the_cycle_walks_the_set_and_wraps() {
        assert_eq!(Unit::Inch.next_in(&Unit::SCHEMATIC), Unit::Mm);
        assert_eq!(Unit::Mm.next_in(&Unit::SCHEMATIC), Unit::Mil);
        assert_eq!(Unit::Micrometer.next_in(&Unit::BOARD), Unit::Mm);
        assert_eq!(Unit::Inch.next_in(&Unit::BOARD), Unit::Mm);
        assert_eq!(Unit::Mil.next_in(&[]), Unit::Mil);
    }

    #[test]
    fn a_stored_micrometer_still_parses() {
        let unit: Unit = serde_json::from_str("\"micrometer\"").expect("parses");
        assert_eq!(unit, Unit::Micrometer);
    }
}
