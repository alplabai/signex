//! Footprint sketch updates — the sketch concern folded into one
//! folder, split by sub-concern (ADR-0001 D1/D2). The router
//! `updates::apply_footprint_primitive_edit` sends each sketch message
//! group to one of these modules' `apply`:
//!
//! - [`ui`] — selection + tool/mode UI.
//! - [`placement`] — numeric placement-input buffer.
//! - [`entities`] — entity placement & drag geometry.
//! - [`pad_bridge`] — sketch↔pad bridge (roles / profile / corner radius).
//! - [`constraints`] — parameters & constraints.
//! - [`tools`] — the tool-click state machine (draw / edit / transform).
//!
//! Each concern's `apply` was `pub(super)` on the former flat sibling
//! (visible to `updates`); moved one level deeper it widens to
//! `pub(in …updates)`, and the modules are exposed to the parent here
//! so the router's `sketch::<concern>::apply` call sites resolve.

pub(super) mod constraints;
pub(super) mod entities;
pub(super) mod pad_bridge;
pub(super) mod placement;
pub(super) mod redundancy;
pub(super) mod solved;
#[cfg(test)]
mod solved_tests;
pub(super) mod tools;
pub(super) mod ui;
// The parameters table (mockup row 189).
pub(super) mod parameters;
// Values on the drawing, constraint and pattern menus (mockup row 187, mockup row 188, mockup row 191).
pub(super) mod canvas_values;
// Reference (driven) dimensions and pattern mirrors (mockup row 187, mockup row 188).
pub(super) mod reference;
// Suppress and Unsuppress a constraint (mockup row 188, #2687).
pub(super) mod suppress;
// Close gap on an open profile (mockup row 190).
pub(super) mod close_gap;
// Add fillets on failing inside corners (mockup row 179d).
pub(super) mod add_fillets;
// The role of a whole closed profile (mockup row 190).
pub(super) mod profile_roles;
// Switching a pattern's kind from Properties (#2596).
pub(super) mod pattern_kind;
#[cfg(test)]
mod pattern_kind_tests;
