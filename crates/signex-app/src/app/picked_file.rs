//! An output written to the one file the person picked in a save dialog,
//! inside a project or not. The update thread admits the pick, which grants
//! that file alone and once; the export's task then lands the bytes through
//! the `ArtifactSink` port (write-ledger.md, "A picked file").

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{
    ArtifactWrite, Failure, FileByPathWrite, FileNotWritten, PickedFileWrite, StoreKey,
};

use super::export_stamp::{ExportStamp, answered_else};
use super::root_binding::folder_key;
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use crate::io_ports::SavePick;
use crate::io_ports::worker::run_job;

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
    stamp: ExportStamp,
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
    let stamp = ExportStamp::new(app, ports, admitted);
    Ok(Box::new(PickedGrant { stamp, key }))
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

    /// Land `bytes` at the picked file, replacing a file that is there but
    /// never a link, except on a volume without stable identity.
    ///
    /// # Errors
    ///
    /// Why nothing was written, without the path.
    pub(crate) async fn write(self, bytes: Vec<u8>) -> Result<(), String> {
        let grant = self.grant?;
        let file = ArtifactWrite {
            key: grant.key.clone(),
            bytes,
            replace: true,
        };
        let write = PickedFileWrite {
            file: file.clone(),
            makes_folder: self.makes_folder,
        };
        match grant.stamp.ask(Effect::WritePickedFile(write)).await? {
            EffectResult::ArtifactWritten(Ok(())) => Ok(()),
            EffectResult::ArtifactWritten(Err(Failure::NoStableIdentity)) => {
                grant.write_by_path(file).await
            }
            EffectResult::ArtifactWritten(Err(failure)) => Err(said(&failure)),
            other => Err(answered_else(&other)),
        }
    }

    /// [`Self::write`] of the bytes `make` makes on a worker; nothing is
    /// written when it makes none.
    ///
    /// # Errors
    ///
    /// Why there are no bytes, or as [`Self::write`].
    pub(crate) async fn write_made(
        self,
        make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    ) -> Result<(), String> {
        let bytes = run_job(make).await??;
        self.write(bytes).await
    }
}

impl PickedGrant {
    /// The one branch for a picked file on a volume whose folders keep no
    /// stable identity (FAT, exFAT and some network shares on Windows): the
    /// write by path such an export has always had, a link at the name
    /// replaced and the file behind it kept, by maintainer decision of
    /// 2026-12-23 (write-ledger.md, "A picked file").
    async fn write_by_path(&self, file: ArtifactWrite) -> Result<(), String> {
        let write = FileByPathWrite {
            file,
            replaces_link: true,
        };
        let written = match self.stamp.ask(Effect::WriteFileByPath(write)).await? {
            EffectResult::FileByPathWritten(written) => written,
            other => return Err(answered_else(&other)),
        };
        written.map_err(|refused| match refused {
            FileNotWritten::NotAFile => "it is not a regular file".into(),
            FileNotWritten::AlreadyThere => "a file is there already".into(),
            FileNotWritten::FolderNotMade(failure) | FileNotWritten::Failed(failure) => {
                said(&failure)
            }
        })
    }
}

fn said(failure: &Failure) -> String {
    failure_text(
        failure,
        "the file that was picked",
        "the store could not write it",
    )
}
