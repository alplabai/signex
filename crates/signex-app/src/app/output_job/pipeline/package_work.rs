//! The admission of a run's package. A run is admitted on the update thread
//! as `run_output_job` over the bound roots, for the subject that asked for
//! it: one stamp for the package and, when the run clears, one grant for the
//! files of earlier runs (docs/OUTPUT_JOBS.md, "Package").

use std::sync::Arc;

use signex_i18n::Translatable;
use signex_io::StoreKey;

use super::package::zip_name;
use super::refusals::{not_admitted, outside_project};
use super::{JobRun, Layout};
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted, ClearGrant, EffectTarget};
use crate::app::core::ports::effect::InstalledPorts;
use crate::app::root_binding::folder_key;

/// The catalog row every run is admitted as.
const RUN_OUTPUT_JOB: &str = "run_output_job";

/// The store keys of one run's folders.
#[derive(Debug, Clone)]
pub(super) struct PackageKeys {
    pub(super) project: StoreKey,
    /// The output folder, before a release folder is added.
    pub(super) folder: StoreKey,
    pub(super) job_folder: StoreKey,
    /// The run's zip when it lands beside the output folder: there is no
    /// release folder and the output folder is not the job's own.
    pub(super) zip_beside: Option<StoreKey>,
}

impl PackageKeys {
    /// The keys of `layout`; `None` when a folder of it has none.
    pub(super) fn of(layout: &Layout) -> Option<Self> {
        let is_beside = layout.zip && layout.release.is_none() && layout.folder != layout.job_dir;
        let zip = zip_name(&layout.folder)
            .filter(|_| is_beside)
            .map(|name| layout.folder.with_file_name(name));
        Some(Self {
            project: folder_key(&layout.project_dir)?,
            folder: folder_key(&layout.folder)?,
            job_folder: folder_key(&layout.job_dir)?,
            zip_beside: match zip {
                Some(zip) => Some(folder_key(&zip)?),
                None => None,
            },
        })
    }

    /// The keys the run's effects may touch: its output folder and, beside
    /// it, its zip alone. It bounds keys, not where links lead, which the
    /// store checks on the disk.
    pub(super) fn target(&self) -> EffectTarget {
        let folder = self.folder.clone();
        match self.zip_beside.clone() {
            Some(file) => EffectTarget::UnderAnd { folder, file },
            None => EffectTarget::Under(folder),
        }
    }

    /// Whether every key lies below the project folder.
    fn is_in_project(&self) -> bool {
        let zip = self.zip_beside.as_ref();
        self.folder.starts_with(&self.project)
            && zip.is_none_or(|zip| zip.starts_with(&self.project) && *zip != self.project)
    }
}

/// How a run's package is written: the installed ports, and the run's own
/// stamp and grant, each spent once.
pub(crate) struct PackageWork {
    pub(super) ports: Arc<InstalledPorts>,
    pub(super) admitted: Admitted,
    pub(super) keys: PackageKeys,
    /// The grant to clear, when the run clears, or why it has none: the run
    /// then writes nothing.
    pub(super) clear: Result<Option<ClearGrant>, Translatable>,
}

/// The package work of `run`: admitted for the subject that asked for it,
/// over the roots bound now, or refused with why (nothing is written then).
pub(super) fn admit_package(app: &Signex, run: &JobRun) -> Result<PackageWork, Translatable> {
    let layout = &run.layout;
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| not_admitted(&"no ports are installed"))?;
    let keys = PackageKeys::of(layout)
        .ok_or_else(|| not_admitted(&"its output folder cannot be named as a store key"))?;
    // The stamp names places under the project's own root key only, so no
    // effect of the run can reach another bound root.
    if !keys.is_in_project() {
        return Err(outside_project(&layout.folder, &layout.project_dir));
    }
    let action = Action::of(crate::command::catalog::metadata_for_str(RUN_OUTPUT_JOB));
    let (subject, project) = (&run.asked_by, run.project);
    let admitted = app
        .document_state
        .admit_in_project(subject, &action, project, keys.target())
        .map_err(|why| not_admitted(&why))?;
    let clear = match layout.clear {
        true => app
            .document_state
            .admit_clear(subject, &action, project, keys.folder.clone())
            .map(Some)
            .map_err(|why| not_admitted(&why)),
        false => Ok(None),
    };
    Ok(PackageWork {
        ports,
        admitted,
        keys,
        clear,
    })
}
