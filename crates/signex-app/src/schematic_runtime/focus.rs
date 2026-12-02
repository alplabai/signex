//! What a schematic canvas keeps bright while the rest of the sheet dims,
//! and how faint the rest is drawn: AutoFocus, the net highlight and a
//! cross-probe from the notebook (#1271, #3092, #3217).

use std::collections::HashSet;

use iced::Color;

/// The alpha factor AutoFocus and the net highlight draw the rest with.
pub const FOCUS_DIM_ALPHA: f32 = 0.26;

/// The elements drawn at full brightness and the alpha factor of the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct FocusSet {
    pub bright: HashSet<uuid::Uuid>,
    /// Multiplies the alpha of everything not in `bright`.
    pub dim_alpha: f32,
}

impl FocusSet {
    /// `bright` with the rest at the fixed focus dim.
    #[must_use]
    pub fn new(bright: HashSet<uuid::Uuid>) -> Self {
        Self {
            bright,
            dim_alpha: FOCUS_DIM_ALPHA,
        }
    }

    /// The same set with the rest dimmed by `percent` (0 not at all, 100
    /// invisible), as the PCB "dim others" preference reads (#3217).
    #[must_use]
    pub fn dimmed_by_percent(mut self, percent: u8) -> Self {
        self.dim_alpha = 1.0 - f32::from(percent.min(100)) / 100.0;
        self
    }

    #[must_use]
    pub fn contains(&self, uuid: &uuid::Uuid) -> bool {
        self.bright.contains(uuid)
    }
}

impl Default for FocusSet {
    /// Nothing bright, the rest at the fixed focus dim.
    fn default() -> Self {
        Self::new(HashSet::new())
    }
}

impl From<HashSet<uuid::Uuid>> for FocusSet {
    fn from(bright: HashSet<uuid::Uuid>) -> Self {
        Self::new(bright)
    }
}

/// `base` as drawn for `uuid` under `focus_set`: dimmed when a focus is
/// set and `uuid` is not in it.
pub(super) fn focus_color(base: Color, focus_set: Option<&FocusSet>, uuid: uuid::Uuid) -> Color {
    if let Some(set) = focus_set
        && !set.contains(&uuid)
    {
        return Color {
            a: (base.a * set.dim_alpha).clamp(0.0, 1.0),
            ..base
        };
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixed_focus_dim_is_unchanged() {
        let id = uuid::Uuid::from_u128(1);
        let set = FocusSet::new(HashSet::from([id]));
        let other = uuid::Uuid::from_u128(2);
        let dimmed = focus_color(Color::BLACK, Some(&set), other);
        assert!((dimmed.a - 0.26).abs() < 1e-6);
        assert_eq!(focus_color(Color::BLACK, Some(&set), id), Color::BLACK);
        assert_eq!(focus_color(Color::BLACK, None, other), Color::BLACK);
    }

    #[test]
    fn a_percent_dim_leaves_what_the_pcb_preference_leaves() {
        let set = FocusSet::default().dimmed_by_percent(30);
        assert!((set.dim_alpha - 0.7).abs() < 1e-6);
        let set = FocusSet::default().dimmed_by_percent(80);
        assert!((set.dim_alpha - 0.2).abs() < 1e-6);
        assert_eq!(FocusSet::default().dimmed_by_percent(250).dim_alpha, 0.0);
    }
}
