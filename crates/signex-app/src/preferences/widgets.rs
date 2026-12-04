//! Shared text and button helpers for the Preferences modal.
//!
//! The faces live in `kit::prefs_faces`; this module names them for the
//! shell (`mod.rs`) and every section submodule, which reach them via
//! `use super::*` (re-exported from `mod.rs` at `pub(in crate::preferences)`).

#[cfg(test)]
use crate::kit::prefs_faces::muted_color;
pub(super) use crate::kit::prefs_faces::{
    palette_danger_button as danger_button_style, palette_muted_text as text_muted,
    palette_warning_text as text_warning,
};

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::ThemeId;

    /// Spread between the strongest and weakest channel: 0 is a pure grey.
    fn tint(c: iced::Color) -> f32 {
        c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)
    }

    /// #2262: hint text is a neutral grey, not the warm secondary (brown) of
    /// the iced palette.
    #[test]
    fn hint_ink_is_neutral_in_both_graphite_themes() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let theme = crate::app::Signex::id_to_iced_theme(id);
            let palette = theme.palette();
            let hint = muted_color(&theme);
            assert!(tint(hint) < 0.03, "{id:?} hint is tinted: {hint:?}");
            assert_ne!(muted_color(&theme), palette.secondary.base.color);
            assert_eq!(text_muted(&theme).color, Some(muted_color(&theme)));
        }
    }
}
