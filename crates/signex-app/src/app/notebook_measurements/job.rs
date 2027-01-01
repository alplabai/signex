//! The work behind the measurement commands, off the UI thread: read the
//! project's notebook (the notebook file, its chapters and the attachments
//! they name), set the design's part values, and answer, export or write.
//! What it reads and decides is `signex_notebook`'s; this is the IO.
//!
//! While the notebook tab holds the notebook file's text, that text is the
//! notebook file: an edit of it is handed back to go through the tab
//! (written on Save, like any edit), never written behind it, and an edit
//! of a chapter is refused.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_notebook::attachment::{
    AttachmentKind, attachment_call, folder_for, mark_still_valid, plan_copy,
};
use signex_notebook::bench::record;
use signex_notebook::edit::{StaleTarget, append_call, locate};
use signex_notebook::report::{attachments_report, measurements_report, timeline_report};
use signex_notebook::{
    DEFAULT_NOTEBOOK_FILE, LoadProblem, LoadProblemKind, NOTEBOOK_DIR, NotebookFile,
    NotebookSources, Reference,
};

use super::design::DesignInputs;
use crate::app::agent::WaitingCommand;
use crate::app::command_export::{CommandRoute, FileRefusal};
use crate::app::document_ids::{Landing, write_file_in};
use crate::app::handlers::document_files::{PageExpect, PageFile};
use crate::app::notebook_project::{because, read_notebook_file};
use crate::app::notebook_tab::{timing_svg_answer, timing_svg_refused};
use crate::app::state::ProjectId;
use crate::persist::ContentHash;

/// What a command asks of the notebook.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ask {
    /// `notebook_measurements`.
    Measurements,
    /// `notebook_attachments`.
    Attachments,
    /// `notebook_timeline`.
    Timeline {
        reference: Reference,
        quantity: Option<String>,
    },
    /// `export_notebook_timeline`: the timeline's list as CSV at `path`,
    /// over a file there only with `replace`.
    ExportTimeline {
        reference: Reference,
        quantity: Option<String>,
        path: PathBuf,
        replace: bool,
    },
    /// `mark_notebook_attachment_valid`.
    MarkValid(StaleTarget),
    /// `attach_notebook_file`: copy `from` into `notebook/attachments/` and
    /// add its figure at the end of the notebook file.
    Attach {
        from: PathBuf,
        folder: Option<String>,
        caption: String,
        targets: Vec<Reference>,
    },
    /// `notebook_timing_svg` (#3522): the timing block `label` as SVG,
    /// written to `path` when there is one.
    TimingSvg {
        label: String,
        path: Option<PathBuf>,
    },
}

/// One command's work, captured in `update`.
pub(crate) struct Job {
    pub(crate) ask: Ask,
    pub(crate) project_dir: PathBuf,
    /// `None` when the project has no sheet: then nothing is stale.
    pub(crate) design: Option<DesignInputs>,
    /// The notebook file's text as the notebook tab holds it, when it holds
    /// one: read in place of the file on disk, and edited through the tab.
    pub(crate) held: Option<String>,
    /// The project folder a headless or agent run reads only inside
    /// (#2172, #3020); `None` for a person.
    pub(crate) confine: Option<PathBuf>,
    /// The notebook's files are written through the document store once the
    /// job landed; `false` in a shell without ports, whose job writes them.
    pub(crate) plans_writes: bool,
}

/// What a job did: the answer, the files the document store writes before
/// it is given, and the edit of the notebook file that goes through the
/// notebook tab.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Done {
    pub(crate) answer: Value,
    pub(crate) edits: Edits,
}

/// What of the project's notebook a job leaves to do.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Edits {
    /// In order: a file is written only when those before it were.
    pub(crate) writes: Vec<PageFile>,
    pub(crate) tab: Option<TabEdit>,
}

/// An edit of the notebook file the tab holds, made again on the tab's text
/// as it is when the job lands, so what was typed meanwhile stays (#3019).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TabEdit {
    /// Mark still valid: the call `target` names stores `values`.
    MarkValid {
        target: StaleTarget,
        values: signex_notebook::attachment::DesignValues,
    },
    /// Attach file: `call` at the end of the notebook file.
    Append { call: String },
}

impl TabEdit {
    /// The notebook file text `doc` holds with the edit made, or why it
    /// cannot be: the call is in a chapter now, or no longer there.
    pub(crate) fn apply(
        &self,
        doc: &signex_notebook::NotebookDocument,
    ) -> Result<String, Translatable> {
        let text = match doc.written_text() {
            Some(Ok(text)) => text,
            _ => return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN)),
        };
        match self {
            TabEdit::Append { call } => Ok(append_call(&text, call)),
            TabEdit::MarkValid { target, values } => {
                let what = match target {
                    StaleTarget::Attachment(file) => format!("the attachment {file}"),
                    StaleTarget::Reading(id) => format!("the reading {id}"),
                };
                let not_found =
                    || Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_FOUND).arg("what", what.clone());
                let found = record(&doc.compile_sources());
                let (file, line) = locate(&found, target).ok_or_else(not_found)?;
                if file != DEFAULT_NOTEBOOK_FILE {
                    return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_CHAPTER_HELD)
                        .arg("file", format!("{NOTEBOOK_DIR}/{file}")));
                }
                mark_still_valid(&text, line, values).ok_or_else(not_found)
            }
        }
    }
}

/// A command's work landed: answer the caller that waits on it.
#[derive(Debug, Clone)]
pub struct NotebookRead {
    pub(crate) waiting: WaitingCommand,
    /// The project file the command named, for the reply's gate.
    pub(crate) project: PathBuf,
    pub(crate) project_id: ProjectId,
    pub(crate) answer: Arc<Result<Done, Translatable>>,
    /// The file an export made and has not written.
    pub(crate) unwritten: UnwrittenExport,
    /// Whether that file is written, which is reported also after the session
    /// ended.
    pub(crate) is_exported: bool,
}

/// The file of an export and how it lands, taken once by the step that writes
/// it.
#[derive(Clone, Default)]
pub(crate) struct UnwrittenExport(Arc<Mutex<Option<(ExportFile, CommandRoute)>>>);

impl UnwrittenExport {
    pub(crate) fn new(file: Option<(ExportFile, CommandRoute)>) -> Self {
        Self(Arc::new(Mutex::new(file)))
    }

    pub(crate) fn take(&self) -> Option<(ExportFile, CommandRoute)> {
        let mut file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        file.take()
    }
}

impl std::fmt::Debug for UnwrittenExport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnwrittenExport").finish_non_exhaustive()
    }
}

/// Do `job`: the command's answer and the file its export writes before the
/// answer is given, or why it was refused.
pub(crate) fn run(job: Job) -> Result<(Done, Option<ExportFile>), Translatable> {
    let folder = job.project_dir.join(NOTEBOOK_DIR);
    let (mut sources, problems) =
        load(&folder, job.held.as_deref(), job.confine.as_deref()).map_err(because)?;
    if let Some(design) = &job.design {
        sources.set_design_values(design.values());
    }
    let held = job.held.is_some();
    let place = NotebookPlace {
        folder: &folder,
        confine: job.confine.as_deref(),
        plans_writes: job.plans_writes,
    };
    let notebook = format!("{NOTEBOOK_DIR}/{DEFAULT_NOTEBOOK_FILE}");
    let mut edits = Edits::default();
    let mut export = None;
    let mut answer = match job.ask {
        Ask::Measurements => to_value(&measurements_report(&sources))?,
        Ask::Attachments => to_value(&attachments_report(&sources))?,
        Ask::Timeline {
            reference,
            quantity,
        } => to_value(&timeline_report(&sources, &reference, quantity.as_deref()))?,
        Ask::ExportTimeline {
            reference,
            quantity,
            path,
            replace,
        } => {
            let report = timeline_report(&sources, &reference, quantity.as_deref());
            let shown = path.display().to_string();
            export = Some(ExportFile {
                of: ExportOf::Timeline,
                path,
                bytes: report.csv.into_bytes(),
                replace,
            });
            json!({ "path": shown, "readings": report.timeline.readings })
        }
        Ask::MarkValid(target) => {
            let (value, edited) = mark_valid(&place, &sources, &target, held)?;
            edits = edited;
            value
        }
        Ask::Attach {
            from,
            folder: asked,
            caption,
            targets,
        } => {
            let (value, edited) = attach(
                &place,
                &sources,
                &from,
                asked.as_deref(),
                &caption,
                &targets,
                held,
            )?;
            edits = edited;
            value
        }
        Ask::TimingSvg { label, path } => {
            let (value, svg) = timing_svg_answer(&sources, &label, path.as_deref())?;
            export = path.zip(svg).map(|(path, bytes)| ExportFile {
                of: ExportOf::TimingSvg(label),
                path,
                bytes,
                replace: true,
            });
            value
        }
    };
    answer["notebook"] = json!(notebook);
    answer["load_problems"] = to_value(&problems)?;
    Ok((Done { answer, edits }, export))
}

/// The file an export command made, still to be written.
pub(crate) struct ExportFile {
    of: ExportOf,
    path: PathBuf,
    bytes: Vec<u8>,
    replace: bool,
}

/// What an [`ExportFile`] holds.
enum ExportOf {
    /// A timeline's list.
    Timeline,
    /// The drawing of the timing block of this label.
    TimingSvg(String),
}

impl ExportFile {
    /// Write the file as `route` says, before the command is answered.
    ///
    /// # Errors
    ///
    /// Why it was not written.
    pub(crate) async fn write(self, route: CommandRoute) -> Result<(), Translatable> {
        let Self {
            of,
            path,
            bytes,
            replace,
        } = self;
        let written = route.write_file(&path, bytes, replace).await;
        written.map_err(|refusal| match of {
            ExportOf::Timeline => timeline_refused(&path, refusal),
            ExportOf::TimingSvg(label) => timing_svg_refused(&label, &path, refusal),
        })
    }
}

/// Why a timeline was not written to `path`.
fn timeline_refused(path: &Path, refusal: FileRefusal) -> Translatable {
    because(match (refusal, path.parent()) {
        (FileRefusal::FolderNotMade(why), Some(folder)) => {
            format!("the folder {} was not made: {why}", folder.display())
        }
        (refusal, _) => refusal
            .worded(|why| format!("the timeline was not written to {}: {why}", path.display())),
    })
}

/// The notebook file (as the tab holds it, when it does), its chapters and
/// the attachments they name. Refused when the notebook file itself cannot
/// be read; a chapter or attachment that cannot is listed, and an
/// attachment missing from the folder is what the answer reports as
/// missing.
fn load(
    folder: &Path,
    held: Option<&str>,
    confine: Option<&Path>,
) -> Result<(NotebookSources, Vec<LoadProblem>), String> {
    // The tab's text came from the person's read, which is not confined: a
    // confined run takes it only when the notebook file's place is inside
    // the project, as the compile does (#3080).
    if let (Some(dir), Some(_)) = (confine, held) {
        crate::app::notebook_project::held_inside(
            dir,
            folder,
            DEFAULT_NOTEBOOK_FILE,
            DEFAULT_NOTEBOOK_FILE,
        )?;
    }
    let read = |path: &str| match (path, held) {
        (DEFAULT_NOTEBOOK_FILE, Some(text)) => Ok(text.as_bytes().to_vec()),
        _ => read_notebook_file(confine, &folder.join(path)),
    };
    let (mut sources, problems) = NotebookSources::load(DEFAULT_NOTEBOOK_FILE, read);
    if let Some(main) = problems.iter().find(|p| p.file.is_empty()) {
        let why = match &main.kind {
            LoadProblemKind::Unreadable { reason } => reason.clone(),
            LoadProblemKind::OutsideNotebook => "it is outside the notebook folder".to_string(),
        };
        return Err(format!(
            "the project's notebook {NOTEBOOK_DIR}/{DEFAULT_NOTEBOOK_FILE} cannot be read: {why}"
        ));
    }
    for path in sources.missing_attachments() {
        if let Ok(bytes) = read_notebook_file(confine, &folder.join(&path)) {
            sources.insert(&path, bytes);
        }
    }
    Ok((sources, problems))
}

/// The text of notebook file `file`, checked for an edit: UTF-8, a header
/// this build reads, and not written by a newer one.
fn editable<'a>(sources: &'a NotebookSources, file: &str) -> Result<&'a str, Translatable> {
    let text = sources
        .get(file)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .ok_or_else(|| because(format!("{NOTEBOOK_DIR}/{file} is not UTF-8 text")))?;
    let parsed =
        NotebookFile::parse(text).map_err(|e| because(format!("{NOTEBOOK_DIR}/{file}: {e}")))?;
    if parsed.is_read_only() {
        return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_READ_ONLY));
    }
    Ok(text)
}

/// Write `text` as notebook file `file` over `was`, the bytes it was made
/// from, or plan that write for the document store, or hand `edit` to the
/// notebook tab when the tab holds the notebook: it is made again on the
/// tab's text when the job lands; a chapter is refused (the tab would not
/// see it). A headless or agent write stays inside the project (#3080).
fn write_or_hand(
    place: &NotebookPlace<'_>,
    file: &str,
    (was, text): (&str, String),
    held: bool,
    edit: TabEdit,
) -> Result<Edits, Translatable> {
    match (held, file == DEFAULT_NOTEBOOK_FILE) {
        (true, true) => Ok(Edits {
            tab: Some(edit),
            ..Edits::default()
        }),
        (true, false) => Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_CHAPTER_HELD)
            .arg("file", format!("{NOTEBOOK_DIR}/{file}"))),
        (false, _) => {
            let target = place.folder.join(file);
            crate::app::notebook_project::confined_write(place.confine, &target)
                .map_err(because)?;
            if place.plans_writes {
                let write = PageFile {
                    path: target,
                    bytes: text.into_bytes(),
                    expect: PageExpect::Exactly(ContentHash::of(was.as_bytes())),
                };
                return Ok(Edits {
                    writes: vec![write],
                    tab: None,
                });
            }
            write_file_in(
                place.confine,
                &target,
                text.as_bytes(),
                Landing::ReplaceInExistingFolder,
            )
            .map_err(|e| because(format!("{NOTEBOOK_DIR}/{file} was not written: {e}")))?;
            Ok(Edits::default())
        }
    }
}

/// Mark still valid: store the current part values in the call `target`
/// names, and write its notebook file (or hand it to the tab).
fn mark_valid(
    place: &NotebookPlace<'_>,
    sources: &NotebookSources,
    target: &StaleTarget,
    held: bool,
) -> Result<(Value, Edits), Translatable> {
    let named = match target {
        StaleTarget::Attachment(file) => format!("the attachment {file}"),
        StaleTarget::Reading(id) => format!("the reading {id}"),
    };
    let found = record(sources);
    let (file, line) = locate(&found, target).ok_or_else(|| {
        because(format!(
            "{named} is not in the notebook, or stores no part values"
        ))
    })?;
    let text = editable(sources, &file)?;
    let values = sources.design_values();
    if values.is_empty() {
        return Err(because(format!(
            "the schematic could not be read, so the current values of {named} are not known"
        )));
    }
    let marked = mark_still_valid(text, line, values).ok_or_else(|| {
        because(format!(
            "{named} at {NOTEBOOK_DIR}/{file}:{line} stores no part values"
        ))
    })?;
    let edit = TabEdit::MarkValid {
        target: target.clone(),
        values: values.clone(),
    };
    let edits = write_or_hand(place, &file, (text, marked), held, edit)?;
    let answer = json!({
        "file": format!("{NOTEBOOK_DIR}/{file}"),
        "line": line,
        "marked": named,
        "in_tab": edits.tab.is_some(),
    });
    Ok((answer, edits))
}

/// Where a job writes: the notebook folder, and for a headless or agent run
/// the project folder every write must land inside (#3080).
struct NotebookPlace<'a> {
    folder: &'a Path,
    confine: Option<&'a Path>,
    /// [`Job::plans_writes`].
    plans_writes: bool,
}

/// Blocking: write `bytes` as the file `target`, replacing one that is
/// there; a headless or agent write lands only inside the project, through
/// no link (#3080).
fn write_bytes(place: &NotebookPlace<'_>, target: PathBuf, bytes: Vec<u8>) -> std::io::Result<()> {
    write_file_in(place.confine, &target, &bytes, Landing::Replace)
}

/// The bytes of the file `from` to attach. Confined, only a regular file
/// within the headless cap, decided on the opened handle, so a FIFO swapped
/// in after the check cannot hang the run (#3080, #3443).
fn read_attached(from: &Path, confined: bool) -> Result<Vec<u8>, Translatable> {
    use crate::app::state::untrusted_file::{UntrustedRead, read_regular_file};
    let shown = from.display();
    if !confined {
        return std::fs::read(from).map_err(|e| because(format!("{shown} cannot be read: {e}")));
    }
    crate::app::document_ids::readable_file(from).map_err(because)?;
    let cap = crate::headless::MAX_FILE_BYTES;
    read_regular_file(from, cap).map_err(|refused| match refused {
        UntrustedRead::Io(e) => because(format!("{shown} cannot be read: {e}")),
        UntrustedRead::NotARegularFile => because(format!(
            "{shown} is not a regular file; a headless run does not read it"
        )),
        UntrustedRead::TooLarge { .. } => because(format!(
            "{shown} is larger than {cap} bytes; a headless run does not read it"
        )),
    })
}

/// Copy `from` into the attachments folder and add its figure at the end
/// of the notebook file (or hand that to the tab). A headless or agent copy
/// is refused when it would land outside the project, a linked
/// `attachments` folder included, and when `from` is no regular file within
/// the headless size cap (a FIFO would hang the run, #3080).
fn attach(
    place: &NotebookPlace<'_>,
    sources: &NotebookSources,
    from: &Path,
    asked: Option<&str>,
    caption: &str,
    targets: &[Reference],
    held: bool,
) -> Result<(Value, Edits), Translatable> {
    let folder = place.folder;
    let kind = AttachmentKind::of(&from.to_string_lossy());
    let sub = asked.unwrap_or_else(|| folder_for(kind));
    let copy = plan_copy(from, sub, |path| folder.join(path).exists()).ok_or_else(|| {
        because(format!(
            "{} cannot be attached to the folder `{sub}`: a folder is one plain name",
            from.display()
        ))
    })?;
    let bytes = read_attached(from, place.confine.is_some())?;
    let main = editable(sources, DEFAULT_NOTEBOOK_FILE)?;
    let call = attachment_call(copy.file(), caption, targets, sources.design_values());
    let target = folder.join(&copy.to);
    // Both writes are checked before the copy lands, so a refused notebook
    // file write leaves no copy behind with no figure naming it.
    if !held {
        let main = folder.join(DEFAULT_NOTEBOOK_FILE);
        crate::app::notebook_project::confined_write(place.confine, &main).map_err(because)?;
    }
    crate::app::notebook_project::confined_write(place.confine, &target).map_err(because)?;
    // The copy first: a figure never names a file that is not there. A
    // notebook changed since it was read is refused after it, and the copy
    // stays with no figure.
    let copied = if place.plans_writes {
        Some(PageFile {
            path: target,
            bytes,
            expect: PageExpect::New,
        })
    } else {
        write_bytes(place, target, bytes)
            .map_err(|e| because(format!("{NOTEBOOK_DIR}/{} was not written: {e}", copy.to)))?;
        None
    };
    let edit = TabEdit::Append { call: call.clone() };
    let appended = (main, append_call(main, &call));
    let figure = write_or_hand(place, DEFAULT_NOTEBOOK_FILE, appended, held, edit)?;
    let edits = Edits {
        writes: copied.into_iter().chain(figure.writes).collect(),
        tab: figure.tab,
    };
    let answer = json!({
        "file": copy.file(),
        "copied_to": format!("{NOTEBOOK_DIR}/{}", copy.to),
        "call": call,
        "in_tab": edits.tab.is_some(),
    });
    Ok((answer, edits))
}

fn to_value(value: &impl Serialize) -> Result<Value, Translatable> {
    serde_json::to_value(value)
        .map_err(|e| because(format!("the answer could not be written: {e}")))
}
