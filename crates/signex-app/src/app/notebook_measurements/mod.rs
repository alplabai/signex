//! The Design Notebook's bench work (mockup row 199): the measurement
//! commands, answered from the project's notebook read off the UI thread,
//! and the margin lane's timeline and stale-attachment views. What a
//! reading, a timeline, a stale mark or a scope plot is lives in
//! `signex_notebook`; see `docs/NOTEBOOK_MEASUREMENTS.md`.

mod design;
mod job;
mod operands;
// The notebook tab's margin lane mounts these (mockup row 199).
pub(crate) mod views;

pub(crate) use design::DesignInputs;
pub use job::NotebookRead;
pub(crate) use job::{NotebookPlace, write_bytes};
pub(crate) use operands::{
    QUERY_IDS, attach_notebook_file, export_notebook_timeline, mark_notebook_attachment_valid,
    notebook_files_written, notebook_timing_svg, query,
};

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tests_confine;
#[cfg(test)]
pub(crate) mod tests_tab;
