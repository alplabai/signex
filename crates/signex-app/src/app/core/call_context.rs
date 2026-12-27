//! What the router tells a core command besides its operands (ADR-0006,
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
