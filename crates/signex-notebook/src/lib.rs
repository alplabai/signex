//! The Design Notebook (#2795; mockup rows 195-202, row 60b), and its
//! annotations (#2679, Annotations panel: mockup row 165).
//!
//! A project's notebook is one `.snxnbk` file in its `notebook/` folder
//! that may `#include` chapter files. A `.snxnbk` file is Typst source
//! after a TOML header between two `+++` lines; the header holds the format
//! token and the stored id of each reference, and there is no sidecar file.
//! [`NotebookFile`] reads and writes one file byte for byte.
//!
//! The Typst names the design with `#component("R7")`, `#pin("U3", "3")`
//! (or `#pin("U3.3")`) and `#net("+3V3")` ([`Reference`]) and records
//! blocks with one function per kind, `#note`, `#calculation`,
//! `#measurement`, `#issue`, `#decision`, `#bug`, `#hazard` and `#warning`,
//! each with a typed id ([`BlockId`]: `NOTE-012`, `CALC-2.1`, `MEAS-009`,
//! `ISS-004`, `DEC-002`, `BUG-003`, `HAZ-001`, `WARN-002`). The earlier
//! `#annotation(kind: "...", ...)` block is still read: [`scan`] lists its
//! blocks and every problem it met, by line, and
//! [`Filter`] picks the ones a list shows (`docs/NOTEBOOK_ANNOTATIONS.md`).
//! Each block is a review record ([`Record`], mockup row 198): the fields
//! its kind prints, a Measurement's rows with their [`Verdict`], and the
//! ids it cites ([`links`]); a failing Measurement opens an Issue
//! ([`open_failing_measurements`]). [`new_block_source`] is what an insert
//! button writes.
//!
//! [`compile`] turns [`NotebookSources`] into pages over Typst, with the
//! bundled `@signex/notebook` package and fonts only; a
//! [`CompiledNotebook`] draws a page for the preview and writes a PDF that
//! is the same file every time. [`export`] is the PDF export of mockup
//! row 202: the stale-reference check, the export settings, the pages
//! chosen, the bookmarks and the Output Job entry.
//!
//! The notebook tab reads the rest from here: the [`outline`], Typst
//! [`Highlights`], the insert toolbar's text ([`insertion_text`], its ids
//! from [`next_block_id`]), the preview's page colours
//! ([`PageColours`]), the empty state's [`Template`]s and the compile
//! status ([`NotebookStatus`]).
//!
//! [`resolve_references`] checks a file's references against a
//! [`DesignIndex`] the caller builds from the project and tells the stale
//! ones apart (renamed, deleted, missing pin), each with its fixes
//! ([`apply_fix`]); [`reference_card`] is a reference's hover card,
//! [`picker_entries`] the `@` picker and [`badges`] the schematic's
//! Notebook badges (mockup rows 196 and 197).
//!
//! Bench work (mockup row 199): [`measurement`] reads the `#measurement`
//! readings with their verdict and builds the timeline of a net, part or
//! pin; [`attachment`] reads the `#attachment` figures, their stale marks
//! and the copy into `notebook/attachments/`; [`scope`] draws a scope CSV
//! as a vector plot. [`bench`] gathers them over a notebook's files and
//! [`report`] gives the command answers (`docs/NOTEBOOK_MEASUREMENTS.md`).
//!
//! Python cells, `#python(label: "...")[```python ... ```]`, compute from
//! schematic values ([`cell`], mockup row 200); their results reach the
//! page through [`CompileOptions::cells`].
//!
//! [`generate`] builds the design report of mockup row 201 from what the
//! caller gathered about the project, as its own notebook file.
//!
//! Timing diagrams, `#wavedrom(label: "...")[```json ... ```]`, hold
//! WaveJSON drawn by `signex-wavedrom` ([`timing`], #3522); the drawings
//! reach the page through [`CompileOptions::timings`], and `#wav`
//! completes to a new one ([`block_completions`]).
//!
//! [`note`] compiles a schematic sheet's rich text note (#1114, mockup row
//! 203) in the same world and lowers it to vector paths.
//!
//! [`packages`] lists the `@preview` Typst packages bundled beside
//! `@signex/notebook` (#3030).
//!
//! UI-free and IO-free: the caller reads the files.

pub mod attachment;
pub mod bench;
pub mod cell;
pub mod edit;
pub mod export;
pub mod fold;
pub mod generate;
pub mod measurement;
pub mod note;
pub mod packages;
pub mod report;
pub mod scope;
pub mod si;
pub mod timing;

mod completion;
mod derived;
mod fenced;
mod literal;
mod timestamp;

pub use timestamp::Timestamp;

mod annotation;
mod badge;
mod block;
mod bounded;
mod calculation;
mod card;
mod card_spot;
mod compile;
mod compute;
mod date;
mod design;
mod design_notes;
mod design_picker;
mod design_read;
mod document;
mod file;
mod filter;
mod fix;
mod fonts;
mod header;
mod highlight;
mod id;
mod insert;
mod json;
mod landing;
mod lexer;
mod links;
mod location;
mod outline;
mod overdue;
mod page_flow;
mod page_map;
mod preview;
mod record;
mod reference;
mod reference_list;
mod resolution;
mod scan;
mod sources;
mod status;
mod syntax;
mod template;
mod templates;
mod world;

pub use annotation::{Annotation, AnnotationKind, Status};
pub use badge::{
    Badge, BadgeTarget, BadgeTone, BlockMention, BlockName, BlockResult, KindFlag, badge_of,
    badges, worst_tone,
};
pub use card::{
    CONTEXT_ACTIONS, CardAction, CardFacts, ReferenceCard, last_measurement, reference_card,
};
pub use card_spot::{Area, card_spot};
pub use compile::{
    Compilation, CompileOptions, CompiledNotebook, Diagnostic, DiagnosticSeverity,
    PANICKED_NOTEBOOK, PDF_CREATOR, PageImage, PageInfo, compile, compile_with_inputs,
    compile_with_inputs_watched,
};
pub use completion::{
    BlockCompletion, BlockCompletionKind, COMPLETION_MIN_PREFIX, block_completions,
};
pub use compute::{ComputeInput, Computed, compute_result};
pub use date::IsoDate;
pub use design::{DesignIndex, DesignNet, DesignPart, DesignPin, PinName, natural_order};
pub use design_notes::{DesignNote, DesignNoteKind, board_notes, sheet_notes};
pub use design_picker::{PICKER_LIMIT, PickerEntry, picker_entries};
pub use design_read::{PlacedSheet, design_index, placed_values};
pub use document::{NotebookDocument, NotebookLoad};
pub use file::{HEADER_FENCE, NotebookFile, NotebookFileError};
pub use filter::{DateWindow, Filter, newest_first};
pub use fix::{
    Fix, FixError, FixOffer, Fixed, PlannedFix, apply_fix, apply_plan, markup_text, plan_update_all,
};
pub use header::{
    Header, HeaderError, NOTEBOOK_FORMAT, NOTEBOOK_FORMAT_TIMING, NOTEBOOK_FORMAT_V1,
    StoredReference,
};
pub use highlight::{Highlights, Token};
pub use id::{BlockId, SERIAL_WIDTH};
pub use insert::{Inserted, Insertion, insertion_text, numbers_within_section};
pub use landing::{BlockLines, BlockSought, find_block};
pub use links::{
    LimitSide, Link, cited_by, failing_row, issue_for_failure, links, open_failing_measurements,
    open_failing_measurements_where, unopened_failures,
};
pub use location::{is_notebook_file, notebook_path};
pub use outline::{
    AttachmentEntry, BlockEntry, Figure, FigureKind, Outline, Section, SourceAt, outline,
    outline_of_text,
};
pub use overdue::{CompileThreadEnd, OverdueCompile, ThreadEnded};
pub use page_flow::step_reference;
pub use page_map::{
    PageHit, PagePoint, PageRect, PageReference, REFERENCE_LINK_PREFIX, SourceSpot,
    TIMING_LINK_PREFIX, reference_of_link,
};
pub use preview::{PageColours, preview_inputs};
pub use record::{
    Alternative, BugRecord, CalculationInput, CalculationRecord, Citation, DecisionRecord,
    HazardRecord, InputSource, IssueRecord, Limits, MeasurementRecord, MeasurementRow, NoteRecord,
    Record, Severity, VERDICT_WARN_MARGIN, Verdict, WarningRecord, verdict_of,
};
pub use reference::{Reference, quote};
pub use reference_list::{
    GROUP_ROWS, ReferenceGroup, ReferenceGroupKind, ReferenceRow, RowDetail, reference_groups,
};
pub use resolution::{
    ReferenceReport, ReferenceState, ResolvedReference, resolve_one, resolve_references,
};
pub use scan::{ProblemKind, SNIPPET_MAX_CHARS, ScanProblem, TITLE_MAX_CHARS, scan};
pub use sources::{LoadProblem, LoadProblemKind, NotebookSources, resolve};
pub use status::{BlockCounts, NotebookStatus, header_line_count};
pub use syntax::{Include, ReferenceAt, distinct_references, includes, references, typst_source};
pub use template::{block_ids, new_block_source, next_block_id};
pub use templates::Template;
pub use world::{PACKAGE_IMPORT, PACKAGE_NAME, PACKAGE_NAMESPACE, PACKAGE_VERSION};

/// The project folder that holds the notebooks.
pub const NOTEBOOK_DIR: &str = "notebook";
/// The extension of a notebook file.
pub const NOTEBOOK_EXTENSION: &str = "snxnbk";
/// The notebook file a project's Design Notebook opens: `design.snxnbk`
/// in [`NOTEBOOK_DIR`].
pub const DEFAULT_NOTEBOOK_FILE: &str = "design.snxnbk";

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_attachment;
#[cfg(test)]
mod tests_badges;
#[cfg(test)]
mod tests_calculation;
#[cfg(test)]
mod tests_cells;
#[cfg(test)]
mod tests_cells_escapes;
#[cfg(test)]
mod tests_cells_preview;
#[cfg(test)]
mod tests_cells_run;
#[cfg(test)]
mod tests_cells_sandbox;
#[cfg(test)]
mod tests_compile;
#[cfg(test)]
mod tests_compute;
#[cfg(test)]
mod tests_design;
#[cfg(test)]
mod tests_design_notes;
#[cfg(test)]
mod tests_file;
#[cfg(test)]
mod tests_fold;
#[cfg(test)]
mod tests_generate;
#[cfg(test)]
mod tests_generate_project;
#[cfg(test)]
mod tests_generate_report;
#[cfg(test)]
mod tests_kinds;
#[cfg(test)]
mod tests_landing;
#[cfg(test)]
mod tests_links;
#[cfg(test)]
mod tests_measure_print;
#[cfg(test)]
mod tests_measure_rows;
#[cfg(test)]
mod tests_measurement;
#[cfg(test)]
mod tests_model;
#[cfg(test)]
mod tests_packages;
#[cfg(test)]
mod tests_page_flow;
#[cfg(test)]
mod tests_page_map;
#[cfg(test)]
mod tests_records;
#[cfg(test)]
mod tests_reference_list;
#[cfg(test)]
mod tests_references;
#[cfg(test)]
mod tests_scope;
#[cfg(test)]
mod tests_timing;
#[cfg(test)]
mod tests_timing_file;
#[cfg(test)]
mod tests_timing_page;
