//! Which disk a run's package goes through (IO grant series S3). A run the
//! person started in the window (Run, Run Selected, the palette's picked
//! job) is admitted on the update thread as the window's person's
//! `run_output_job` over the bound roots, and its job writes through the
//! `ArtifactSink` with that one stamp. A run nobody is there to ask (on
//! save, keep up to date, before close, the CLI, an agent) keeps the direct
//! file system: those shells install no ports yet (`disk.rs`).

use std::sync::Arc;

use signex_commands::admission::ScopeTarget;
use signex_i18n::Translatable;
use signex_types::output_job::RunTrigger;

use super::Layout;
use super::disk::{LocalDisk, outside_project};
use super::package::{Packaged, write_package};
use super::sink_disk::SinkDisk;
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget};
use crate::app::core::ports::effect::{InstalledPorts, Performer};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::folder_key;
use crate::app::state::untranslated;

/// The catalog row a person's run is admitted as.
const RUN_OUTPUT_JOB: &str = "run_output_job";

/// How a run's package is written.
pub(super) enum PackageWork {
    /// The direct file system: a run nobody is there to ask.
    Local,
    /// The `ArtifactSink`, under the person's admitted run.
    Sink {
        ports: Arc<InstalledPorts>,
        admitted: Admitted,
    },
}

impl PackageWork {
    /// Write `files` as `layout` lays them out. Blocking: the job's thread.
    /// Takes the work by value: its stamp is spent by this one run.
    pub(super) fn write(
        self,
        layout: &Layout,
        files: Vec<JobFile>,
    ) -> Result<Packaged, Translatable> {
        match self {
            Self::Local => write_package(&LocalDisk, layout, files),
            Self::Sink { ports, admitted } => Performer::within(&ports, admitted, |performer| {
                let bound = write_bound(layout);
                let disk = SinkDisk::open(performer, &layout.project_dir, &layout.folder, &bound)?;
                write_package(&disk, layout, files)
            }),
        }
    }
}

/// The folder whose key bounds every key a run probes or writes: its output
/// folder, or the folder above it when the run's zip lands beside the output
/// folder (no release folder, and the output folder is not the job's own;
/// `package.rs`, `build_zip`). Admission stamps the run `Under` this key, so
/// `Effect::issue` refuses any key outside it. It bounds keys, not where
/// links lead: `SinkDisk` holds every place under the output folder to where
/// that folder really lies, and every other place to where this one does.
pub(super) fn write_bound(layout: &Layout) -> std::path::PathBuf {
    let zip_beside = layout.zip && layout.release.is_none() && layout.folder != layout.job_dir;
    match (zip_beside, layout.folder.parent()) {
        (true, Some(above)) => above.to_path_buf(),
        _ => layout.folder.clone(),
    }
}

/// Whether the person started the run in the window.
pub(super) fn by_person(trigger: RunTrigger, waiting: bool) -> bool {
    !waiting && matches!(trigger, RunTrigger::Manual | RunTrigger::Selected)
}

impl Signex {
    /// The package work of a run the person started: admitted over the
    /// roots bound now, or refused with why (nothing is written then).
    pub(super) fn admit_person_package(
        &self,
        layout: &Layout,
    ) -> Result<PackageWork, Translatable> {
        let refused =
            |why: String| untranslated(format!("the outputs were not admitted for writing: {why}"));
        let ports = self
            .effect_ports
            .clone()
            .ok_or_else(|| refused("no ports are installed".to_string()))?;
        let project = self
            .document_state
            .projects
            .iter()
            .find(|project| project.path.parent() == Some(layout.project_dir.as_path()))
            .map(|project| project.id);
        let bound = folder_key(&write_bound(layout))
            .ok_or_else(|| refused("its output folder cannot be named as a store key".into()))?;
        // The stamp names a folder under the project's own root key only, so
        // no effect of the run can reach another bound root.
        let in_project =
            folder_key(&layout.project_dir).is_some_and(|root| bound.starts_with(&root));
        if !in_project {
            return Err(outside_project(&layout.folder, &layout.project_dir));
        }
        let action = Action::of(crate::command::catalog::metadata_for_str(RUN_OUTPUT_JOB));
        let admitted = self
            .document_state
            .admission
            .admit(
                &self.window_subject(),
                &action,
                None,
                project,
                ScopeTarget::ProjectReference,
                EffectTarget::Under(bound),
            )
            .map_err(|why| refused(why.to_string()))?;
        Ok(PackageWork::Sink { ports, admitted })
    }
}
