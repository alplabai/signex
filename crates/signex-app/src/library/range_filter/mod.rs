//! Range filter on a measurement column, for the library browser and the
//! Place Component picker (#1572, phase 4).
//!
//! Users never type a prefix or unit here (unlike the editors, which read
//! a trailing `k` / `M` / `u`, mockup row 139): an operator
//! picker (`≥ ≤ = between`) and the editors' joined measurement slot, a
//! number field (digits, a sign and a decimal point only) with the unit
//! menu's Prefix section for the unit fixed to the column's (#2573).
//! `between` has two slots. Once applied (Done or
//! Enter), a filter folds into a compact removable chip, "Resistance
//! 1k – 100k Ω ×" (mockup row 118); a press on the chip opens the editor
//! again.
//!
//! * [`draft`]: the model: what the user has set, the validated
//!   [`signex_library::RangeFilter`] it yields, and which filter has its
//!   editor open. Pure; no IO.
//! * [`retain_in_range`]: applies the active filters to a row list and
//!   counts the rows a filter excluded.
//! * [`view`]: the pure widget both surfaces draw.
//!
//! The predicate itself (base-unit comparison, the `=` tolerance, the
//! exclusion rule) lives in `signex_library::range_filter`.

mod apply;
mod draft;
mod view;

#[cfg(test)]
mod add_chip_tests;
#[cfg(test)]
mod chip_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod tests;

pub(crate) use apply::retain_in_range;
pub use draft::{BoundDraft, RangeFilterDraft, RangeFilters};
pub(crate) use view::{
    FilterColumn, parameter_caption, parameter_label, range_filter_add_unavailable,
    range_filter_bar,
};
