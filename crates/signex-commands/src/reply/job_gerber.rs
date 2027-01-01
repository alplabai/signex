//! The answer of `set_job_gerber_legend_clip` (#4426): the Gerber output's
//! settings after the edit, in the answer every job edit gives. The other
//! `set_job_gerber_*` commands answer the same settings, built by the same
//! code, without a schema yet.

use schemars::JsonSchema;
use serde::Serialize;

/// What a job edit answers: where the edit went and what it `result`ed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct JobEditReply<R> {
    /// The job's file.
    pub job: String,
    /// `true`: written to the file. `false`: made on the job's draft in its
    /// tab, unsaved.
    pub saved: bool,
    /// Only for an edit of the draft: why the job cannot run as it is,
    /// `null` when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<Option<String>>,
    pub result: R,
}

/// A Gerber output's settings after a `set_job_gerber_*` edit.
pub type JobGerberReply = JobEditReply<JobGerberSettings>;

/// The settings of one Gerber output.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct JobGerberSettings {
    /// The output's name.
    pub output: String,
    /// `mm` or `inch`.
    pub units: String,
    /// Integer and decimal digits, such as `4:6`.
    pub format: String,
    /// `leading`, `trailing` or `none`.
    pub zeros: String,
    /// `all`, or the layer ids written.
    pub layers: String,
    /// `standard` or `macros`.
    pub apertures: String,
    /// Whether the legend is cut at the mask openings; `null` is the
    /// board's own setting.
    pub legend_clip: Option<bool>,
    /// How far past each opening the cut reaches, in mm; `null` is the
    /// board's own clearance.
    pub legend_clearance_mm: Option<f64>,
}
