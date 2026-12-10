//! Python cells (mockup row 200): a `#python(label: "...")[```python ...
//! ```]` block computes from schematic values and prints its result into
//! the page. This module is everything about cells but the interpreter:
//! reading cells from the notebook ([`cells_in`]), the values they read
//! with their units ([`value_reads`], [`Quantity`]), the result cache
//! ([`CellCache`]), when cells run and what each shows ([`run_cells`],
//! [`CellState`]), the sandbox rules ([`SandboxPolicy`]), asking before a
//! notebook from outside the project runs ([`TrustAnswers`]), what the
//! page prints ([`PageCells`]) and the preview of a changed value on an
//! out-of-date plot ([`preview_svg`]). The runtime is a [`CellRunner`];
//! `docs/NOTEBOOK_CELLS.md` has the rules.

mod cache;
mod figure_preview;
mod inputs;
mod model;
mod page;
mod quantity;
mod runner;
mod sandbox;
mod schedule;
mod trust;
mod worker;

pub use cache::{
    CELL_CACHE_FORMAT, CELL_CACHE_PATH, CacheNote, CacheRecord, CachedCell, CellCache,
    cache_file_hash, cache_state, sha256_hex, source_hash, trusted_cache,
};
pub use figure_preview::{PREVIEW_GROUP_ID, PREVIEW_INK, ValueShift, preview_svg, value_shifts};
pub use inputs::{DesignValues, Field, InputValue, ValueRead, current_inputs, value_reads};
pub use model::{
    CELL_FUNCTION, CELL_LANGUAGE, CellProblem, CellProblemKind, LabelEdit, PythonCell,
    WRITTEN_LABEL_PREFIX, cells_in, label_unlabelled, notebook_cells,
};
pub use page::{PageCell, PageCells, PageFigure, PageValue, caption, note};
pub use quantity::{Quantity, Unit};
pub use runner::{
    CellError, CellRun, CellRunner, Figure, NoRuntime, RunOutput, RuntimeStatus, Script,
    ScriptedRunner,
};
pub use sandbox::{
    Access, CELL_OUTPUT_DIR, CELL_WRITE_FOLDERS, FileProbe, MAX_CELL_THREADS, OWNER_RWX,
    PolicyRoots, Refusal, RefusalKind, SANDBOX_RULE, SIGNAL_OWNER_FCNTL, SIGNAL_OWNER_IOCTL,
    SandboxPolicy, THREAD_EVENT, UNREADABLE, classify, is_inside, is_native_file, may_start_thread,
    names_signex_document, path_positions, rules_on,
};
pub use schedule::{
    CellState, CellStatus, CellSummary, InputChange, RunContext, RunReport, Trigger, cell_states,
    run_cells, state_of,
};
pub use trust::{
    RunInputs, Trust, TrustAnswers, TrustQuestion, TrustSession, cells_hash, helpers_hash,
};
pub use worker::{HelperIssue, MovedFile, OutputLimitKind, WorkerProblem};
