//! Signex EDA — library face of the application binary.
//!
//! `main.rs` is a thin wrapper that calls into this crate; the real
//! contents live here so that integration tests in `tests/` can
//! `use signex_app::*` and exercise dispatchers without spinning up
//! the iced runtime.
//!
//! API for a non-GUI caller (#1933): [`headless`] (boot without a window,
//! run commands by id), with [`config_root`]'s override,
//! [`fonts::catalog::install_before_boot`], [`task_driver`] and
//! [`io_ports`]. API for a binary built on this crate (#2495): [`launch`]
//! and [`extension`] (docs/EXTENSION_API.md). Everything else is `pub` only
//! so integration tests in `tests/` can reach engine state, dispatch
//! handlers, dirty bits and panel context: that is test harness, not API.

// `clippy::let_underscore_must_use` (Cargo.toml `[lints.clippy]`, GH #99
// part 1) is warn-level in production code on purpose — it flags the 13
// pre-existing discarded-`Result` sites tracked separately, plus it would
// re-catch a regression of the `let _ = self.handle_x(...)` class this PR
// just fixed. In-src `#[cfg(test)] mod tests { ... }` blocks are a much
// noisier, lower-stakes surface (assertions like `let _ = fallible_call();`
// are routine test-setup idiom, not a production Task getting dropped), so
// suppress it there rather than let ~30 test-only warnings dilute the
// production signal.
#![cfg_attr(test, allow(clippy::let_underscore_must_use))]

pub mod about;
pub mod about_modal;
pub mod active_bar;
pub mod altium_import;
pub mod annotate_undo;
pub mod app;
pub mod autosave;
pub mod board_3d_shader;
pub mod board_view_prefs;
pub mod bom_overage;
pub mod branding;
pub mod canvas;
pub(crate) mod canvas_mark_groups;
pub(crate) mod canvas_marks;
pub(crate) mod canvas_overlays;
pub(crate) mod choice;
pub mod chrome;
pub mod command;
pub mod config_root;
pub mod configure;
pub mod diagnostics;
pub mod dock;
pub mod document_panes;
pub mod document_viewer;
pub mod double_click;
pub mod extension;
pub mod feature_flags;
pub mod find_replace;
pub mod find_similar;
pub mod first_run_tour;
pub mod fonts;
pub mod frame_probe;
pub mod gpu_backend;
pub mod gpu_check;
pub mod headless;
pub(crate) mod hover_hold;
pub mod icons;
#[cfg(feature = "input-bench")]
pub mod input_bench;
pub mod input_bench_env;
pub mod io_ports;
pub mod library_import;
pub mod pan_zoom_bench;
pub mod paste_array;
pub mod paste_prefs;
pub mod pcb_defaults_prefs;
pub mod smart_paste;
// Crate-internal: `IgnoreResult` is an in-tree convention, not part of
// this crate's API surface, so the module stays private.
mod ignore;
pub mod keyboard_shortcuts_modal;
pub mod keymap;
#[cfg(test)]
pub(crate) mod keypad_probe;
pub mod kit;
pub mod launch;
pub mod layer_strip_prefs;
#[cfg(test)]
pub(crate) mod layout_probe;
pub mod library;
#[cfg(test)]
pub(crate) mod log_probe;
pub mod menu_bar;
mod numeric_field;
mod oversize_text;
pub mod panels;
pub mod passive_calculator_modal;
pub mod pcb_canvas;
pub mod persist;
pub mod pinned_projects;
pub(crate) mod polygon_path;
pub mod preferences;
pub(crate) mod preview_gesture;
pub mod project_thumbnail;
pub mod recent_projects;
pub mod render_config;
pub mod renderer_scene_canvas;
pub mod rule_profiles;
pub mod sample_project;
pub mod scene_generation;
pub(crate) mod scene_glyph_shader;
pub mod scene_gpu_upload;
mod scene_line_snap;
pub mod scene_shader;
pub mod schematic_gpu;
pub mod schematic_runtime;
#[cfg(test)]
mod selection_guard_tests;
pub mod start_screen;
pub mod startup_args;
pub mod status_bar;
pub mod styles;
pub mod symbol_fill_prefs;
pub mod tab_bar;
pub mod task_driver;
#[cfg(any(test, feature = "__internal_tests"))]
pub mod test_adapter;
#[cfg(any(test, feature = "__internal_tests"))]
pub mod test_gui;
#[cfg(test)]
pub(crate) mod test_scope;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod text_overbar;
pub mod text_size;
pub(crate) mod text_trunc;
pub mod toolbar;
pub mod ui_scale;
pub mod undo_depth;
pub(crate) mod widget_ids;
pub mod workspace_layouts;
