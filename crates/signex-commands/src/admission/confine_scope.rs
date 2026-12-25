//! From a reach to the concrete confine admission stamps (ADR-0006 N12:
//! "Admission stamps an `EffectScope`"; ADR-0008 D5): the store roots the
//! configurator bound, picked by the subject's reach and what the effect
//! is for. There is no unconfined value, and a root not yet bound is a
//! refusal: admission never binds one at command time.
//!
//! - A person whose reach is the whole store (the desktop) reaches every
//!   store root bound (ADR-0008 D5: `WholeStore` is the store root the
//!   configurator bound).
//! - Every other person or agent (an agent anywhere, a headless run) is
//!   never widened: a project reference reaches the project root and the
//!   allowed roots; a document in no project the run folder and the allowed
//!   roots; a headless export target all three. The run folder never widens
//!   a project reference.
//! - Writes reach exactly the reads (ADR-0008 D5: "both parts are today's
//!   one root set"), so write lies within read for every effect.

use std::collections::BTreeSet;
use std::fmt;

use signex_io::{Confine, ConfineError, StoreKey};

use super::confine_rule::{ConfineReach, ConfineRule};
use super::subject::Subject;

/// The roots bound so far, which a confine is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfineRoots {
    /// Every store root bound (projects, loose documents, the run folder):
    /// the whole store of a desktop person.
    pub store: BTreeSet<StoreKey>,
    /// The call's project root, once bound.
    pub project: Option<StoreKey>,
    /// The roots the run allowed (`--allow-path`), bound at its start.
    pub allow: BTreeSet<StoreKey>,
    /// The folder of a run or of a document in no project, once bound.
    pub run_folder: Option<StoreKey>,
}

/// What the effect's keys are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeTarget {
    /// A file the call's project references.
    ProjectReference,
    /// A document in no project.
    ProjectlessDocument,
    /// A headless run's export target.
    ExportTarget,
}

/// The root a confine needs that is not bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootRole {
    Store,
    Project,
    RunFolder,
}

/// Why no scope is stamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeRefusal {
    /// The root is not bound yet (its bind is still running, or it was
    /// refused): the call waits or is refused, never binds.
    RootNotBound(RootRole),
    /// The `Service` rows' places are not bound by any configurator yet.
    ServiceRowsNotBound,
    Confine(ConfineError),
}

impl fmt::Display for ScopeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootNotBound(role) => write!(f, "the {role:?} root is not bound yet"),
            Self::ServiceRowsNotBound => f.write_str("the service's places are not bound"),
            Self::Confine(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ScopeRefusal {}

impl ConfineRule {
    /// The confine of an effect for `subject` over `target`, from the roots
    /// bound so far.
    ///
    /// # Errors
    ///
    /// [`ScopeRefusal`] when a root it needs is not bound, or for the
    /// service, whose places no configurator binds yet.
    pub fn confine(
        &self,
        subject: &Subject,
        target: ScopeTarget,
        roots: &ConfineRoots,
    ) -> Result<Confine, ScopeRefusal> {
        let read = match self.reach(subject) {
            ConfineReach::WholeStore if roots.store.is_empty() => {
                return Err(ScopeRefusal::RootNotBound(RootRole::Store));
            }
            ConfineReach::WholeStore => roots.store.clone(),
            ConfineReach::ProjectRoot => narrow(target, roots)?,
            ConfineReach::ServiceRows => return Err(ScopeRefusal::ServiceRowsNotBound),
        };
        Confine::new(read.clone(), read).map_err(ScopeRefusal::Confine)
    }
}

/// The reads of a subject confined to its project or run.
fn narrow(target: ScopeTarget, roots: &ConfineRoots) -> Result<BTreeSet<StoreKey>, ScopeRefusal> {
    let mut read = roots.allow.clone();
    let needed =
        |root: &Option<StoreKey>, role| root.clone().ok_or(ScopeRefusal::RootNotBound(role));
    match target {
        ScopeTarget::ProjectReference => {
            read.insert(needed(&roots.project, RootRole::Project)?);
        }
        ScopeTarget::ProjectlessDocument => {
            read.insert(needed(&roots.run_folder, RootRole::RunFolder)?);
        }
        ScopeTarget::ExportTarget => {
            if roots.project.is_none() && roots.run_folder.is_none() {
                return Err(ScopeRefusal::RootNotBound(RootRole::Project));
            }
            read.extend(roots.project.iter().chain(&roots.run_folder).cloned());
        }
    }
    Ok(read)
}
