//! What the router tells a core command or query besides its operands (ADR-0006,
//! "Call context and origin").

use std::path::PathBuf;

/// The call a core command plans for, or a core query answers.
///
/// A command's call names the document it acts on. A query's has no such
/// document and is a `CallContext<()>`: a handler of one never takes the
/// other's.
#[derive(Debug)]
pub(crate) struct CallContext<Target = PathBuf> {
    /// The document the edit acts on.
    pub(crate) target: Target,
    /// Only the documents of an open project are listed (an agent's request,
    /// #1924).
    pub(crate) project_documents_only: bool,
    /// The documents shown in a window of their own.
    pub(crate) in_own_window: Vec<PathBuf>,
}
