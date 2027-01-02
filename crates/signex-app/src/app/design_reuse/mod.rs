//! Snippets and templates (#1283): a selection saved as a snippet of the
//! project or of the user's library and placed again as a design block, and
//! the sheet and project templates a new sheet or project starts from.
//! `signex_types::reuse` says where each is kept and what a template gives;
//! this slice resolves the folders, reads and writes them off the update
//! thread and answers the commands. Rules: `docs/SNIPPETS_AND_TEMPLATES.md`.

mod numbering;
pub(crate) mod picker;
#[cfg(test)]
mod picker_tests;
mod save_template;
#[cfg(test)]
mod save_template_tests;
mod snippets;
mod store;
pub(crate) mod template_read;
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_types::reuse::{ReuseKind, ReuseListing, ReuseScope};

pub use picker::{TemplateFor, TemplateGroupKind, TemplatePicker, TemplatePickerMsg};
pub(crate) use save_template::PickerOwner;
pub(crate) use store::{
    Made, ProjectTemplate, apply_project_template_to, put_project_template, read_project_template,
    sheet_from_template,
};

use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome, args_on_target, read_before_refusal};
use crate::app::core::call_context::ReuseFolders;
pub(crate) use crate::app::core::reuse_names::{checked_name, scope_of};
use crate::app::state::DocumentState;
use crate::app::state::reads::ReadRevision;
use crate::app::{EditMsg, Message, PlacementExtrasMsg, ProjectId, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

/// The user's library folder, under the config folder: where snippets and
/// templates shared by every project are kept.
const LIBRARY_FOLDER: &str = "library";

/// A snippet saved, as `save_snippet` answers it.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedSnippet {
    pub name: String,
    pub scope: ReuseScope,
    pub file: PathBuf,
    /// How many objects it holds.
    pub items: usize,
    /// The sheet it was saved from.
    pub document: PathBuf,
}

impl SavedSnippet {
    pub(crate) fn answer(&self) -> Value {
        json!({
            "name": self.name,
            "scope": self.scope.token(),
            "file": self.file,
            "items": self.items,
            "document": self.document,
        })
    }
}

/// Which command a listing answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAnswer {
    Snippets,
    Templates,
}

impl ListAnswer {
    /// The command that asks for this listing; any other that waits for it
    /// names a snippet or template by name and runs again on it (#3756).
    const fn command(self) -> &'static str {
        match self {
            Self::Snippets => "list_snippets",
            Self::Templates => "list_templates",
        }
    }
}

/// How the command that waits for a listing came, so a by-name command
/// runs again as it came (#3756). A run from the person's own surfaces says
/// so in its arguments (`InvocationContext::from_view`, #2717).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RerunAs {
    /// Over the agent socket.
    pub serving: bool,
    /// The state of the documents when the listing started.
    pub(crate) asked_at: ReadRevision,
    /// The sheet edits went to when `place_snippet` or `save_snippet` was
    /// asked for: it runs there also when another one is in view by now.
    /// `None` for a command whose `document` is not a sheet.
    pub sheet: Option<PathBuf>,
    /// The project in view then, or the one a run that waited was asked for:
    /// a command that names none runs there, whatever is in view by now.
    pub(crate) project: Option<AskedProject>,
}

/// The open project a command was asked for. A branch switch opens one whose
/// file changed again under a new id, so its file goes with the id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskedProject {
    id: ProjectId,
    /// Empty for a project that was closed already.
    file: PathBuf,
}

impl AskedProject {
    fn new(docs: &DocumentState, id: ProjectId) -> Self {
        let file = docs.project_by_id(id).map(|project| project.path.clone());
        Self {
            id,
            file: file.unwrap_or_default(),
        }
    }

    /// The id it is open under now. A closed one keeps its id, so that the
    /// command is refused and does not run in the project in view.
    fn id_now(&self, docs: &DocumentState) -> ProjectId {
        docs.project_read(self.id, &self.file)
            .map_or(self.id, |project| project.id)
    }
}

/// Whether `command` acts on one sheet, the one its `document` names or else
/// the one edits go to.
fn acts_on_a_sheet(command: &AppCommandId) -> bool {
    matches!(command.as_str(), "place_snippet" | "save_snippet")
}

/// The user's library folder, `None` when the platform has no config folder.
pub(crate) fn user_library_root() -> Option<PathBuf> {
    Some(crate::config_root::config_root()?.join(LIBRARY_FOLDER))
}

impl Signex {
    /// The folder `scope` keeps its entries under: the folder of the project
    /// of `sheet` (else the project in view), or the user's library folder.
    pub(crate) fn reuse_root(
        &self,
        scope: ReuseScope,
        sheet: Option<&Path>,
    ) -> Result<PathBuf, String> {
        self.document_state
            .reuse_folder(&self.reuse_folders(), scope, sheet)
    }

    /// The folders entries are kept under when no sheet's project says it.
    pub(crate) fn reuse_folders(&self) -> ReuseFolders {
        folders_in_view(self)
    }

    /// The folders a listing reads: the project in view's, when one is
    /// open, and the user's library.
    pub(crate) fn reuse_roots_in_view(&self) -> Vec<(ReuseScope, PathBuf)> {
        [ReuseScope::Project, ReuseScope::Library]
            .into_iter()
            .filter_map(|scope| self.reuse_root(scope, None).ok().map(|root| (scope, root)))
            .collect()
    }

    /// The real file of the `kind` entry at `entry` (an entry path), the
    /// extension in any case (#3756): as the listing a by-name command runs
    /// on holds it, else, for a snippet, as the Snippets panel last listed
    /// it; `entry` itself when neither lists it. Reads no disk.
    pub(crate) fn reuse_file(&self, kind: ReuseKind, entry: &Path) -> PathBuf {
        if let Some(listing) = &self.document_state.agent_edits.reuse_listing {
            return listing.file_of(kind, entry);
        }
        let panel = self
            .ui_state
            .snippets
            .listing
            .as_deref()
            .filter(|_| kind == ReuseKind::Snippet);
        let listed = panel
            .into_iter()
            .flat_map(|listing| listing.snippets.iter())
            .map(|snippet| snippet.entry.file.clone());
        kind.entry_candidates(entry, listed)
            .into_iter()
            .next()
            .unwrap_or_else(|| entry.to_path_buf())
    }

    /// List the `kinds` of the folders in view off the update thread; the
    /// `command` is answered when the listing lands (`Deferred`), or, one
    /// that names a snippet or template by name, run again on it.
    pub(crate) fn start_reuse_listing(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        kinds: Vec<ReuseKind>,
        answer: ListAnswer,
    ) -> Ran {
        let roots = self.reuse_roots_for(command, args);
        let waiting = self.wait_for_command(command, args);
        let ticket = waiting.ticket;
        let sheet = self.document_state.edit_path();
        let project = (self.agent.rerun_project).or_else(|| self.project_in_view());
        let rerun_as = RerunAs {
            serving: self.agent.serving,
            sheet: (sheet.filter(|_| acts_on_a_sheet(command))).map(Path::to_path_buf),
            asked_at: self.document_state.read_revision(),
            project: project.map(|id| AskedProject::new(&self.document_state, id)),
        };
        let task = Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || signex_types::reuse::list(&roots, &kinds))
                    .await
                    .unwrap_or_else(|error| ReuseListing {
                        unreadable: vec![format!("the listing did not finish: {error}")],
                        ..ReuseListing::default()
                    })
            },
            move |listing| {
                Message::Edit(EditMsg::Extras(PlacementExtrasMsg::ReuseListed {
                    waiting: waiting.clone(),
                    answer,
                    rerun_as: rerun_as.clone(),
                    listing: Arc::new(listing),
                }))
            },
        );
        (CommandOutcome::Deferred { ticket }, task)
    }

    /// A listing landed: answer the command that waits for it, or run again
    /// on it the command that names a snippet or template by name.
    pub(crate) fn reuse_listed(
        &mut self,
        waiting: WaitingCommand,
        answer: ListAnswer,
        rerun_as: RerunAs,
        listing: Arc<ReuseListing>,
    ) -> Task<Message> {
        if waiting.command.as_str() != answer.command() {
            return self.rerun_on_listing(waiting, rerun_as, listing);
        }
        let folders = self.reuse_roots_in_view();
        let value = listing_answer(answer, &listing, &folders);
        self.finish_completed_command(waiting, Path::new(""), |_| CommandOutcome::Answered(value))
    }

    /// Run `waiting` again with `listing` in the Model, as the caller and
    /// channel that sent it; its names are looked up in that listing
    /// ([`Self::reuse_file`]), so a file made outside the app since the last
    /// listing is found. The person's Save as Snippet runs again as the
    /// person; nobody waits on its ticket. A snippet command stays on the
    /// sheet it was asked for on ([`args_on_target`]). One that names a point
    /// is refused when the branch changed since the listing started (#4445).
    fn rerun_on_listing(
        &mut self,
        mut waiting: WaitingCommand,
        rerun_as: RerunAs,
        listing: Arc<ReuseListing>,
    ) -> Task<Message> {
        if let Some(sheet) = &rerun_as.sheet {
            let named = args_on_target(self, &waiting.args, sheet).map(Cow::into_owned);
            match named {
                Ok(args) => waiting.args = args,
                Err(why) => {
                    let refused = |_: &mut Self| CommandOutcome::Disabled { reason: why };
                    return self.finish_waiting_command(waiting, sheet, refused);
                }
            }
        }
        let call = (&waiting.command, &waiting.args);
        if let Some(reason) = read_before_refusal(self, call, rerun_as.asked_at) {
            let refused = CommandOutcome::Disabled { reason };
            return self.finish_waiting_command(waiting, Path::new(""), |_| refused);
        }
        let WaitingCommand {
            ticket,
            command,
            args,
            origin,
        } = waiting;
        let previous = self.document_state.swap_reuse_listing(Some(listing));
        let project = (rerun_as.project).map(|asked| asked.id_now(&self.document_state));
        let outer_project = std::mem::replace(&mut self.agent.rerun_project, project);
        let task = if args.context.from_view {
            self.save_selection_on_listing(&command, &args)
        } else {
            self.rerun_on_reuse_listing(ticket, &command, &args, origin, rerun_as.serving)
        };
        self.agent.rerun_project = outer_project;
        self.document_state.swap_reuse_listing(previous);
        task
    }
}

fn folders_in_view(app: &Signex) -> ReuseFolders {
    let in_view = app.project_in_view();
    ReuseFolders {
        library: user_library_root(),
        project_in_view: in_view
            .and_then(|id| app.document_state.project_by_id(id))
            .map(|project| project.dir().to_path_buf()),
    }
}

/// The answer to `list_snippets` or `list_templates`: the entries, what
/// could not be read and the folders read (`null` for a scope with none).
pub(crate) fn listing_answer(
    answer: ListAnswer,
    listing: &ReuseListing,
    folders: &[(ReuseScope, PathBuf)],
) -> Value {
    let folder = |scope: ReuseScope| {
        folders
            .iter()
            .find(|(s, _)| *s == scope)
            .map(|(_, root)| root.clone())
    };
    let folders = json!({
        "project": folder(ReuseScope::Project),
        "library": folder(ReuseScope::Library),
    });
    match answer {
        ListAnswer::Snippets => {
            let snippets: Vec<Value> = listing
                .of_kind(ReuseKind::Snippet)
                .map(|entry| {
                    json!({
                        "name": entry.name,
                        "scope": entry.scope.token(),
                        "file": entry.file,
                    })
                })
                .collect();
            json!({ "snippets": snippets, "unreadable": listing.unreadable, "folders": folders })
        }
        ListAnswer::Templates => {
            let templates: Vec<Value> = listing
                .entries
                .iter()
                .filter_map(|entry| {
                    let kind = entry.kind.template_token()?;
                    Some(json!({
                        "name": entry.name,
                        "kind": kind,
                        "scope": entry.scope.token(),
                        "file": entry.file,
                    }))
                })
                .collect();
            json!({ "templates": templates, "unreadable": listing.unreadable, "folders": folders })
        }
    }
}
