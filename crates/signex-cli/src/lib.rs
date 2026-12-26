//! Signex headless command runner (#1923).
//!
//! Runs catalog commands by id against a project with no window, through
//! `signex_app::headless`: JSON Lines in, one JSON result line out per
//! command. A running Signex that has the project open takes the commands
//! instead (#1924: `route`, `attach`). The security rules (no writes without `--save`, path confinement,
//! capability groups, input limits, audit log) live in [`policy`], [`confine`],
//! `signex_commands::capability` and [`input`]; see `docs/CLI.md`.

pub mod agent_log;
mod attach;
pub mod catalog;
mod channel;
pub mod cli;
pub mod confine;
mod edits;
pub mod input;
pub mod policy;
pub mod protocol;
mod roots;
mod route;
mod run;
mod scrub;
mod session;

pub use run::{RunReport, run};

// The API a downstream binary builds its own attached runner from (see
// `docs/BUILDING_ON_SIGNEX_APP.md`). The modules stay private; only these
// items are public.

/// A run attached to a running Signex, under a client name the caller picks.
pub use attach::Attached;
/// One open connection to a running Signex, which an [`Attached`] run sends
/// its commands on.
pub use channel::Connection;
/// Authorizes each edit of an `apply_edits` call as a command of its own.
pub use edits::authorize_edits;
/// The files the `document` operands of a command name, each confined.
pub use edits::named_document_paths;
/// A project's folder and the roots a run may name paths in.
pub use roots::folder_and_roots;
/// A `changed` list without the files outside the allowed folders.
pub use scrub::scrub_changed;
/// An answer without what names a file outside the allowed folders, judged by
/// the command's declared path keys.
pub use scrub::scrub_command;
/// [`scrub_command`] for an answer whose command is not known: every row's
/// path keys together.
pub use scrub::scrub_data;
