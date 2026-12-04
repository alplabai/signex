//! The faces of the app chrome, moved out of `styles/` and the smaller
//! surfaces so those files hold no hand-built style. Each submodule is a
//! group of faces: [`strips`] the shell (docks, bars, the modal card, dock
//! tabs, menu rows), [`graphite`] the Graphite surfaces (pill, key cap, card,
//! field), [`buttons`] the token buttons and button cells, [`fields`] the
//! read-only and search-input faces, [`dialog_faces`] a dialog body's parts,
//! [`dock_faces`] the rail and a fill ruled on one edge, [`paint`] the token
//! colour conversion and the colour maths over tokens. `styles::` keeps a
//! thin delegate or re-export for every public face, so no caller changes.

pub mod buttons;
pub mod dialog_faces;
pub mod dock_faces;
pub mod fields;
pub mod graphite;
pub mod paint;
pub mod strips;
