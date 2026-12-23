//! The admission of a run's package (IO grant series S3, every trigger since
//! slice 5a). A run is admitted on the update thread as `run_output_job`
//! over the bound roots, for the subject that asked for it, and its job
//! writes through the `ArtifactSink` with that one stamp.

use std::path::PathBuf;
use std::sync::Arc;

use signex_commands::admission::{ScopeTarget, Subject};
use signex_i18n::{Translatable, ids};

use super::disk::{LocalDisk, outside_project};
use super::package::{Packaged, write_package};
use super::sink_disk::SinkDisk;
use super::{JobRun, Layout};
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget};
use crate::app::core::ports::effect::{InstalledPorts, Performer};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::folder_key;

/// The catalog row every run is admitted as.
const RUN_OUTPUT_JOB: &str = "run_output_job";

/// How a run's package is written: the installed ports, under the run's own
/// stamp.
pub(crate) struct PackageWork {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
}

impl PackageWork {
    /// Write `files` as `layout` lays them out. Blocking: the job's thread.
    /// Takes the work by value: its stamp is spent by this one run.
    pub(super) fn write(
        self,
        layout: &Layout,
        files: Vec<JobFile>,
    ) -> Result<Packaged, Translatable> {
        Performer::within(&self.ports, self.admitted, |performer| {
            let bound = write_bound(layout);
            let disk = SinkDisk::open(performer, &layout.project_dir, &layout.folder, &bound)?;
            // Clear deletes on the direct file system on every run.
            write_package(&disk, &LocalDisk, layout, files)
        })
    }
}

/// The folder whose key bounds every key a run probes or writes: its output
/// folder, or the folder above it when the run's zip lands beside the output
/// folder (no release folder, and the output folder is not the job's own;
/// `package.rs`, `build_zip`). Admission stamps the run `Under` this key, so
/// `Effect::issue` refuses any key outside it. It bounds keys, not where
/// links lead: `SinkDisk` holds every place under the output folder to where
/// that folder really lies, and every other place to where this one does.
pub(super) fn write_bound(layout: &Layout) -> PathBuf {
    let zip_beside = layout.zip && layout.release.is_none() && layout.folder != layout.job_dir;
    match (zip_beside, layout.folder.parent()) {
        (true, Some(above)) => above.to_path_buf(),
        _ => layout.folder.clone(),
    }
}

/// Who `run` is admitted as: the caller that waits for it, else the
/// window's person (only the window starts runs on save, to keep outputs up
/// to date and before close).
fn subject_of_run(app: &Signex, run: &JobRun) -> Subject {
    match &run.waiting {
        Some(waiting) => app.subject_of(&waiting.origin),
        None => app.window_subject(),
    }
}

/// The package work of `run`: admitted over the roots bound now, or refused
/// with why (nothing is written then).
pub(super) fn admit_package(app: &Signex, run: &JobRun) -> Result<PackageWork, Translatable> {
    let layout = &run.layout;
    let refused =
        |why: String| Translatable::new(ids::OUTPUT_JOB_PACKAGE_NOT_ADMITTED).arg("why", why);
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| refused("no ports are installed".to_string()))?;
    let bound = folder_key(&write_bound(layout))
        .ok_or_else(|| refused("its output folder cannot be named as a store key".into()))?;
    // The stamp names a folder under the project's own root key only, so
    // no effect of the run can reach another bound root.
    let in_project = folder_key(&layout.project_dir).is_some_and(|root| bound.starts_with(&root));
    if !in_project {
        return Err(outside_project(&layout.folder, &layout.project_dir));
    }
    let action = Action::of(crate::command::catalog::metadata_for_str(RUN_OUTPUT_JOB));
    let admitted = app
        .document_state
        .admission
        .admit(
            &subject_of_run(app, run),
            &action,
            None,
            Some(run.project),
            ScopeTarget::ProjectReference,
            EffectTarget::Under(bound),
        )
        .map_err(|why| refused(why.to_string()))?;
    Ok(PackageWork { ports, admitted })
}
