//! Run history kept in the `.snxout` (mockup row 114, "History"): one record
//! per run from the window, newest first, at most [`MAX_HISTORY`]. A
//! headless or agent run leaves the file as it is.

use serde::{Deserialize, Serialize};

use super::{OutputJob, OutputJobError, encode_output_job, parse_output_job};
use crate::format::UnknownFields;

/// The most runs a job keeps.
pub const MAX_HISTORY: usize = 20;

/// The most warning lines one record keeps.
pub const MAX_RECORD_WARNINGS: usize = 20;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunTrigger {
    /// Run profile, or a run from the palette.
    Manual,
    /// Run Selected: the ticked outputs only.
    Selected,
    OnSave,
    KeepUpToDate,
    BeforeClose,
    /// A CLI or agent call.
    Command,
}

impl RunTrigger {
    pub fn id(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Selected => "selected",
            Self::OnSave => "on_save",
            Self::KeepUpToDate => "keep_up_to_date",
            Self::BeforeClose => "before_close",
            Self::Command => "command",
        }
    }

    /// Whether nobody pressed anything: the run works in the background.
    pub fn is_auto(self) -> bool {
        matches!(self, Self::OnSave | Self::KeepUpToDate | Self::BeforeClose)
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunResult {
    Complete,
    /// Nothing was written.
    Stopped,
}

/// One run in the history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    /// Local time the run started, `YYYY-MM-DD HH:MM:SS`.
    pub started: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default)]
    pub variant: String,
    pub trigger: RunTrigger,
    pub result: RunResult,
    #[serde(default)]
    pub outputs: u32,
    #[serde(default)]
    pub files: u32,
    #[serde(default)]
    pub warnings: u32,
    #[serde(default)]
    pub errors: u32,
    #[serde(default)]
    pub seconds: u32,
    /// Where the files went, `/`-separated, relative to the job file's
    /// folder.
    #[serde(default)]
    pub folder: String,
    /// The zip written beside the folder, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip: Option<String>,
    /// Where a stopped run stopped: `validate`, or an output's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The files the Gerber Viewer reads, relative to `folder`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewable: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warning_lines: Vec<String>,
    #[serde(default, flatten, skip_serializing_if = "UnknownFields::is_empty")]
    pub unknown: UnknownFields,
}

impl OutputJob {
    /// Keep `record` as the newest run; the oldest past [`MAX_HISTORY`] go.
    pub fn record_run(&mut self, mut record: RunRecord) {
        record.warning_lines.truncate(MAX_RECORD_WARNINGS);
        self.history.insert(0, record);
        self.history.truncate(MAX_HISTORY);
    }

    /// Add the runs of `other`, another history of this job, that this one
    /// does not have: newest first by their start, each run once, the oldest
    /// past [`MAX_HISTORY`] dropped.
    pub fn merge_history(&mut self, other: &[RunRecord]) {
        for run in other {
            if !self.history.contains(run) {
                self.history.push(run.clone());
            }
        }
        self.history.sort_by(|a, b| b.started.cmp(&a.started));
        self.history.truncate(MAX_HISTORY);
    }
}

/// The job file `text` with `record` added to its history and the rest as it
/// is, comments and layout kept (#3247). A file whose history this cannot
/// edit in place is written whole, as [`encode_output_job`] writes it. The
/// host reads and writes the file (`app::output_job::file`). A file whose
/// newest record is `record` already (a Save of the open draft that carries
/// it landed first) comes back as it is (#3275).
pub fn with_run_record(text: &str, mut record: RunRecord) -> Result<String, OutputJobError> {
    record.warning_lines.truncate(MAX_RECORD_WARNINGS);
    let mut job: OutputJob = parse_output_job(text)?;
    if job.history.first() == Some(&record) {
        return Ok(text.to_string());
    }
    job.record_run(record.clone());
    let whole = encode_output_job(&job)?;
    match edited_in_place(text, &record) {
        Some(edited) if parse_output_job(&edited).as_ref() == Ok(&job) => Ok(edited),
        _ => Ok(whole),
    }
}

/// `text` with `record` as the first `[[history]]` table and the oldest past
/// [`MAX_HISTORY`] removed, every other line as it is; `None` when the
/// history is not an array of tables.
fn edited_in_place(text: &str, record: &RunRecord) -> Option<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    let fields: toml_edit::DocumentMut = toml::to_string(record).ok()?.parse().ok()?;
    let mut table = fields.as_table().clone();
    table.set_implicit(false);
    let history = doc
        .as_table_mut()
        .entry("history")
        .or_insert_with(|| toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new()))
        .as_array_of_tables_mut()?;
    let older: Vec<toml_edit::Table> = history.iter().cloned().collect();
    // Written where the newest record was, ahead of it.
    if let Some(position) = older.first().and_then(toml_edit::Table::position) {
        table.set_position(position);
    }
    history.clear();
    history.push(table);
    for kept in older.into_iter().take(MAX_HISTORY - 1) {
        history.push(kept);
    }
    Some(doc.to_string())
}
