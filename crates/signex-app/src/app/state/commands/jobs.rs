//! The commands that edit an Export Job (#1299): `add_job_output`,
//! `set_job_output`, `set_job_profile`, `set_job_triggers` and the six
//! `set_job_gerber_*`. Each names the job by `path`. The plan says which job
//! and which edit; the run (`output_job/commands.rs`) makes it on the draft
//! when one is held, else on the file. Rules: docs/OUTPUT_JOBS.md,
//! "Commands".

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_commands::reply::JobEditReply;
use signex_i18n_ids::{Translatable, ids};
use signex_types::output_job::{OUTPUT_JOB_EXTENSION, OutputJob};

use super::job_edits::{self, JobEdit};
use super::{CommandCall, CommandPlan, PlanRefusal, job_gerber, job_profiles};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// An edit of an Export Job's content. It may run later, on the bytes the
/// file holds then.
pub(crate) struct JobPlan {
    pub(crate) job: PathBuf,
    pub(crate) edit: JobEdit,
}

impl fmt::Debug for JobPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobPlan")
            .field("job", &self.job)
            .finish_non_exhaustive()
    }
}

/// Reads one command's edit from its operands.
type ReadEdit = fn(&OperandValues) -> Result<JobEdit, String>;

/// The refusal of a command on `job`, with the reason in English.
pub(crate) fn job_refused(job: &Path, why: impl Into<String>) -> Translatable {
    let why: String = why.into();
    Translatable::new(ids::NOTICE_OUTPUT_JOB_FAILED)
        .arg("job", job.display().to_string())
        .arg("reason", why)
}

/// `Err` unless `path` names an Export Job file (`.snxout`, any case).
pub(crate) fn check_job_file(path: &Path) -> Result<(), String> {
    let extension = path.extension().and_then(|ext| ext.to_str());
    if extension.is_some_and(|ext| ext.eq_ignore_ascii_case(OUTPUT_JOB_EXTENSION)) {
        return Ok(());
    }
    Err(format!(
        "{} is not an Export Job (.snxout) file",
        path.display()
    ))
}

/// What a command answers once its edit of the file of `job` is written.
pub(crate) fn written_job_answer(job: &Path, result: Value) -> Result<Value, String> {
    edit_answer(job, true, None, result)
}

/// What a job edit answers: the job, whether it was saved, a draft's fault
/// and what the edit added. `set_job_gerber_legend_clip` serves its schema.
fn edit_answer(
    job: &Path,
    saved: bool,
    fault: Option<Option<String>>,
    result: Value,
) -> Result<Value, String> {
    let reply = JobEditReply {
        job: job.display().to_string(),
        saved,
        fault,
        result,
    };
    serde_json::to_value(reply).map_err(|error| format!("the answer could not be written: {error}"))
}

impl DocumentState {
    /// The job `path` names: a `.snxout` file in an open project's folder.
    pub(crate) fn named_job(&self, operands: &OperandValues) -> Result<PathBuf, Translatable> {
        let Some(OperandValue::Path(path)) = operands.get("path") else {
            return Err(job_refused(Path::new(""), "needs the operand `path`"));
        };
        let job = PathBuf::from(path);
        check_job_file(&job).map_err(|why| job_refused(&job, why))?;
        if self.document_project(&job).is_none() {
            let why = format!("{} is not in the folder of an open project", job.display());
            return Err(job_refused(&job, why));
        }
        Ok(job)
    }

    /// What a command answers for its edit of the held draft of `job`: not
    /// saved, and why the draft could not be saved as it is.
    pub(crate) fn held_job_answer(&self, job: &Path, result: Value) -> Result<Value, String> {
        let fault = (self.output_jobs.get(job))
            .and_then(OutputJob::fault)
            .map(|fault| fault.to_string());
        edit_answer(job, false, Some(fault), result)
    }

    /// The edit `read` takes from the operands, then the job they name: a bad
    /// value is refused before the job is judged, naming no job.
    fn plan_job(
        &self,
        operands: &OperandValues,
        read: ReadEdit,
    ) -> Result<CommandPlan, PlanRefusal> {
        let edit =
            read(operands).map_err(|why| PlanRefusal::Named(job_refused(Path::new(""), why)))?;
        let job = self.named_job(operands).map_err(PlanRefusal::Named)?;
        Ok(CommandPlan::Job(JobPlan { job, edit }))
    }

    /// `add_job_output path= kind= [name=] [profile=]`.
    pub(super) fn plan_add_job_output(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_edits::add_output)
    }

    /// `set_job_output path= name= [enabled=] [file=] [dpi=] [odb_folder=]
    /// [remove=]`.
    pub(super) fn plan_set_job_output(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_edits::change_output)
    }

    /// `set_job_profile path= profile= [from=] [to=] [remove=] [default=]
    /// [variant=] [outputs=] [validate=] [on_errors=] [on_warnings=]
    /// [folder=] [naming=] [zip=] [group_folders=] [release_folder=]
    /// [clear_folder=]`.
    pub(super) fn plan_set_job_profile(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_profiles::change_profile)
    }

    /// `set_job_triggers path= profile= [on_save=] [sources=] [wait=]
    /// [keep_up_to_date=] [before_close=] [tag=]`.
    pub(super) fn plan_set_job_triggers(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_profiles::change_triggers)
    }

    /// `set_job_gerber_units path= name= units=mm|inch`.
    pub(super) fn plan_set_job_gerber_units(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_units)
    }

    /// `set_job_gerber_format path= name= format=<integer>:<decimal>`.
    pub(super) fn plan_set_job_gerber_format(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_format)
    }

    /// `set_job_gerber_zeros path= name= zeros=leading|trailing|none`.
    pub(super) fn plan_set_job_gerber_zeros(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_zeros)
    }

    /// `set_job_gerber_layers path= name= layers=all|<id>,<id>,...`.
    pub(super) fn plan_set_job_gerber_layers(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_layers)
    }

    /// `set_job_gerber_apertures path= name= apertures=standard|macros`.
    pub(super) fn plan_set_job_gerber_apertures(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_apertures)
    }

    /// `set_job_gerber_legend_clip path= name= clip=true|false
    /// [clearance=<mm>|board]` (#4426).
    pub(super) fn plan_set_job_gerber_legend_clip(
        &self,
        _: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_job(operands, job_gerber::change_legend_clip)
    }
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
