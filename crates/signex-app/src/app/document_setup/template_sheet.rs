//! Create in New Schematic from template (#3456, mockup row 216): the sheet
//! is made off the update thread under the first free `Sheet<n>` name of the
//! project, from the project's sheet setup and the picked template (its
//! frame and circuit, the parts numbered on from the project's designators),
//! then opens unsaved, as New PCB opens its board: listed in the project
//! (which is then unsaved too), nothing written until the user saves. The
//! project is read once it is of one state (#4445).

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};
use signex_types::schematic::SchematicSheet;

use super::{DocumentSetupMsg, SheetChoice, TemplateSheetAsked};
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::handlers::dock::project_navigation::add_io::{new_project_sheet, on_blocking_pool};
use crate::app::state::ProjectId;
use crate::app::state::reads::{ProjectReads, WholeRead};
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
        let read = WholeRead::of_project(loaded, ProjectReads::Sheets);
        let asked = TemplateSheetAsked {
            project,
            choice,
            hold: None,
        };
        if asked.choice.template.is_none() {
            return make_sheet(self, asked);
        }
        self.start_settled(read, Box::new(asked))
    }

    /// The sheet was made: list it in the project and open it unsaved, or
    /// say why not. A project closed, read-only or held since Create, or a
    /// name taken meanwhile, refuses it; nothing was written. One numbered
    /// from a project that changed since is made again.
    pub(super) fn template_sheet_made(
        &mut self,
        asked: TemplateSheetAsked,
        result: MadeSheet,
    ) -> Task<Message> {
        if let Some(hold) = asked.hold.clone()
            && !hold.holds(&self.document_state)
        {
            return self.start_again_settled(hold, Box::new(asked));
        }
        match result {
            Ok(made) => open_made_sheet(self, &asked, made),
            Err(why) => crate::diagnostics::log_warning(not_made(self, why)),
        }
        Task::none()
    }
}

impl SettledWork for TemplateSheetAsked {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let hold = Some(hold);
        make_sheet(app, Self { hold, ..*self })
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        let why = why.render_en_us();
        crate::diagnostics::log_worded_warning(not_made(app, why));
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

/// Make the sheet `asked` for off the update thread.
fn make_sheet(app: &Signex, asked: TemplateSheetAsked) -> Task<Message> {
    let TemplateSheetAsked {
        project, choice, ..
    } = &asked;
    let Some(loaded) = app.document_state.project_by_id(*project) else {
        return Task::none();
    };
    let dir = loaded.dir().to_path_buf();
    let sheets = loaded.data.sheets.iter();
    let listed: Vec<String> = sheets.map(|s| s.filename.to_lowercase()).collect();
    let numbers = (choice.template.as_ref()).and_then(|_| app.project_designators(*project));
    let choice = choice.clone();
    let made = on_blocking_pool(move || {
        let path = super::command::free_sheet_path(&dir, &listed);
        let mut counters = numbers.map(|n| n.counters()).unwrap_or_default();
        let template = choice.template.as_deref().map(|file| (file, &mut counters));
        let sheet = new_project_sheet(Some(&choice.sheet), template)?;
        Ok((path, Arc::new(sheet)))
    });
    Task::perform(made, move |result| {
        let asked = Box::new(asked);
        Message::from(DocumentSetupMsg::TemplateSheetMade { asked, result })
    })
}

fn not_made(app: &Signex, why: String) -> String {
    t!(app.ui_state.i18n, ids::SETUP_TEMPLATE_SHEET_FAILED, "why" => why).into_string()
}

/// List the made sheet in the project and open it unsaved, or say why not.
fn open_made_sheet(
    app: &mut Signex,
    asked: &TemplateSheetAsked,
    (path, sheet): (PathBuf, Arc<SchematicSheet>),
) {
    let project = asked.project;
    let i18n = app.ui_state.i18n.clone();
    let loaded = app.document_state.project_by_id(project);
    let Some(project_path) = loaded.map(|loaded| loaded.path.clone()) else {
        return;
    };
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if app.has_tab_for(&path) {
        let why = t!(i18n, ids::SETUP_TEMPLATE_SHEET_TAKEN, "sheet" => name.as_str());
        crate::diagnostics::log_warning(not_made(app, why.into_string()));
        return;
    }
    if app.refuse_add_in_read_only_project(project, &path) {
        return;
    }
    let edit = crate::extension::EditKind::Edit;
    if let Some(line) = app.refuse_if_project_leased(project, edit) {
        crate::diagnostics::log_warning(line);
        return;
    }
    if app.register_project_file(project, &path) {
        app.document_state.mark_document_dirty(&project_path);
    }
    app.open_schematic_tab(path.clone(), name.clone(), Arc::unwrap_or_clone(sheet));
    app.document_state.mark_document_dirty(&path);
    app.reconcile_document_ids();
    if let Some(standard) = asked.choice.designators {
        app.apply_sheet_designators(project, standard);
    }
    crate::diagnostics::log_info(
        t!(i18n, ids::SETUP_TEMPLATE_SHEET_OPENED, "sheet" => name.as_str()).into_string(),
    );
    app.refresh_panel_ctx();
}
