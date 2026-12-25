//! Where an item's link leads (mockup row 206): the link card's Open shows
//! a requirement in the Project tab's Requirements section, the ERC or DRC
//! run in its panel and the title block in Parameters; a design-object link
//! cross-probes, opening the sheet that holds the part, pin or net and
//! selecting it, or opening the named sheet or the board. The link picker
//! offers the checks, the project's requirements, and the parts, nets and
//! sheets of the project's open documents. Catalog: the
//! `project_checklist_link_choices` query and `project_open_checklist_link`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_types::project::{ChecklistLink, ChecklistProblem, ObjectTarget, sheet_targets};
use signex_types::schematic::SelectedItem;

use super::commands::{Ran, named_project, refused, required};
use super::words::problem_refusal;
use super::{ChecklistMsg, ChecklistNotice, message as message_for};
use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_read::OpenFailure;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::notebook_project::because;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{FileMsg, Message, OverlayMsg, ProjectMsg, ProjectSection, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

/// The groups of the link picker, in the order it lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChoiceGroup {
    Check,
    Requirement,
    Part,
    Net,
    Sheet,
    Board,
}

impl ChoiceGroup {
    /// The group's name in a command's answer.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Requirement => "requirement",
            Self::Part => "part",
            Self::Net => "net",
            Self::Sheet => "sheet",
            Self::Board => "board",
        }
    }
}

/// One row of the link picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkChoice {
    pub group: ChoiceGroup,
    pub link: ChecklistLink,
}

fn choice(group: ChoiceGroup, link: ChecklistLink) -> LinkChoice {
    LinkChoice { group, link }
}

fn object(target: &ObjectTarget) -> ChecklistLink {
    ChecklistLink::Object {
        target: target.to_text(),
    }
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq)]
enum Destination {
    Requirements,
    Erc,
    Drc,
    Parameters,
    Sheet {
        path: PathBuf,
        item: Option<SelectedItem>,
    },
    Board(PathBuf),
    /// The object is in none of the project's open documents.
    NotFound(String),
}

impl Destination {
    fn key(&self) -> &'static str {
        match self {
            Self::Requirements => "requirements",
            Self::Erc => "erc",
            Self::Drc => "drc",
            Self::Parameters => "parameters",
            Self::Sheet { .. } => "sheet",
            Self::Board(_) => "board",
            Self::NotFound(_) => "not_found",
        }
    }
}

/// The project's sheet files, in its list order.
fn sheet_paths(project: &LoadedProject) -> Vec<PathBuf> {
    project
        .data
        .sheets
        .iter()
        .map(|sheet| project.dir().join(&sheet.filename))
        .collect()
}

/// The project's board file, when it lists one.
fn board_path(project: &LoadedProject) -> Option<PathBuf> {
    project
        .data
        .pcb_file
        .as_deref()
        .filter(|file| !file.trim().is_empty())
        .map(|file| project.dir().join(file))
}

/// `project_checklist_link_choices {document}`: the link picker's rows,
/// each with its group and the text `project_set_checklist_item` takes.
pub(crate) fn link_choices_json(choices: &[LinkChoice]) -> Value {
    let rows: Vec<Value> = choices
        .iter()
        .map(|choice| json!({"group": choice.group.key(), "link": choice.link.to_text()}))
        .collect();
    json!({ "choices": rows })
}

/// What Open on an item's link did.
pub(crate) struct LinkOpening {
    /// Where it led, or why nothing opens.
    pub(crate) answer: Result<Value, Translatable>,
    pub(crate) task: Task<Message>,
    /// The document it opens, when `task` reads it (under the spelling it
    /// is held at): the answer waits for that read.
    pub(crate) reading: Option<PathBuf>,
}

impl LinkOpening {
    fn refused(reason: Translatable) -> Self {
        Self {
            answer: Err(reason),
            task: Task::none(),
            reading: None,
        }
    }
}

/// A document a checklist link opens finished its read: the command that
/// waits for it is answered from whether the document was installed.
#[derive(Debug, Clone)]
pub struct LinkLanded {
    pub(crate) waiting: WaitingCommand,
    /// The project the command named.
    pub(crate) project: PathBuf,
    /// The document read, as the read named it.
    pub(crate) document: PathBuf,
    pub(crate) answer: Value,
    /// Why the read failed, when it did.
    pub(crate) failure: Option<String>,
}

/// `project_open_checklist_link {document, item}`: show what item `item`'s
/// link names; answers with where it led once a document it opens is read,
/// and is refused when that open or its read fails (#3250).
pub(crate) fn project_open_checklist_link(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    let item = match required(args, "item", ids::CHECKLIST_OPERAND_ITEM) {
        Ok(item) => item.trim().to_string(),
        Err(reason) => return refused(reason),
    };
    let opening = app.open_checklist_link(id, &item);
    let answer = match opening.answer {
        Ok(answer) => answer,
        Err(reason) => return (CommandOutcome::Disabled { reason }, opening.task),
    };
    let project = app
        .document_state
        .project_by_id(id)
        .map(|project| project.path.clone());
    let command = AppCommandId::new("project_open_checklist_link");
    let (Some(document), Some(project), Ok(command)) = (opening.reading, project, command) else {
        return (CommandOutcome::Answered(answer), opening.task);
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let landed = LinkLanded {
        waiting,
        project,
        document,
        answer,
        failure: None,
    };
    let task = answered_when_read(opening.task, id, landed);
    (CommandOutcome::Deferred { ticket }, task)
}

/// `task` with `project_open_checklist_link` answered once the read of
/// `landed.document` in it has been handled. Every message is delivered as
/// it arrives, unchanged; the read's own finish is followed by
/// `ChecklistMsg::LinkOpenLanded`, which answers from the install. A task
/// that ends without that finish (a read under another spelling) is
/// followed by one too. The ticket is answered once: whichever comes first
/// marks it answered for this task, and the other is not sent.
pub(super) fn answered_when_read(
    task: Task<Message>,
    project_id: ProjectId,
    landed: LinkLanded,
) -> Task<Message> {
    let sent = Arc::new(AtomicBool::new(false));
    let ended = landed.clone();
    let ended_sent = Arc::clone(&sent);
    let watched = task.then(move |message| {
        let Some(failure) = read_finished(&message, &landed.document) else {
            return Task::done(message);
        };
        if sent.swap(true, Ordering::SeqCst) {
            return Task::done(message);
        }
        let landed = LinkLanded {
            failure,
            ..landed.clone()
        };
        let landed = ChecklistMsg::LinkOpenLanded(Box::new(landed));
        Task::done(message).chain(Task::done(message_for(project_id, landed)))
    });
    let fallback = Task::done(()).then(move |()| {
        if ended_sent.swap(true, Ordering::SeqCst) {
            return Task::none();
        }
        let landed = ChecklistMsg::LinkOpenLanded(Box::new(ended.clone()));
        Task::done(message_for(project_id, landed))
    });
    watched.chain(fallback)
}

/// The refusal of a link whose document at `path` did not open.
fn not_opened(path: &Path) -> Translatable {
    Translatable::new(ids::CHECKLIST_REFUSAL_LINK_NOT_OPENED)
        .arg("path", path.display().to_string())
}

/// `Some` when `message` finishes the read of `document`: `Some(None)` when
/// it read, `Some(Some(why))` when it failed.
fn read_finished(message: &Message, document: &Path) -> Option<Option<String>> {
    match message {
        Message::File(FileMsg::DocumentReadFinished { request, result }) => {
            (request.path.as_path() == document).then(|| match result {
                Ok(_) => None,
                Err(
                    OpenFailure::LogOnly(why) | OpenFailure::Card(why) | OpenFailure::Missing(why),
                ) => Some(why.clone()),
            })
        }
        Message::File(FileMsg::PcbOpenFinished { path, result, .. }) => {
            (path.as_path() == document).then(|| result.as_ref().err().cloned())
        }
        _ => None,
    }
}

impl Signex {
    /// The link picker's rows for project `id`: the checks, the project's
    /// requirements, the parts and nets of its open sheets, its sheets and
    /// its board.
    pub(crate) fn checklist_link_choices(&self, id: ProjectId) -> Vec<LinkChoice> {
        checklist_link_choices(self, id)
    }

    /// `project_checklist_link_choices {document}`.
    pub(crate) fn project_checklist_link_choices(
        &mut self,
        args: &CommandArgs,
    ) -> Result<Value, Translatable> {
        project_checklist_link_choices(self, args)
    }

    /// Where `link` of `project` leads.
    fn link_destination(&self, project: &LoadedProject, link: &ChecklistLink) -> Destination {
        link_destination(self, project, link)
    }

    /// Show what item `item`'s link names and say where it led; refused
    /// when the item has no link, or when the open of its document is.
    pub(crate) fn open_checklist_link(&mut self, project_id: ProjectId, item: &str) -> LinkOpening {
        open_checklist_link(self, project_id, item)
    }

    /// The read a checklist link's open waited for was handled: answer the
    /// command from whether the document was installed (#3250).
    pub(super) fn checklist_link_landed(&mut self, landed: LinkLanded) -> Task<Message> {
        checklist_link_landed(self, landed)
    }

    /// Whether a read of the document at `path` is claimed, under the
    /// spelling it is held at or as given.
    fn read_claimed(&self, path: &Path) -> bool {
        read_claimed(self, path)
    }

    /// The opening of the document at `path` that `task` started; a read
    /// was claimed before it when `claimed_before`. Shown already: answered
    /// now. Read by `task`: answered once that read is handled. Read by
    /// another route or parked for its folder's case probe: answered now,
    /// as `task` holds no read to wait for. Refused (`refused`, or neither
    /// shown nor claimed): refused with `why` when the refusal said.
    fn document_opening(
        &self,
        answer: Value,
        task: Task<Message>,
        path: &Path,
        claimed_before: bool,
        refused: bool,
        why: Option<String>,
    ) -> LinkOpening {
        document_opening(self, answer, task, path, claimed_before, refused, why)
    }

    /// The project's Project tab, opened or focused, on `section`.
    fn open_project_section(
        &mut self,
        project_id: ProjectId,
        section: ProjectSection,
    ) -> Task<Message> {
        open_project_section(self, project_id, section)
    }
}

fn checklist_link_choices(app: &Signex, id: ProjectId) -> Vec<LinkChoice> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Vec::new();
    };
    let mut choices = vec![
        choice(ChoiceGroup::Check, ChecklistLink::Erc),
        choice(ChoiceGroup::Check, ChecklistLink::Drc),
        choice(ChoiceGroup::Check, ChecklistLink::TitleBlock),
    ];
    for entry in project.data.requirements.iter() {
        if let Some(requirement) = entry.id() {
            let link = ChecklistLink::Requirement {
                id: requirement.to_string(),
            };
            choices.push(choice(ChoiceGroup::Requirement, link));
        }
    }
    let (mut parts, mut nets) = (BTreeSet::new(), BTreeSet::new());
    for path in sheet_paths(project) {
        if let Some(engine) = app.document_state.engines.get(&path) {
            let targets = sheet_targets(engine.document());
            parts.extend(targets.parts);
            nets.extend(targets.nets);
        }
    }
    let parts = parts.into_iter().map(ObjectTarget::Part);
    choices.extend(parts.map(|t| choice(ChoiceGroup::Part, object(&t))));
    let nets = nets.into_iter().map(ObjectTarget::Net);
    choices.extend(nets.map(|t| choice(ChoiceGroup::Net, object(&t))));
    for sheet in &project.data.sheets {
        let target = ObjectTarget::Sheet(sheet.filename.clone());
        choices.push(choice(ChoiceGroup::Sheet, object(&target)));
    }
    if board_path(project).is_some() {
        choices.push(choice(ChoiceGroup::Board, object(&ObjectTarget::Board)));
    }
    choices
}

fn project_checklist_link_choices(
    app: &mut Signex,
    args: &CommandArgs,
) -> Result<Value, Translatable> {
    let id = named_project(app, args)?;
    Ok(link_choices_json(&app.checklist_link_choices(id)))
}

fn link_destination(app: &Signex, project: &LoadedProject, link: &ChecklistLink) -> Destination {
    let target = match link {
        ChecklistLink::Requirement { .. } => return Destination::Requirements,
        ChecklistLink::Erc => return Destination::Erc,
        ChecklistLink::Drc => return Destination::Drc,
        ChecklistLink::TitleBlock => return Destination::Parameters,
        ChecklistLink::Object { target } => ObjectTarget::parse(target),
    };
    let missing = || Destination::NotFound(target.to_text());
    match &target {
        ObjectTarget::Board => board_path(project).map_or_else(missing, Destination::Board),
        ObjectTarget::Sheet(file) => project
            .data
            .sheets
            .iter()
            .find(|sheet| sheet.filename == *file || sheet.name == *file)
            .map_or_else(missing, |sheet| Destination::Sheet {
                path: project.dir().join(&sheet.filename),
                item: None,
            }),
        _ => sheet_paths(project)
            .into_iter()
            .find_map(|path| {
                let engine = app.document_state.engines.get(&path)?;
                let item = target.find_on(engine.document())?;
                Some(Destination::Sheet {
                    path,
                    item: Some(item),
                })
            })
            .unwrap_or_else(missing),
    }
}

fn open_checklist_link(app: &mut Signex, project_id: ProjectId, item: &str) -> LinkOpening {
    let link = app
        .document_state
        .project_by_id(project_id)
        .and_then(|project| project.data.design_checklist().ok().flatten())
        .and_then(|checklist| checklist.item(item).map(|found| found.link.clone()));
    let link = match link {
        None => {
            let unknown = ChecklistProblem::UnknownItem(item.to_string());
            return LinkOpening::refused(problem_refusal(&unknown));
        }
        Some(None) => {
            let reason = Translatable::new(ids::CHECKLIST_REFUSAL_NO_LINK).arg("id", item);
            return LinkOpening::refused(reason);
        }
        Some(Some(link)) => link,
    };
    let Some(project) = app.document_state.project_by_id(project_id) else {
        let reason = Translatable::new(ids::CHECKLIST_REFUSAL_PROJECT_CLOSED);
        return LinkOpening::refused(reason);
    };
    let destination = app.link_destination(project, &link);
    let mut answer = json!({
        "item": item,
        "link": link.to_text(),
        "opens": destination.key(),
    });
    let task = match destination {
        Destination::Requirements => {
            app.open_project_section(project_id, ProjectSection::Requirements)
        }
        Destination::Parameters => app.open_project_section(project_id, ProjectSection::Parameters),
        Destination::Erc => Task::done(Message::Overlay(OverlayMsg::OpenPanel(
            crate::panels::PanelKind::Erc,
        ))),
        Destination::Drc => Task::done(Message::Overlay(OverlayMsg::OpenPanel(
            crate::panels::PanelKind::Drc,
        ))),
        Destination::Sheet { path, item } => {
            answer["document"] = json!(path.display().to_string());
            answer["object"] = json!(item.map(|item| item.uuid.to_string()));
            let open = SheetOpen::plain().then(AfterOpen::Reveal { item });
            let blocked = app.refuse_start_while_path_op(&path, "opened").err();
            let claimed = app.read_claimed(&path);
            let (task, refused) = app.open_sheet_outcome(path.clone(), open);
            let why = blocked.map(|error| format!("{error:#}"));
            return app.document_opening(answer, task, &path, claimed, refused, why);
        }
        Destination::Board(path) => {
            answer["document"] = json!(path.display().to_string());
            let claimed = app.read_claimed(&path);
            return match app.open_path_reported(path.clone()) {
                Ok(task) => {
                    let task = Task::batch([task, app.finish_update()]);
                    app.document_opening(answer, task, &path, claimed, false, None)
                }
                Err(why) => LinkOpening::refused(because(why)),
            };
        }
        Destination::NotFound(what) => {
            app.checklist_tab(project_id).notice = Some(ChecklistNotice::LinkNotFound(what));
            Task::none()
        }
    };
    LinkOpening {
        answer: Ok(answer),
        task,
        reading: None,
    }
}

fn checklist_link_landed(app: &mut Signex, landed: LinkLanded) -> Task<Message> {
    let LinkLanded {
        waiting,
        project,
        document,
        answer,
        failure,
    } = landed;
    // A read under another spelling installs its tab at the held one.
    let held = app.resolve_held_spelling(document.clone());
    let shown = app.has_tab_for(&document) || app.has_tab_for(&held);
    let outcome = match failure {
        Some(why) => CommandOutcome::Disabled {
            reason: because(why),
        },
        None if shown => CommandOutcome::Answered(answer),
        None => CommandOutcome::Disabled {
            reason: not_opened(&document),
        },
    };
    app.finish_completed_command(waiting, &project, move |_| outcome)
}

fn read_claimed(app: &Signex, path: &Path) -> bool {
    let held = app.resolve_held_spelling(path.to_path_buf());
    let claims = &app.document_state.pending_opens;
    claims.contains(&held) || claims.contains(path)
}

fn document_opening(
    app: &Signex,
    answer: Value,
    task: Task<Message>,
    path: &Path,
    claimed_before: bool,
    refused: bool,
    why: Option<String>,
) -> LinkOpening {
    // The open runs under the spelling a held document has.
    let held = app.resolve_held_spelling(path.to_path_buf());
    let shown = app.has_tab_for(&held);
    let claimed = app.read_claimed(path);
    if refused || !(shown || claimed) {
        let reason = match why {
            Some(why) => because(why),
            None => not_opened(path),
        };
        return LinkOpening {
            answer: Err(reason),
            task,
            reading: None,
        };
    }
    let parked = app.document_state.dir_case.is_deferred_open(path);
    let ours = !shown && claimed && !claimed_before && !parked;
    LinkOpening {
        answer: Ok(answer),
        task,
        reading: ours.then_some(held),
    }
}

fn open_project_section(
    app: &mut Signex,
    project_id: ProjectId,
    section: ProjectSection,
) -> Task<Message> {
    let Some(index) = app
        .document_state
        .projects
        .iter()
        .position(|project| project.id == project_id)
    else {
        return Task::none();
    };
    app.open_project_tab(index);
    app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id,
            section,
        },
    )))
}
