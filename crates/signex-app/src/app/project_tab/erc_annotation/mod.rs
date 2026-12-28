//! ERC and annotation section of the Project tab (#1692): where the project's
//! ERC rules come from (stored in the project, this machine's Preferences, or
//! an unreadable newer set), how many rules are set to each severity, "Store
//! ERC rules in this project", and the project's Annotate undo choice. The
//! look (mockup row 34) is in `view`.
//!
//! Migration: Preferences values seed a new project and are the default of a
//! project that stores none; they never overwrite a project's own values.
//! Storing the rules is a step of the project's rule history (shared with the
//! ERC dialog and the Rules tab); the annotate choice is a General step.

mod view;

#[cfg(test)]
mod tests;

use iced::Task;
use signex_erc::Severity;
use signex_types::project::AnnotateUndo;

use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{ErcMsg, Message, Signex};

pub(super) use view::view;

/// Where a project's ERC rules come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErcSource {
    /// The project stores its own rule set.
    Project,
    /// The project stores none: this machine's Preferences apply.
    Machine,
    /// The project holds a rule set this build cannot read.
    Unreadable,
}

impl ErcSource {
    pub(crate) fn of(project: &LoadedProject) -> Self {
        if project.data.rules.is_some() {
            Self::Project
        } else if project.data.has_unreadable_rules() {
            Self::Unreadable
        } else {
            Self::Machine
        }
    }

    /// The token of the `project_settings` answer.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Machine => "preferences",
            Self::Unreadable => "unreadable",
        }
    }
}

/// What the section shows, read from the Model by [`Signex::erc_section_facts`].
pub(crate) struct ErcFacts {
    pub source: ErcSource,
    /// Rules per severity, Error, Warning, Info, Off.
    pub counts: [(Severity, usize); 4],
    /// This machine's Annotate undo preference.
    pub machine_annotate_undo: AnnotateUndo,
}

impl ErcFacts {
    /// How many rules there are, whatever their severity.
    pub(crate) fn total(&self) -> usize {
        self.counts.iter().map(|(_, count)| count).sum()
    }
}

impl Signex {
    /// The section's facts: where the rules come from, the severities they
    /// give, and the Preferences default.
    pub(crate) fn erc_section_facts(&self, project: &LoadedProject) -> ErcFacts {
        erc_section_facts(self, project)
    }

    /// The Annotate undo of the project rooted at `root`: its own choice, else
    /// this machine's Preferences value (#1692). A loose sheet follows
    /// Preferences.
    pub(crate) fn annotate_undo_of(&self, root: Option<&std::path::Path>) -> AnnotateUndo {
        annotate_undo_of(self, root)
    }

    /// The Annotate undo radio: one General step; `None` follows Preferences.
    pub(super) fn pick_project_annotate_undo(
        &mut self,
        project_id: ProjectId,
        choice: Option<AnnotateUndo>,
    ) {
        pick_project_annotate_undo(self, project_id, choice)
    }

    /// "Store ERC rules in this project" for `project_id`: a copy of this
    /// machine's rules, one step of the project's rule history. Refused when
    /// the project already stores rules or holds an unreadable newer set,
    /// which storing would replace. `Ok(false)` when it already stores some.
    pub(crate) fn store_erc_rules_of(&mut self, project_id: ProjectId) -> Result<bool, String> {
        store_erc_rules_of(self, project_id)
    }

    pub(super) fn store_erc_rules_in(&mut self, project_id: ProjectId) {
        store_erc_rules_in(self, project_id)
    }

    /// Open Electrical Rules Check… for `project_id`: its Project tab comes
    /// to the front, so the dialog (which edits the active document's
    /// project) edits this project. Nothing for a project closed meanwhile.
    pub(super) fn open_erc_from_tab(&mut self, project_id: ProjectId) -> Task<Message> {
        open_erc_from_tab(self, project_id)
    }
}

fn erc_section_facts(app: &Signex, project: &LoadedProject) -> ErcFacts {
    let source = ErcSource::of(project);
    let overrides = match project.data.rules.as_ref() {
        Some(rules) => signex_erc::project_rules::resolve(&rules.erc).severity,
        None => app.document_state.machine_rules.severity.clone(),
    };
    ErcFacts {
        source,
        counts: signex_erc::project_rules::severity_counts(&overrides),
        machine_annotate_undo: app.document_state.settings.annotate_undo,
    }
}

fn annotate_undo_of(app: &Signex, root: Option<&std::path::Path>) -> AnnotateUndo {
    let own = root
        .and_then(|root| app.document_state.document_project(root))
        .and_then(|project| project.data.annotate_undo());
    app.document_state.settings.effective_annotate_undo(own)
}

fn pick_project_annotate_undo(
    app: &mut Signex,
    project_id: ProjectId,
    choice: Option<AnnotateUndo>,
) {
    let command = signex_engine::ProjectSectionCommand::SetAnnotateUndo { choice };
    if let Err(problem) = app.apply_project_section(project_id, &command) {
        crate::diagnostics::log_warning(format!("Project tab: {problem}"));
    }
}

fn store_erc_rules_of(app: &mut Signex, project_id: ProjectId) -> Result<bool, String> {
    let project = app
        .document_state
        .project_by_id(project_id)
        .ok_or_else(|| "the project is no longer open".to_string())?;
    match ErcSource::of(project) {
        ErcSource::Project => Ok(false),
        ErcSource::Unreadable => Err(
            "this project holds a rule set from a newer Signex, which storing rules would \
                 replace"
                .to_string(),
        ),
        ErcSource::Machine => {
            let rules = app.seeded_project_rules();
            app.replace_rules_of(project_id, Some(rules), true)?;
            Ok(true)
        }
    }
}

fn store_erc_rules_in(app: &mut Signex, project_id: ProjectId) {
    if let Err(problem) = app.store_erc_rules_of(project_id) {
        crate::diagnostics::log_warning(format!("Project tab: {problem}"));
    }
}

fn open_erc_from_tab(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let Some(index) = app
        .document_state
        .projects
        .iter()
        .position(|project| project.id == project_id)
    else {
        crate::diagnostics::log_warning(
            "Project tab: the project was closed; the ERC dialog was not opened",
        );
        return Task::none();
    };
    app.open_project_tab(index);
    app.update(Message::Erc(ErcMsg::OpenDialog))
}
