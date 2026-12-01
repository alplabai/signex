//! Which differences the list and the board show (mockup row 193d). The
//! kind chips pick one kind or all; mask and paste differences sit behind
//! their own chip, which starts off (Caner, 2026-12-01), since a small
//! expansion change can fill the list. Pure rules over the engine's rows.

use signex_gerber::{Difference, DifferenceKind, FileFunction};

/// The kind chips: one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KindFilter {
    #[default]
    All,
    Copper,
    Drill,
    Layers,
    NotReadable,
}

impl KindFilter {
    /// Whether a row of `kind` is in this chip.
    pub fn takes(self, kind: DifferenceKind) -> bool {
        match self {
            Self::All => true,
            Self::Copper => matches!(
                kind,
                DifferenceKind::MissingCopper | DifferenceKind::ExtraCopper
            ),
            Self::Drill => kind == DifferenceKind::DrillSizeMismatch,
            Self::Layers => kind == DifferenceKind::UnmatchedLayer,
            Self::NotReadable => kind == DifferenceKind::NotReadable,
        }
    }
}

/// Whether the row is on a mask or a paste layer of the board.
pub fn is_mask_or_paste(difference: &Difference) -> bool {
    matches!(
        difference.board_layer,
        Some(FileFunction::Soldermask(_) | FileFunction::Paste(_))
    )
}

/// Whether the row is in the list: its kind chip takes it, and a mask or
/// paste row only with that chip on.
pub fn listed(difference: &Difference, kind: KindFilter, mask_paste: bool) -> bool {
    kind.takes(difference.kind) && (mask_paste || !is_mask_or_paste(difference))
}

/// The counts on the chips, with `mask_paste` as set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub all: usize,
    pub copper: usize,
    pub drill: usize,
    pub layers: usize,
    pub not_readable: usize,
    /// Mask and paste rows, whether the chip is on or off.
    pub mask_paste: usize,
}

impl Counts {
    pub fn of(differences: &[Difference], mask_paste: bool) -> Self {
        let count = |kind: KindFilter| {
            differences
                .iter()
                .filter(|d| listed(d, kind, mask_paste))
                .count()
        };
        Self {
            all: count(KindFilter::All),
            copper: count(KindFilter::Copper),
            drill: count(KindFilter::Drill),
            layers: count(KindFilter::Layers),
            not_readable: count(KindFilter::NotReadable),
            mask_paste: differences.iter().filter(|d| is_mask_or_paste(d)).count(),
        }
    }
}

/// The places of the listed rows in `differences`.
pub fn listed_places(differences: &[Difference], kind: KindFilter, mask_paste: bool) -> Vec<usize> {
    differences
        .iter()
        .enumerate()
        .filter(|(_, d)| listed(d, kind, mask_paste))
        .map(|(place, _)| place)
        .collect()
}
