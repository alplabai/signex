//! What the router tells a core command besides its operands (ADR-0006,
//! "Call context and origin").

use std::path::PathBuf;

/// The call a core command plans for.
#[derive(Debug)]
pub(crate) struct CallContext {
    /// The document the edit acts on.
    pub(crate) target: PathBuf,
}
