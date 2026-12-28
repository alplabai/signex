//! An output written to the one file the person picked in a save dialog,
//! inside a project or not. The update thread admits the pick, which grants
//! that file alone and once; the job then lands the bytes through the
//! `ArtifactSink` port (write-ledger.md, "A picked file").

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{ArtifactWrite, Failure, PickedFileWrite, StoreKey};

use super::root_binding::folder_key;
use super::store_failure::{failure_text, unanswered};
use crate::app::Signex;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, Performer};
use crate::app::state::untrusted_file::UntrustedRead;
use crate::io_ports::{LocalRegularFiles, RegularFileRead, SavePick};

/// A picked file and the grant to write it once: [`Self::write`] consumes
/// it. A refused grant is kept and said by that write, so every export
/// words its failure in one place.
pub(crate) struct PickedFile {
    path: PathBuf,
    /// As the pick says ([`SavePick::makes_folder`]).
    makes_folder: bool,
    grant: Result<Box<PickedGrant>, String>,
}

struct PickedGrant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    key: StoreKey,
}

impl Signex {
    /// Admit the window's person's write of the file they picked. The grant
    /// needs the save dialog's own answer.
    pub(crate) fn admit_picked_file(&self, pick: &SavePick) -> PickedFile {
        admit_picked_file(self, pick)
    }
}

fn admit_picked_file(app: &Signex, pick: &SavePick) -> PickedFile {
    PickedFile {
        path: pick.to_path_buf(),
        makes_folder: pick.makes_folder(),
        grant: grant_picked_file(app, pick),
    }
}

fn grant_picked_file(app: &Signex, path: &Path) -> Result<Box<PickedGrant>, String> {
    let ports = ports_of(app).ok_or("no ports are installed")?;
    let key = folder_key(path).ok_or("its path cannot be named as a store key")?;
    let admitted = app
        .document_state
        .admission
        .admit_picked_file(&app.window_subject(), key.clone())
        .map_err(|refused| refused.to_string())?;
    Ok(Box::new(PickedGrant {
        ports,
        admitted,
        key,
    }))
}

pub(super) fn ports_of(app: &Signex) -> Option<Arc<InstalledPorts>> {
    let installed = app.effect_ports.clone();
    // A test app that installs no ports writes through the native ones, as
    // the window does.
    #[cfg(any(test, feature = "__internal_tests"))]
    let installed = installed.or_else(|| {
        let native = crate::configure::native::native_ports();
        InstalledPorts::install(native).ok().map(Arc::new)
    });
    installed
}

impl PickedFile {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Land `bytes` at the picked file, replacing a file that is there.
    /// Blocks, so a job calls it.
    ///
    /// # Errors
    ///
    /// Why nothing was written, without the path.
    pub(crate) fn write(self, bytes: &[u8]) -> Result<(), String> {
        let PickedGrant {
            ports,
            admitted,
            key,
        } = *self.grant?;
        let write = PickedFileWrite {
            file: ArtifactWrite {
                key,
                bytes: bytes.to_vec(),
                replace: true,
            },
            makes_folder: self.makes_folder,
        };
        let answer = Performer::within(&ports, admitted, |performer| {
            performer.perform(Effect::WritePickedFile(write))
        });
        match answer {
            Ok(EffectResult::ArtifactWritten(Ok(()))) => Ok(()),
            Ok(EffectResult::ArtifactWritten(Err(Failure::NoStableIdentity))) => {
                write_on_volume_without_identity(&self.path, bytes)
            }
            Ok(EffectResult::ArtifactWritten(Err(failure))) => Err(failure_text(
                &failure,
                "the file that was picked",
                "the store could not write it",
            )),
            other => Err(unanswered(other)),
        }
    }
}

/// The one branch for a picked file on a volume whose folders keep no
/// stable identity (FAT, exFAT and some network shares on Windows): the
/// direct write such an export has always had, kept by maintainer decision
/// of 2026-12-23 (write-ledger.md, "A picked file").
fn write_on_volume_without_identity(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    if let Err(UntrustedRead::NotARegularFile) = disk.read_head(path, 0) {
        return Err("it is not a regular file".into());
    }
    signex_types::atomic_io::atomic_write(path, bytes).map_err(|error| error.to_string())
}
