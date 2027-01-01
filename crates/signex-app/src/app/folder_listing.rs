//! What the folder of a finished export holds, asked through the
//! `ArtifactSink` port under a stamp of its own, which writes nothing: the
//! fabrication outputs name the older files left beside theirs
//! (write-ledger.md, "A picked folder", "A command's export").

use std::path::Path;

use signex_io::{Listed, StoreKey};

use super::agent::WaitingCommand;
use super::command_export::action_of;
use super::export_stamp::{ExportStamp, answered_else};
use super::folder_export::named_key;
use super::picked_file::ports_of;
use super::root_binding::folder_key;
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::core::ports::effect::{Effect, EffectResult};
use crate::io_ports::FolderPick;

/// The grant to list one export's folder once. A refused grant is kept and
/// said by the listing.
pub(crate) struct FolderListing {
    grant: Result<(ExportStamp, StoreKey), String>,
}

impl Signex {
    /// Admit the window's person's listing of the folder they picked for an
    /// export.
    pub(crate) fn admit_picked_folder_listing(&self, pick: &FolderPick) -> FolderListing {
        admit_picked_folder_listing(self, pick)
    }

    /// Admit the listing of the folder `waiting` named for its export, with
    /// `confine` (an agent's) only inside that folder.
    pub(crate) fn admit_command_folder_listing(
        &self,
        waiting: &WaitingCommand,
        folder: &Path,
        confine: Option<&Path>,
    ) -> FolderListing {
        admit_command_folder_listing(self, waiting, folder, confine)
    }
}

fn admit_picked_folder_listing(app: &Signex, pick: &FolderPick) -> FolderListing {
    FolderListing {
        grant: grant_picked(app, pick),
    }
}

fn admit_command_folder_listing(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    confine: Option<&Path>,
) -> FolderListing {
    FolderListing {
        grant: grant_command(app, waiting, folder, confine),
    }
}

const NO_PORTS: &str = "no ports are installed";
const NO_KEY: &str = "its path cannot be named as a store key";

fn grant_picked(app: &Signex, folder: &Path) -> Result<(ExportStamp, StoreKey), String> {
    let ports = ports_of(app).ok_or(NO_PORTS)?;
    let key = folder_key(folder).ok_or(NO_KEY)?;
    let admitted = app
        .document_state
        .admission
        .admit_picked_folder_listing(&app.window_subject(), key.clone())
        .map_err(|refused| refused.to_string())?;
    Ok((ExportStamp::new(app, ports, admitted), key))
}

fn grant_command(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    confine: Option<&Path>,
) -> Result<(ExportStamp, StoreKey), String> {
    let ports = ports_of(app).ok_or(NO_PORTS)?;
    let key = named_key(folder).ok_or(NO_KEY)?;
    let within = confine
        .map(|dir| named_key(dir).ok_or(NO_KEY))
        .transpose()?;
    let admitted = app
        .document_state
        .admission
        .admit_command_folder_listing(
            &app.subject_of(&waiting.origin),
            &action_of(app, waiting),
            key.clone(),
            within,
        )
        .map_err(|refused| refused.to_string())?;
    Ok((ExportStamp::new(app, ports, admitted), key))
}

impl FolderListing {
    /// What the folder holds now.
    ///
    /// # Errors
    ///
    /// Why it could not be listed.
    pub(crate) async fn list(self) -> Result<Vec<Listed>, String> {
        let (stamp, key) = self.grant?;
        match stamp.ask(Effect::ListFolderByPath(key)).await? {
            EffectResult::FolderListed(Ok(listed)) => Ok(listed),
            EffectResult::FolderListed(Err(failure)) => Err(failure_text(
                &failure,
                "the folder the export went into",
                "the store could not list it",
            )),
            other => Err(answered_else(&other)),
        }
    }
}
