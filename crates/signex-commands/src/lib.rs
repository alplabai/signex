//! The command vocabulary shared by the application core and every front end
//! (ADR-0006, epic #2326): the types a command, its shortcut, its operands
//! and its reply are described with, and the wire agents send them on.
//! UI-free: front ends convert their toolkit's input into these types on
//! their side.

pub mod admission;
pub mod agent;
pub mod capability;
pub mod catalog;
mod command_id;
mod document_target;
#[cfg(test)]
mod modifier_tests;
mod outcome;
mod pcb_targets;
pub mod permission;
mod platform;
pub mod reply;
mod shortcut;
#[cfg(test)]
mod spelling_tests;
pub mod write_footprint;

pub use command_id::{AppCommandId, EXTENSION_ID_PREFIX, is_extension_id, is_extension_name};
pub use document_target::DocumentTarget;
pub use outcome::CommandOutcome;
pub use pcb_targets::PcbTargets;
pub use platform::Platform;
pub use shortcut::{Modifiers, ShortcutContext};
