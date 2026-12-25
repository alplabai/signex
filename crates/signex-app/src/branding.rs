//! What a binary built on this crate calls itself (#2958): the product name
//! every user-visible string that names the app shows, and the binary name
//! `--help`, `--version` and the stderr prefix use.
//! `docs/EXTENSION_API.md`, "Product name".

use crate::app::Signex;

/// The Community build's product name.
const DEFAULT_PRODUCT_NAME: &str = "Signex";
/// The Community build's binary name.
const DEFAULT_BINARY_NAME: &str = "signex";

/// The names a launch carries, passed to
/// [`launch::run_with`](crate::launch::run_with).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Branding {
    /// The app's name as people read it: window and dialog titles, the
    /// macOS app menu, About, the log line. Replaces the `-brand-name`
    /// catalog term.
    pub product_name: String,
    /// The command a person types: the `--help` usage line, `--version`
    /// and the `[name]` prefix of a refused launch.
    pub binary_name: String,
    /// A short edition label the title bar draws beside the mark
    /// (#4039); `None` draws nothing. Set with [`Self::with_edition`].
    edition: Option<String>,
}

impl Branding {
    /// A branding with these names. A blank name keeps the Community one.
    pub fn new(product_name: impl Into<String>, binary_name: impl Into<String>) -> Self {
        let or_default = |name: String, default: &str| {
            if name.trim().is_empty() {
                default.to_owned()
            } else {
                name
            }
        };
        Self {
            product_name: or_default(product_name.into(), DEFAULT_PRODUCT_NAME),
            binary_name: or_default(binary_name.into(), DEFAULT_BINARY_NAME),
            edition: None,
        }
    }

    /// This branding with `label` drawn beside the title bar's mark, in
    /// secondary ink (#4039). A blank label draws none.
    #[must_use]
    pub fn with_edition(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        self.edition = (!label.trim().is_empty()).then(|| label.trim().to_owned());
        self
    }

    /// The edition label beside the mark, `None` when unset.
    pub fn edition(&self) -> Option<&str> {
        self.edition.as_deref()
    }

    /// Whether this is the Community branding.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Branding {
    fn default() -> Self {
        Self {
            product_name: DEFAULT_PRODUCT_NAME.to_owned(),
            binary_name: DEFAULT_BINARY_NAME.to_owned(),
            edition: None,
        }
    }
}

impl Signex {
    /// This app under `branding`: the catalog in force names the product
    /// name, and later language switches keep it.
    #[must_use]
    pub fn with_branding(mut self, branding: Branding) -> Self {
        self.set_branding(branding);
        self
    }

    /// [`Self::with_branding`] on the app in place, for the window's boxed
    /// boot (#3797).
    pub fn set_branding(&mut self, branding: Branding) {
        let changed = *self.ui_state.branding != branding;
        *self.ui_state.branding = branding;
        if changed {
            self.relocalize_for_extensions();
        }
    }

    /// The names this launch carries.
    pub fn branding(&self) -> &Branding {
        &self.ui_state.branding
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_community_names() {
        let default = Branding::default();
        assert_eq!(default.product_name, "Signex");
        assert_eq!(default.binary_name, "signex");
        assert!(default.is_default());
    }

    #[test]
    fn a_blank_name_keeps_the_community_one() {
        let branding = Branding::new("  ", "acme");
        assert_eq!(branding.product_name, "Signex");
        assert_eq!(branding.binary_name, "acme");
        assert!(!branding.is_default());
    }

    #[test]
    fn an_edition_label_is_unset_by_default_and_blank_keeps_it_unset() {
        assert_eq!(Branding::default().edition(), None);
        assert_eq!(Branding::default().with_edition("  ").edition(), None);
        let branding = Branding::default().with_edition(" Team ");
        assert_eq!(branding.edition(), Some("Team"));
        assert!(!branding.is_default());
    }
}
