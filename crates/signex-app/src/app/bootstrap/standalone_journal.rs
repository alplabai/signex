//! The configurator of a standalone journal read (IO grant series S5a,
//! option C, Hakan 2026-12-23): `signex-cli agent-log` reads one journal of
//! one project folder, with no project open and no app booted. This file
//! binds the one folder named on the command line before the core starts,
//! builds the admission with that root and epoch, and installs the native
//! ports. The agent subject (the local user, `OriginClass::Agent`) then
//! gets a read stamp of the one selected journal and nothing else: it adds
//! no root, rebinds nothing and writes nothing. Nothing is journaled.

use std::path::Path;
use std::sync::Arc;

use signex_commands::admission::Subject;

use crate::app::agent::journal::read::{Report, report};
use crate::app::agent::journal::said::{UNREACHABLE, read_failure_words, unread};
use crate::app::agent::journal::summary_read::AdmittedRead;
use crate::app::agent::journal::{AccessEntry, EditEntry, Journal};
use crate::app::core::ports::admission::{Admission, NotAdmitted};
use crate::app::core::ports::effect::InstalledPorts;
use crate::app::core::project_id::ProjectId;
use crate::app::root_binding::folder_key;
use crate::configure::native::native_ports_holding;

/// The edit journal of the project folder `folder`.
///
/// # Errors
///
/// Why the journal could not be read, naming its path.
pub(crate) fn read_edit_journal(folder: &Path) -> Result<Report<EditEntry>, String> {
    let bytes = read_standalone(folder, Journal::Edits)?;
    Ok(report(bytes.as_deref()))
}

/// The access journal of the project folder `folder`.
///
/// # Errors
///
/// Why the journal could not be read, naming its path.
pub(crate) fn read_access_journal(folder: &Path) -> Result<Report<AccessEntry>, String> {
    let bytes = read_standalone(folder, Journal::Access)?;
    Ok(report(bytes.as_deref()))
}

/// Bind `folder`, admit the agent's read of `journal` in it, and read it.
pub(super) fn read_standalone(folder: &Path, journal: Journal) -> Result<Option<Vec<u8>>, String> {
    admitted_read(folder, journal)?.run()
}

/// Bind `folder` and admit the agent's read of `journal` in it.
pub(super) fn admitted_read(folder: &Path, journal: Journal) -> Result<AdmittedRead, String> {
    let unread = |why: &str| unread(folder, journal, why);
    let root = folder_key(folder).ok_or_else(|| unread("its folder has no usable path"))?;
    let (ports, epoch) = native_ports_holding(root.clone())
        .map_err(|failure| unread(&read_failure_words(&failure)))?;
    let ports = InstalledPorts::install(ports)
        .map_err(|_| unread("the configurator left out a required port"))?;
    let (membership, person) = super::new::standalone_member();
    let project = ProjectId::mint(&mut 0);
    let admission = Admission::standalone_read(membership, project, root.clone(), epoch);
    let admitted = admission
        .admit_journal_read(&Subject::agent(person), project, journal.kind())
        .map_err(|not| match not {
            // A scope refusal would name the bind state.
            NotAdmitted::Scope(_) => unread(UNREACHABLE),
            other => unread(&format!("it was not admitted: {other}")),
        })?;
    Ok(AdmittedRead::new(
        Arc::new(ports),
        admitted,
        root,
        folder,
        journal,
    ))
}
