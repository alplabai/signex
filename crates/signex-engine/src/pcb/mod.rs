//! Pure board edit commands (#2177).
//!
//! Each [`BoardCommand`] is applied to a [`PcbBoard`](signex_types::pcb::PcbBoard)
//! by [`BoardCommand::apply`], which returns the command that undoes it and a
//! [`BoardPatch`] naming what changed. Nothing here does IO. [`BoardEngine`] hosts a board and its
//! undo history; it is the only way an edit reaches a board (#661 slice 7).
//!
//! Commands carry absolute targets (a position, a rotation, an outline), never
//! deltas: `x + d - d` is not `x` in `f64`, and the inverse must restore the
//! board bit for bit.

pub mod align;
pub mod area;
mod batch;
mod board_sketch;
pub mod board_tools;
mod clipboard;
mod command;
pub mod component;
pub mod component_edit;
pub mod coordinate_limit;
#[cfg(test)]
mod coordinate_limit_tests;
pub mod designators;
pub mod dimension_edges;
pub mod dimension_follow;
#[cfg(test)]
mod dimension_follow_tests;
pub mod dimension_refit;
#[cfg(test)]
mod dimension_refit_kinds_tests;
#[cfg(test)]
mod dimension_refit_pads_tests;
#[cfg(test)]
mod dimension_refit_tests;
pub mod draw;
mod draw_dimension_kinds;
mod draw_free;
#[cfg(test)]
mod draw_free_tests;
pub mod drc_fix;
pub mod drill_pairs;
pub mod dxf;
pub mod eco;
mod engine;
mod error;
pub mod find;
mod footprint;
mod footprint_content;
pub mod footprint_place;
pub mod footprint_swap;
pub mod footprint_text_edit;
pub mod free_text_edit;
pub mod graphic;
mod graphics;
pub mod item_move;
mod items;
pub mod length_match;
pub mod lock;
pub mod mechanical_pairs;
mod options;
pub mod pad_swap;
mod panel;
pub mod part_place;
pub mod placement;
pub mod pour_edit;
pub mod primitive_edit;
mod provenance;
mod replace;
mod replay_guard;
pub mod reuse_block;
pub mod rooms;
pub mod route;
mod setup;
pub mod similar;
pub mod snap;
mod snap_curves;
mod snap_placed;
mod snap_points;
mod source_fill;
mod stack;
pub mod stack_edit;
pub mod via_type_store;
pub mod via_types;

#[cfg(test)]
mod board_revision_tests;
#[cfg(test)]
mod board_sketch_tests;
#[cfg(test)]
mod content_tests;
#[cfg(test)]
mod drawn_glyphs_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod footprint_cutouts_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod mechanical_pair_flip_tests;
#[cfg(test)]
mod pad_shape_tests;
#[cfg(test)]
mod pad_uuid_restore_tests;
#[cfg(test)]
mod perf_next6_tests;
#[cfg(test)]
mod replace_tests;
#[cfg(test)]
mod replay_guard_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod tests;

pub use batch::BatchRefusal;
pub use clipboard::BoardClipboard;
pub use command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
pub use engine::BoardEngine;
pub use error::{BoardCommandError, KeepoutOwner};
pub use footprint::FootprintFace;
pub use footprint_content::FootprintText;
pub use items::{BoardItem, BoardItemId, RemovedItem};
pub use provenance::BoardAtRevisionError;
pub use replace::FootprintPad;
pub use replay_guard::BoardReplayGuard;
pub use stack::{ItemLayerSizes, StackSnapshot, items_on_layer};
