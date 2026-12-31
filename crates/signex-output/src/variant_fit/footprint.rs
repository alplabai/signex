//! A board footprint's fit in its project's active variant, decided in one
//! order everywhere (#3152, #3377): its part on the open sheets, else the
//! project's own setting for it, else its closed sheet as a parts read found
//! it, else fitted. The app gathers the inputs (the board canvas, and the
//! glTF export's capture, which reads the closed sheets on its own worker);
//! the order lives here, beside the rules it combines (#4265).

use std::collections::HashSet;

use signex_types::pcb::Footprint;
use signex_types::project::{PlacedPart, VariantSettings};
use uuid::Uuid;

use super::{PlacedFits, VariantMatrix, project_fit};

/// What a footprint's fit is decided from: the open sheets, the active
/// variant and its project settings, and the parts read with the variant's
/// column in it (#3377).
pub struct FitSources<'a> {
    /// The fits of the parts on the open sheets, decided first.
    pub open: &'a PlacedFits,
    /// The variant the fit is decided in: the project's active one.
    pub variant: &'a str,
    /// The project's own variant settings, decided after the open sheets.
    pub settings: &'a VariantSettings,
    /// The parts read and the variant's column in it, decided last.
    pub closed: Option<(&'a VariantMatrix, usize)>,
}

/// A footprint's fit, and whether its part was on no open sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootprintFit {
    /// Whether the footprint is fitted in the variant.
    pub fitted: bool,
    /// Whether no open sheet holds its part.
    pub off_sheets: bool,
}

impl FitSources<'_> {
    /// Whether `footprint` is fitted in the variant, in the order above.
    pub fn footprint(&self, footprint: &Footprint) -> FootprintFit {
        let link = footprint.schematic_link.as_ref();
        let placed = PlacedPart::new(footprint.reference.as_str(), link);
        let (decided, off_sheets) = self.open_or_setting_fit(footprint, placed);
        let fitted = decided
            .or_else(|| {
                let (matrix, column) = self.closed?;
                matrix.sheet_fit(placed, column)
            })
            .unwrap_or(true);
        FootprintFit { fitted, off_sheets }
    }

    /// The fit of `footprint` from its part on the open sheets (any unit
    /// its link names), else from the project's own setting for `placed`;
    /// `None` when neither decides it. The flag is whether no open sheet
    /// holds its part.
    fn open_or_setting_fit(
        &self,
        footprint: &Footprint,
        placed: PlacedPart<'_>,
    ) -> (Option<bool>, bool) {
        let on_sheets = footprint.schematic_link.as_ref().and_then(|link| {
            link.units
                .iter()
                .find_map(|&unit| self.open.fit_at(&link.sheet, unit))
        });
        match on_sheets {
            Some(fitted) => (Some(fitted), false),
            None => (project_fit(self.settings, Some(self.variant), placed), true),
        }
    }

    /// Whether the fit of any of `footprints` is left to the closed sheets:
    /// neither an open sheet nor the project's own setting decides it. One
    /// without a part of the schematic counts too, since a closed sheet may
    /// have a part of its designator.
    pub fn needs_closed<'f>(&self, footprints: impl IntoIterator<Item = &'f Footprint>) -> bool {
        footprints.into_iter().any(|footprint| {
            let link = footprint.schematic_link.as_ref();
            let placed = PlacedPart::new(footprint.reference.as_str(), link);
            self.open_or_setting_fit(footprint, placed).0.is_none()
        })
    }

    /// The footprints of `footprints` the variant leaves out, and whether
    /// any one's part is on no open sheet.
    pub fn not_fitted(&self, footprints: &[Footprint]) -> (HashSet<Uuid>, bool) {
        let mut off_sheets = false;
        let not_fitted = footprints
            .iter()
            .filter(|footprint| {
                let fit = self.footprint(footprint);
                off_sheets |= fit.off_sheets;
                !fit.fitted
            })
            .map(|footprint| footprint.uuid)
            .collect();
        (not_fitted, off_sheets)
    }
}
