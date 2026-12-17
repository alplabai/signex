//! Canvas input handling — the `Program::update` body decomposed by
//! concern into `impl FootprintCanvas` methods. The trait `update`
//! (in the parent `canvas` module) stays a thin dispatcher that calls
//! these in the original order; behaviour is byte-identical.
//!
//! - [`camera`] — first-draw fit, Fit-to-Window, wheel zoom, pan.
//! - [`pointer`] — button-press / release / cursor-move dispatchers +
//!   the shared classification helpers (snap, drag ticks, hover tail).
//! - [`tools`] — per-tool left-press gesture arms.
//! - [`release`] — left-release commit arms (split from `tools` for
//!   the file-size cap).
//! - [`keys`] — modifier tracking + keyboard handling.
//! - [`middle_zoom`] — the middle-button drag zoom.
//! - [`centre_pick`] — the press that answers an armed centre pick.
//! - [`guide_place`] — the press that places a guide armed from the
//!   Guides +.

mod camera;
mod centre_pick;
mod guide_place;
#[cfg(test)]
pub(super) use camera::chrome_insets;
mod keys;
mod layer_graphics;
mod middle_zoom;
mod pattern_hit;
#[cfg(test)]
mod pattern_hit_tests;
mod pointer;
mod release;
mod renumber;
mod tools;
