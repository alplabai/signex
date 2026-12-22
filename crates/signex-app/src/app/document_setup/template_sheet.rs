//! Create in New Schematic from template (#3456, mockup row 216): the sheet
//! is made off the update thread under the first free `Sheet<n>` name of the
//! project, from the project's sheet setup and the picked template (its
//! frame and circuit, the parts numbered on from the project's designators),
//! then opens unsaved, as New PCB opens its board: listed in the project
//! (which is then unsaved too), nothing written until the user saves.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::designator::DesignatorStandard;
use signex_types::schematic::SchematicSheet;

use super::{DocumentSetupMsg, SheetChoice};
use crate::app::handlers::dock::project_navigation::add_io::{new_project_sheet, on_blocking_pool};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The made sheet and where it goes, or why it was not made.
type MadeSheet = Result<(PathBuf, Arc<SchematicSheet>), String>;

impl Signex {
    /// Make the sheet of `choice` for `project` off the update thread.
    pub(super) fn make_sheet_from_template(
        &mut self,
        project: ProjectId,
        choice: SheetChoice,
    ) -> Task<Message> {
        let Some(loaded) = self.document_state.project_by_id(project) else {
            return Task::none();
        };
        let dir = loaded.dir().to_path_buf();
        let listed: Vec<String> = loaded
            .data
            .sheets
            .iter()
            .map(|s| s.filename.to_lowercase())
            .collect();
        let numbers = choice
            .template
            .as_ref()
            .and_then(|_| self.project_designators(project));
        let designators = choice.designators;
        Task::perform(
            async move {
                on_blocking_pool(move || {
                    let path = super::command::free_sheet_path(&dir, &listed);
                    let counters = numbers.map(|n| n.counters()).transpose()?;
                    let mut counters = counters.unwrap_or_default();
                    let template = choice.template.as_deref().map(|file| (file, &mut counters));
                    let sheet = new_project_sheet(Some(&choice.sheet), template)?;
                    Ok((path, Arc::new(sheet)))
                })
                .await
            },
            move |result| {
                Message::from(DocumentSetupMsg::TemplateSheetMade {
                    project,
                    result,
                    designators,
                })
            },
        )
    }

    /// The sheet was made: list it in the project and open it unsaved, or
    /// say why not. A project closed, read-only or held since Create, or a
    /// name taken meanwhile, refuses it; nothing was written.
    pub(super) fn template_sheet_made(
        &mut self,
        project: ProjectId,
        result: MadeSheet,
        designators: Option<DesignatorStandard>,
    ) {
        let i18n = self.ui_state.i18n.clone();
        let (path, sheet) = match result {
            Ok(made) => made,
            Err(why) => {
                crate::diagnostics::log_warning(
                    t!(i18n, ids::SETUP_TEMPLATE_SHEET_FAILED, "why" => why).into_string(),
                );
                return;
            }
        };
        let Some(project_path) = self
            .document_state
            .project_by_id(project)
            .map(|loaded| loaded.path.clone())
        else {
            return;
        };
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if self.has_tab_for(&path) {
            let why = t!(i18n, ids::SETUP_TEMPLATE_SHEET_TAKEN, "sheet" => name.as_str());
            crate::diagnostics::log_warning(
                t!(i18n, ids::SETUP_TEMPLATE_SHEET_FAILED, "why" => why.into_string())
                    .into_string(),
            );
            return;
        }
        if self.refuse_add_in_read_only_project(project, &path) {
            return;
        }
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project, edit) {
            crate::diagnostics::log_warning(line);
            return;
        }
        if self.register_project_file(project, &path) {
            self.document_state.mark_document_dirty(&project_path);
        }
        self.open_schematic_tab(path.clone(), name.clone(), Arc::unwrap_or_clone(sheet));
        self.document_state.mark_document_dirty(&path);
        self.reconcile_document_ids();
        if let Some(standard) = designators {
            self.apply_sheet_designators(project, standard);
        }
        crate::diagnostics::log_info(
            t!(i18n, ids::SETUP_TEMPLATE_SHEET_OPENED, "sheet" => name.as_str()).into_string(),
        );
        self.refresh_panel_ctx();
    }
}
