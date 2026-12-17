//! What a line needs for a build: per-board quantity x boards, plus overage.

/// Overage on a line's need, in hundredths of a percent (`200` is 2 %), so
/// the rounding is integer arithmetic with no float drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Overage(u32);

impl Overage {
    pub const NONE: Self = Self(0);

    pub const fn from_basis_points(basis_points: u32) -> Self {
        Self(basis_points)
    }

    /// A whole percent: `Overage::percent(2)` is "+ 2 %".
    pub const fn percent(percent: u32) -> Self {
        Self(percent.saturating_mul(100))
    }

    pub const fn basis_points(self) -> u32 {
        self.0
    }

    /// The parts to buy for `per_board` parts on each of `boards` boards:
    /// the build's parts plus this overage, rounded up. Saturates at
    /// `u32::MAX`.
    pub fn need(self, per_board: u32, boards: u32) -> u32 {
        let base = u128::from(per_board) * u128::from(boards);
        let grossed = base * (u128::from(self.0) + 10_000);
        u32::try_from(grossed.div_ceil(10_000)).unwrap_or(u32::MAX)
    }

    /// "2 %", "2.5 %", "2.25 %".
    pub fn label(self) -> String {
        let (whole, hundredths) = (self.0 / 100, self.0 % 100);
        match hundredths {
            0 => format!("{whole} %"),
            h if h % 10 == 0 => format!("{whole}.{} %", h / 10),
            h => format!("{whole}.{h:02} %"),
        }
    }
}

/// The header the Sourcing pane shows: "need 306 (300 + 2 %)".
pub fn need_label(need: u32, base: u32, overage: Overage) -> String {
    format!("need {need} ({base} + {})", overage.label())
}
