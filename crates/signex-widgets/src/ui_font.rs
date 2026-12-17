//! The app's UI font at a weight.
//!
//! `Font::DEFAULT` names the platform's sans-serif, not the UI font, so a label
//! built from it changes typeface as soon as it takes a weight. Build UI text
//! from [`regular`] or [`at`] instead.
//!
//! The family is fixed at launch, as the renderer's default font is: changing
//! the UI font in Preferences applies after a restart.

use iced::Font;
use iced::font::{Family, Weight};
use std::sync::OnceLock;

/// The UI family when no choice is saved.
pub const DEFAULT_FAMILY: &str = "Inter";

static LAUNCH_FAMILY: OnceLock<Family> = OnceLock::new();

/// Fix the UI family for this run from the saved choice, and return the
/// regular face for the renderer's default font. Call once, before the UI runs.
pub fn set_launch_family(name: &str) -> Font {
    let family = *LAUNCH_FAMILY.get_or_init(|| Family::name(name));
    in_family(family, Weight::Normal)
}

/// The UI font at regular weight.
pub fn regular() -> Font {
    at(Weight::Normal)
}

/// The UI font at `weight`.
pub fn at(weight: Weight) -> Font {
    let family = LAUNCH_FAMILY
        .get()
        .copied()
        .unwrap_or(Family::Name(DEFAULT_FAMILY));
    in_family(family, weight)
}

/// The chrome's monospace face (tags, badges, shortcuts): the bundled
/// [`MONO_FAMILY`](crate::active_bar::dropdown::MONO_FAMILY). Prefer it to
/// `Font::MONOSPACE`, which draws the same face only once
/// [`map_generic_monospace_for_launch`] has run.
pub fn mono() -> Font {
    in_family(
        Family::Name(crate::active_bar::dropdown::MONO_FAMILY),
        Weight::Normal,
    )
}

/// The font database the renderer shapes with.
pub type FontDatabase = iced::advanced::graphics::text::cosmic_text::fontdb::Database;

/// Point the generic monospace family of `db` at the bundled mono face, so
/// `Font::MONOSPACE` draws in the face [`mono`] names on every system (#3869).
pub fn map_generic_monospace(db: &mut FontDatabase) {
    db.set_monospace_family(crate::active_bar::dropdown::MONO_FAMILY);
}

/// [`map_generic_monospace`] on the renderer's global font system. Call once,
/// before the UI runs.
pub fn map_generic_monospace_for_launch() {
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map_generic_monospace(fonts.raw().db_mut());
}

fn in_family(family: Family, weight: Weight) -> Font {
    Font {
        family,
        weight,
        ..Font::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_family_is_kept_at_every_weight() {
        let saved = Family::name("Roboto");
        for weight in [Weight::Normal, Weight::Medium, Weight::Semibold] {
            let font = in_family(saved, weight);
            assert_eq!(font.family, saved);
            assert_eq!(font.weight, weight);
        }
    }

    #[test]
    fn the_chrome_mono_is_the_bundled_face_not_the_platform_monospace() {
        assert_ne!(mono().family, Font::MONOSPACE.family);
        assert_eq!(mono().family, Family::Name("JetBrains Mono"));
    }

    /// Chrome text set in mono uses [`mono`], never the platform monospace
    /// (#3864). Read from the source: the face is private to each view.
    #[test]
    fn chrome_mono_text_never_names_the_platform_monospace() {
        let sources = [
            ("branch_switcher.rs", include_str!("branch_switcher.rs")),
            ("chips.rs", include_str!("chips.rs")),
            ("dimension_label.rs", include_str!("dimension_label.rs")),
        ];
        for (file, source) in sources {
            assert!(
                !source.contains("Font::MONOSPACE"),
                "{file} names the platform monospace"
            );
        }
    }

    #[test]
    fn the_ui_font_is_never_the_platform_sans() {
        assert_ne!(at(Weight::Medium).family, Font::DEFAULT.family);
        assert_eq!(at(Weight::Medium).family, regular().family);
    }
}
