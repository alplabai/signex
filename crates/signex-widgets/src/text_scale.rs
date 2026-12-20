//! The editor's text scale (#4084): one base size, the type and spacing
//! steps derived from it, and the fixed chrome lengths that keep their
//! proportion to the text. The app keeps the live value in its model and
//! hands it to each view as an argument; nothing reads it from a global.

use crate::theme_ext::{DEFAULT_BASE_SIZE, REFERENCE_BASE_SIZE, Spacing, TypeScale};

/// Text sizes, spacing steps and chrome lengths for one base size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextScale {
    /// The `body` size, in px.
    base: f32,
    /// Text sizes at this base.
    pub type_scale: TypeScale,
    /// Padding and gap steps at this base.
    pub spacing: Spacing,
}

impl TextScale {
    /// The scale at [`DEFAULT_BASE_SIZE`]: the sizes every view had before
    /// the Text size preference existed.
    pub const DEFAULT: Self = Self::from_base(DEFAULT_BASE_SIZE);

    /// Every step derived from `base`, the `body` size in px.
    pub const fn from_base(base: f32) -> Self {
        Self {
            base,
            type_scale: TypeScale::from_base(base),
            spacing: Spacing::from_base(base),
        }
    }

    /// The `body` size, in px.
    pub const fn base(&self) -> f32 {
        self.base
    }

    /// A fixed chrome length, authored in px at an 11 px base, at this
    /// base. Equal to `theme_ext::chrome_px` at the default base.
    pub const fn chrome_px(&self, px_at_reference: f32) -> f32 {
        px_at_reference * self.base / REFERENCE_BASE_SIZE
    }
}

impl Default for TextScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_ext::chrome_px;

    #[test]
    fn the_default_is_the_scale_every_view_had() {
        let scale = TextScale::DEFAULT;
        assert_eq!(scale.base(), DEFAULT_BASE_SIZE);
        assert_eq!(scale.type_scale, TypeScale::DEFAULT);
        assert_eq!(scale.spacing, Spacing::DEFAULT);
        for px in [6.0, 22.0, 42.0 * 11.0 / 12.0, 216.0 * 11.0 / 12.0] {
            assert_eq!(scale.chrome_px(px), chrome_px(px), "{px}");
        }
    }

    #[test]
    fn a_larger_base_grows_every_step() {
        let (small, large) = (TextScale::from_base(12.0), TextScale::from_base(16.0));
        assert!(large.type_scale.body > small.type_scale.body);
        assert!(large.type_scale.caption > small.type_scale.caption);
        assert!(large.spacing.m > small.spacing.m);
        assert!(large.chrome_px(22.0) > small.chrome_px(22.0));
    }
}
