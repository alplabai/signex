//! This computer's own record of a project's cell results, through the
//! `PersonalStore` port (ADR-0006 N11, #4205): which results file it last
//! wrote and the helper files that run used. Admitted on the update thread
//! for whoever asked, read and written on a worker. A record that cannot be
//! read is said and trusts nothing; it is never taken for "no record".

use std::path::Path;
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_io::{
    Expect, Failure, PersonalItem, PersonalKind, PersonalReadOutcome, PersonalRecord,
    PersonalWrite, WriteOutcome,
};
use signex_notebook::cell::CacheRecord;
use signex_types::lexical_path::lexically_normalize;

use crate::app::Signex;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use crate::app::picked_file::ports_of;
use crate::app::root_binding::{folder_key, perform_here};
use crate::app::store_failure::failure_text;

/// What one use of the cells may do with the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordUse {
    /// The page, and an export whose results are not kept.
    Read,
    /// A run, and an export that keeps its results.
    Save,
}

/// The admitted record of one project's results, handed to a job. Its reads
/// and writes block, on the job's own thread: a job that started saves what
/// it ran even when nobody waits for it any more, as at quit.
pub(crate) struct ResultRecord {
    /// Why there is none to ask: every read and write then answers it.
    grant: Result<Grant, String>,
}

struct Grant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    at: PersonalItem,
}

/// What a read of the record gave.
#[derive(Debug, Clone, Default)]
pub(crate) struct RecordRead {
    /// `None`: this computer recorded no results, or `unread` says why the
    /// record is not known. Either way no results file is trusted.
    pub record: Option<CacheRecord>,
    /// Why a record that may be there could not be read.
    pub unread: Option<String>,
}

/// The record of `project_dir`'s results, for `asker` to use as `reach`
/// says. The folder needs no bind.
pub(crate) fn result_record(
    app: &Signex,
    asker: &Subject,
    project_dir: &Path,
    reach: RecordUse,
) -> ResultRecord {
    // The record this run was to start with could not be read: that is the
    // answer, not the empty store it left.
    let unread = &app.ui_state.notebook_tabs.cells.unread_record;
    if let Some((_, why)) = unread.as_ref().filter(|(dir, _)| dir == project_dir) {
        let grant = Err(why.clone());
        return ResultRecord { grant };
    }
    let grant = ports_of(app)
        .ok_or_else(|| "no ports are installed".to_string())
        .and_then(|ports| Grant::over(ports, app, asker, project_dir, reach));
    ResultRecord { grant }
}

impl Grant {
    fn over(
        ports: Arc<InstalledPorts>,
        app: &Signex,
        asker: &Subject,
        project_dir: &Path,
        reach: RecordUse,
    ) -> Result<Self, String> {
        let project = folder_key(&lexically_normalize(project_dir))
            .ok_or_else(|| "the project folder has no usable path".to_string())?;
        let admission = &app.document_state.admission;
        let admitted = match reach {
            RecordUse::Read => admission.admit_result_record_read(asker, project.clone()),
            RecordUse::Save => admission.admit_result_record_save(asker, project.clone()),
        }
        .map_err(|refused| refused.to_string())?;
        let at = PersonalItem {
            kind: PersonalKind::NOTEBOOK_RESULTS,
            item: project,
        };
        Ok(Self {
            ports,
            admitted,
            at,
        })
    }

    fn run(&self, effect: Effect) -> Result<EffectResult, String> {
        let issued = effect
            .issue(&self.admitted)
            .map_err(|refused| refused.to_string())?;
        perform_here(&self.ports, issued).map_err(|no_answer| no_answer.to_string())
    }

    fn stored(&self) -> Result<Option<PersonalRecord>, String> {
        read_answer(self.run(Effect::ReadPersonal(self.at.clone()))?)
    }

    fn write(&self, bytes: Vec<u8>, expect: Expect) -> Result<(), String> {
        let write = PersonalWrite {
            at: self.at.clone(),
            bytes,
            expect,
        };
        write_answer(self.run(Effect::WritePersonal(write))?)
    }
}

impl ResultRecord {
    /// The record over `ports` alone, for the one read of the person's own
    /// store a headless run starts with.
    pub(crate) fn on_ports(
        app: &Signex,
        ports: InstalledPorts,
        asker: &Subject,
        project_dir: &Path,
    ) -> Self {
        let grant = Grant::over(Arc::new(ports), app, asker, project_dir, RecordUse::Read);
        Self { grant }
    }

    /// The record as this computer last kept it.
    pub(crate) fn read(&self) -> RecordRead {
        let stored = match self.stored() {
            Ok(stored) => stored,
            Err(why) => return RecordRead::failed(why),
        };
        let parsed = stored.map(|stored| serde_json::from_slice(&stored.bytes));
        match parsed.transpose() {
            Ok(record) => RecordRead {
                record,
                unread: None,
            },
            Err(error) => RecordRead::failed(format!("it is damaged ({error})")),
        }
    }

    /// The bytes the store holds, whatever they say.
    pub(crate) fn stored(&self) -> Result<Option<PersonalRecord>, String> {
        match &self.grant {
            Ok(grant) => grant.stored(),
            Err(why) => Err(why.clone()),
        }
    }

    /// What a write made after this must find: the record as it is now.
    pub(super) fn expected(&self) -> Result<Expect, String> {
        let stored = self.stored()?;
        Ok(stored.map_or(Expect::Absent, |stored| Expect::Version(stored.version)))
    }

    /// Keep `record` when `expect` still holds. Nothing is forced: a record
    /// another Signex wrote since stays.
    pub(super) fn keep(&self, record: &CacheRecord, expect: Expect) -> Result<(), String> {
        let bytes = serde_json::to_vec(record).map_err(|error| error.to_string())?;
        self.put(bytes, expect)
    }

    /// Write `bytes` as the record.
    pub(crate) fn put(&self, bytes: Vec<u8>, expect: Expect) -> Result<(), String> {
        match &self.grant {
            Ok(grant) => grant.write(bytes, expect),
            Err(why) => Err(why.clone()),
        }
    }
}

impl RecordRead {
    /// Say in Messages that the saved results are not used, and why.
    pub(crate) fn warn_unread(&self) {
        if let Some(why) = &self.unread {
            crate::diagnostics::log_warning(format!(
                "[notebook] saved cell results are not used: this computer's record of them \
                 could not be read: {why}"
            ));
        }
    }

    fn failed(why: String) -> Self {
        Self {
            record: None,
            unread: Some(why),
        }
    }
}

fn read_answer(answer: EffectResult) -> Result<Option<PersonalRecord>, String> {
    let read: PersonalReadOutcome = match answer {
        EffectResult::PersonalRead(read) => read,
        _ => return Err(unexpected()),
    };
    read.map_err(|failure| failure_words(&failure))
}

fn write_answer(answer: EffectResult) -> Result<(), String> {
    match answer {
        EffectResult::PersonalWritten(WriteOutcome::Written { .. }) => Ok(()),
        EffectResult::PersonalWritten(WriteOutcome::ExpectationFailed { .. }) => {
            Err("another Signex changed it at the same time".into())
        }
        EffectResult::PersonalWritten(WriteOutcome::Failed(failure)) => {
            Err(failure_words(&failure))
        }
        _ => Err(unexpected()),
    }
}

fn unexpected() -> String {
    "the store answered something else".into()
}

fn failure_words(failure: &Failure) -> String {
    match failure {
        Failure::LinkAtName => "a link sits at its name, and it is not followed".into(),
        Failure::MissingParentDir => "this computer's data folder is not there".into(),
        // The failure does not say which of the two it is.
        Failure::RefusedReference => {
            "this computer's data folder is not the one Signex opened, or a folder in it is a \
             link; if the data folder was made again, restart Signex"
                .into()
        }
        other => failure_text(other, "this project", "the store could not do it"),
    }
}
