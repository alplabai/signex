//! The admission of a standalone journal read (IO grant series S5a, option
//! C, Hakan 2026-12-23): a process that only reads one project's journal,
//! with no project open. The configurator binds the one folder before the
//! core starts (ADR-0006 N12: confine roots are configurator input) and
//! builds this admission with that root and its epoch. The agent then uses
//! the reach it was given; it defines none.

use signex_commands::admission::{ConfineRule, Membership};
use signex_io::{BindEpoch, StoreKey};

use super::Admission;
use super::bound_roots::Recorded;
use crate::app::core::project_id::ProjectId;

impl Admission {
    /// The configurator's admission for a standalone read: `project`'s one
    /// root, `root`, which the configurator bound at `epoch`. It records no
    /// other root and offers no later bind: binding, rebinding and
    /// releasing stay a person's (`PersonOnly`), and nothing here stamps
    /// one. A root or epoch the store does not hold gains nothing: the store
    /// reaches only what it holds, so a read under a made-up one is refused
    /// there. Built only by `bootstrap/standalone_journal.rs` (the ast-grep
    /// rule `standalone-read-configurator-only`).
    pub(crate) fn standalone_read(
        membership: Membership,
        project: ProjectId,
        root: StoreKey,
        epoch: BindEpoch,
    ) -> Self {
        let (mut admission, _service) = Self::new(membership, ConfineRule::project_only());
        let recorded = admission.roots.project_bound(project, root, epoch, true);
        debug_assert!(matches!(recorded, Recorded::Bound), "a first bind");
        admission
    }
}
