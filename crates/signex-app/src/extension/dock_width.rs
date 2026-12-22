//! The width an extension panel asks its side dock to open at (#4152), in
//! px at the live text scale. The dock reads it through
//! `DockArea::opening_width`; `docs/EXTENSION_API.md`, "Dock panels", has
//! the rule.

use super::ExtensionHost;
use crate::panels::PanelKind;
use crate::styles::TextScale;

impl ExtensionHost {
    /// The width in px at `text_scale` that `kind` asks its side dock to
    /// open at: its registered width in body text sizes times the body size.
    /// `None` for a panel that is not an extension's, asks no width or asks
    /// one that is not a positive number. Read from the registered kind,
    /// whichever copy of it the dock holds.
    pub(crate) fn preferred_dock_width(
        &self,
        kind: PanelKind,
        text_scale: TextScale,
    ) -> Option<f32> {
        let PanelKind::Extension(panel) = kind else {
            return None;
        };
        let em = self
            .panel(panel.key())
            .map_or(panel.preferred_width_em(), |registered| {
                registered.preferred_width_em()
            })?;
        Some(em * text_scale.base()).filter(|width| width.is_finite() && *width > 0.0)
    }

    /// Whether any installed panel asks its side dock for a width.
    pub(crate) fn asks_dock_width(&self) -> bool {
        self.points().any(|points| {
            points
                .panels
                .kinds()
                .any(|kind| kind.preferred_width_em().is_some())
        })
    }
}
