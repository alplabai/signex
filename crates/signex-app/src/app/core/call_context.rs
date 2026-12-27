//! What the router tells a core command or query besides its operands (ADR-0006,
//! "Call context and origin").

use std::path::PathBuf;

use signex_engine::StepOrigin;

/// The call a core command plans for.
#[derive(Debug)]
pub(crate) struct CallContext {
    /// The document the edit acts on.
    pub(crate) target: PathBuf,
    /// The transport of a request that may be an undo step of its own; `None`
    /// for an edit of a list, whose step is the list's, and for a run that
    /// makes no labelled step. The core decides from it whether to open one.
    pub(crate) transport: Option<StepOrigin>,
}

/// What the router tells a core query besides its operands: what the shell
/// knows and the core does not hold.
#[derive(Debug)]
pub(crate) struct QueryContext {
    /// Only the documents of an open project are listed (an agent's request,
    /// #1924).
    pub(crate) project_documents_only: bool,
    /// The documents shown in a window of their own.
    pub(crate) in_own_window: Vec<PathBuf>,
}
