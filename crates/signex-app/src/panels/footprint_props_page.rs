//! The page of the footprint Properties panel (mockup row 124, Caner 2026-12-02).

/// One of the three pages the panel shows with nothing selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintPropsPage {
    /// The footprint's own fields, courtyard and silkscreen, and the 3D model.
    Footprint,
    /// Snap Options and the Grid Manager.
    SnapGrid,
    /// The sketch solve state, parameters, roles and solve warnings.
    Sketch,
}

impl FootprintPropsPage {
    /// The page the panel opens on before one was picked: the Sketch page
    /// while the editor is in Sketch mode, else the Footprint page.
    pub fn opening(in_sketch_mode: bool) -> Self {
        if in_sketch_mode {
            Self::Sketch
        } else {
            Self::Footprint
        }
    }
}
