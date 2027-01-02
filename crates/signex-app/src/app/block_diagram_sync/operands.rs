//! `generate_block_diagram document=<project> [path] [overwrite]` and
//! `regenerate_block_diagram document=<project> [path] [apply]` (#2968): the
//! operands checked and the run planned on the UI thread, the run itself on
//! a worker (`job`), the caller answered when it lands (`Deferred`).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::block_diagram::BlockDiagram;

use super::job::{SyncJob, SyncMode, not_run};
use super::{BlockDiagramSyncMsg, SyncDerived, SyncLanded, TabMerge};
use crate::app::command::queries::{Writes, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::handlers::document_files::FileRead;
use crate::app::project_sheets::{self, OpenSheets};
use crate::app::runtime::net_class_styles::plan_projects;
use crate::app::state::LoadedProject;
use crate::app::state::project_case::fold_of;
use crate::app::state::reads::ProjectReads;
use crate::app::state::scope::CaseFold;
use crate::app::{Message, ProjectMsg, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

/// A run planned on the UI thread.
struct Planned {
    job: SyncJob,
    /// The project file it reads.
    project: PathBuf,
    /// The diagram its tab holds, for the tab's own Re-sync: the run merges
    /// into it and writes nothing.
    base: Option<BlockDiagram>,
}

/// The file extension of a block diagram, without the dot.
const SNXBLK: &str = signex_types::block_diagram::BLOCK_DIAGRAM_EXTENSION;

pub(crate) fn generate_block_diagram(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_settled(app, "generate_block_diagram", args, generate)
}

pub(crate) fn regenerate_block_diagram(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_settled(app, "regenerate_block_diagram", args, regenerate)
}

/// Run `run` of the command `id` once its project is of one state (#4445). A
/// run of the window waited for that already (`settled`).
fn run_settled(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    run: fn(&mut Signex, &CommandArgs) -> Ran,
) -> Ran {
    if args.context.from_view {
        return run(app, args);
    }
    let reads = (ProjectReads::Sheets, Writes::Later);
    export_settled(app, id, args, reads, run)
}

fn generate(app: &mut Signex, args: &CommandArgs) -> Ran {
    let overwrite = bool_operand(args, "overwrite").unwrap_or(false);
    start(
        app,
        args,
        "generate_block_diagram",
        SyncMode::Generate { overwrite },
    )
}

fn regenerate(app: &mut Signex, args: &CommandArgs) -> Ran {
    let apply = bool_operand(args, "apply").unwrap_or(false);
    start(
        app,
        args,
        "regenerate_block_diagram",
        SyncMode::Regenerate { apply },
    )
}

fn start(app: &mut Signex, args: &CommandArgs, id: &str, mode: SyncMode) -> Ran {
    let refused = |reason: Translatable| (CommandOutcome::Disabled { reason }, Task::none());
    let command = match AppCommandId::new(id) {
        Ok(command) => command,
        Err(reason) => return refused(not_run(reason)),
    };
    let Planned { job, project, base } = match app.block_diagram_sync_job(args, id, mode) {
        Ok(planned) => planned,
        Err(reason) => return refused(reason),
    };
    // A run that writes the file is a project write: a folder rename waits
    // for it, and it waits for a rename already moving the folder.
    let writes_file = base.is_none() && mode.writes();
    let written_to = writes_file.then(|| job.target.clone());
    let asked_by = app.command_subject();
    let mut replaced = None;
    if let Some(target) = &written_to {
        if let Err(why) = app.refuse_while_project_moves(target, "write") {
            return refused(crate::app::state::untranslated(why.to_string()));
        }
        // The overwrite holds for the file as it is now (#4508): its version
        // is read first on the worker, through the store.
        if mode == (SyncMode::Generate { overwrite: true }) {
            match app.admit_file_read(target, &asked_by) {
                Ok(read) => replaced = Some(read),
                Err(why) => return refused(job.not_written(format!("{why:#}"))),
            }
        }
        app.begin_project_write(target);
    }
    let merge = base.as_ref().map(|base| (job.target.clone(), base.clone()));
    // The tab's own Re-sync is running until it lands (#3179); a merge run
    // always lands, and its landing clears this.
    if let Some(tab) = (merge.as_ref()).and_then(|(path, _)| app.open_diagram_view_mut(path)) {
        tab.sync.resyncing = true;
    }
    // A person's run (the translator) is answered in Messages; a caller with
    // operands waits on its ticket.
    let waiting = (!args.context.from_view).then(|| app.wait_for_command(&command, args));
    let ticket = waiting.as_ref().map(|w| w.ticket);
    let task = Task::perform(
        crate::app::path_op_jobs::run_blocking(move || match base {
            Some(base) => job
                .run_merge(&base)
                .map(|(answer, merged)| (answer, Some(merged), None)),
            None => {
                let at_start = match replaced.map(FileRead::version) {
                    Some(read) => read.map_err(|why| job.not_written(why))?,
                    None => None,
                };
                let job = SyncJob { at_start, ..job };
                job.derive_write().map(|run| (run.answer, None, run.write))
            }
        }),
        move |ran| {
            let ran = ran.map_err(not_run).and_then(|ran| ran);
            let (result, merged, write) = match ran {
                Ok((answer, merged, write)) => (Ok(answer), merged, write),
                Err(reason) => (Err(reason), None, None),
            };
            let landed = Box::new(SyncLanded {
                waiting,
                project,
                result,
                written_to,
                merge: merge.map(|(path, base)| TabMerge { path, base, merged }),
                window: None,
            });
            Message::Project(ProjectMsg::BlockDiagramSync(match write {
                Some(write) => BlockDiagramSyncMsg::Derived(Box::new(SyncDerived {
                    landed,
                    write,
                    asked_by,
                })),
                None => BlockDiagramSyncMsg::Synced(landed),
            }))
        },
    );
    match ticket {
        Some(ticket) => (CommandOutcome::Deferred { ticket }, task),
        // The translator passes on an answer, a refusal or a wait only.
        None => {
            let started = serde_json::json!({ "started": id });
            (CommandOutcome::Answered(started), task)
        }
    }
}

impl Signex {
    /// The run `args` asks for and the project file it reads; `Err` says why
    /// it cannot start.
    fn block_diagram_sync_job(
        &self,
        args: &CommandArgs,
        id: &str,
        mode: SyncMode,
    ) -> Result<Planned, Translatable> {
        let Some(OperandValue::Document(named)) = args.operand("document") else {
            return Err(
                Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NEEDS_DOCUMENT).arg("command", id)
            );
        };
        let entry = self.resolve_document_target(named).map_err(not_run)?;
        let project_path = match entry.kind {
            DocumentKind::Project => entry.path.clone(),
            _ => entry.project.as_ref().map(|project| project.path.clone()),
        };
        let project = project_path
            .and_then(|path| {
                self.document_state
                    .projects
                    .iter()
                    .find(|project| project.path == path)
            })
            .ok_or_else(|| {
                Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NOT_IN_PROJECT)
                    .arg("command", id)
                    .arg("name", entry.name.clone())
            })?;
        let target = target_path(args, project)?;
        let (open, pages, root, fold) = self.hierarchy_of(project, &entry.name)?;
        // A run that writes never writes under a diagram open in a tab: the
        // tab's next save would put back what the run wrote over. The tab's
        // own Re-sync merges into the open diagram instead, as an undo step.
        // Asked again when its write begins (`FileContent::Derived`).
        let (target, base) = match self.document_state.open_diagram_at(&target, fold) {
            Some((open, editor)) if mode.writes() => {
                let resync = args.context.from_view
                    && mode == (SyncMode::Regenerate { apply: true })
                    && !editor.is_read_only();
                if !resync {
                    return Err(open_in_tab(&target));
                }
                (open.clone(), Some(editor.diagram.clone()))
            }
            _ => (target, None),
        };
        // A run that writes the `.snxblk` or merges into its tab is an edit
        // of it: a held diagram is not run (#3174).
        let edit = crate::extension::EditKind::Edit;
        if mode.writes()
            && let Some((_, line)) = self.lease_refusal_line(&target, edit)
        {
            return Err(crate::app::state::untranslated(line));
        }
        // The tab's own Re-sync leaves unlinking for its review (mockup row
        // 210); with operands `unlink=skip` does the same.
        let unlink = base.is_none() && unlink_operand(args)?;
        let job = SyncJob {
            mode,
            target,
            project_dir: project.dir().to_path_buf(),
            open,
            pages,
            root,
            fold,
            naming: project.data.schematic_design.channel_naming.clone(),
            unlink,
            at_start: None,
            agreed_before_switch: args.agreed_before_switch(),
        };
        Ok(Planned {
            job,
            project: project.path.clone(),
            base,
        })
    }

    /// The sheets a run on `project` reads: the open ones as their tabs
    /// hold them, the pages, the root sheet and the case fold. `name` is
    /// what a refusal calls the project.
    fn hierarchy_of(
        &self,
        project: &LoadedProject,
        name: &str,
    ) -> Result<(OpenSheets, Vec<PathBuf>, PathBuf, CaseFold), Translatable> {
        let planned = plan_projects(&self.document_state)
            .into_iter()
            .find(|p| p.project == project.id);
        Ok(match planned {
            Some(planned) => (
                project_sheets::open_sheets_snapshot_of(&self.document_state, &planned.open_paths),
                planned.key.pages,
                planned.key.root,
                planned.key.fold,
            ),
            None => (
                Default::default(),
                project_sheets::project_pages(Some(project)),
                project_sheets::project_root_sheet_path(project).ok_or_else(|| {
                    Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NO_ROOT)
                        .arg("name", name.to_string())
                })?,
                fold_of(Some(project)),
            ),
        })
    }

    /// The sync check of the open diagram at `diagram` (#3179): a listing
    /// regenerate of its project's hierarchy, unlinking counted.
    pub(super) fn sync_check_job(&self, diagram: &Path) -> Result<SyncJob, Translatable> {
        let project = crate::app::block_diagram::project_holding(&self.document_state, diagram)
            .ok_or_else(|| Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NO_PROJECT))?;
        let (open, pages, root, fold) = self.hierarchy_of(project, &project.data.name)?;
        Ok(SyncJob {
            mode: SyncMode::Regenerate { apply: false },
            target: diagram.to_path_buf(),
            project_dir: project.dir().to_path_buf(),
            open,
            pages,
            root,
            fold,
            naming: project.data.schematic_design.channel_naming.clone(),
            unlink: true,
            at_start: None,
            agreed_before_switch: false,
        })
    }
}

/// The refusal of a run that would write under the open diagram at `target`.
pub(super) fn open_in_tab(target: &Path) -> Translatable {
    Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_OPEN_IN_TAB)
        .arg("path", target.display().to_string())
}

/// The `.snxblk` the `path` operand names, read against the project folder;
/// the project's `<name>.snxblk` beside its `.snxprj` without one.
fn target_path(args: &CommandArgs, project: &LoadedProject) -> Result<PathBuf, Translatable> {
    let path = match args.operand("path") {
        Some(OperandValue::Path(text)) => {
            let given = Path::new(text);
            if given.is_absolute() {
                given.to_path_buf()
            } else {
                project.dir().join(given)
            }
        }
        _ => {
            let stem = project
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project".to_string());
            project.dir().join(format!("{stem}.{SNXBLK}"))
        }
    };
    if !crate::app::block_diagram::is_block_diagram_path(&path) {
        return Err(Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NOT_SNXBLK)
            .arg("path", path.display().to_string()));
    }
    Ok(path)
}

/// `unlink=apply` (the default) or `unlink=skip`.
fn unlink_operand(args: &CommandArgs) -> Result<bool, Translatable> {
    let bad = |text: &str| {
        Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_BAD_UNLINK).arg("value", text.to_string())
    };
    match args.operand("unlink") {
        None => Ok(true),
        Some(OperandValue::Text(text)) => match text.trim() {
            "apply" => Ok(true),
            "skip" => Ok(false),
            other => Err(bad(other)),
        },
        Some(_) => Err(bad("")),
    }
}

fn bool_operand(args: &CommandArgs, name: &str) -> Option<bool> {
    match args.operand(name) {
        Some(OperandValue::Bool(value)) => Some(*value),
        _ => None,
    }
}
