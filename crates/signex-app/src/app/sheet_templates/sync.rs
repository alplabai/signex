//! When the frame templates are read (#3510), and the landed result. The
//! folders are the active sheet's project and each open library; they are
//! read again when that set changes (a project opened, a library opened or
//! closed) while the sheet in view uses templates, and each time the
//! Template menu opens, so a file added on disk shows.

use std::sync::Arc;

use iced::Task;
use signex_i18n::{I18n, ids, t};
use signex_types::reuse::ReuseScope;
use signex_types::schematic::PageFormatMode;

use super::listing::read_frame_templates;
use super::{FrameProblem, FrameRoot, SheetTemplatesMsg, TemplateOrigin};
use crate::app::{Message, ProjectMsg, Signex};

impl Signex {
    /// The folders frame templates are read under: the project of the
    /// active sheet (else the project in view), then each open library in
    /// open order.
    pub(crate) fn sheet_template_roots(&self) -> Vec<FrameRoot> {
        let sheet = self.document_state.active_path.as_deref();
        let project = self
            .reuse_root(ReuseScope::Project, sheet)
            .ok()
            .map(|dir| FrameRoot {
                origin: TemplateOrigin::Project,
                dir,
            });
        let libraries = self.library.open_libraries.iter().filter_map(|library| {
            Some(FrameRoot {
                origin: TemplateOrigin::Library(library.display_name.clone()),
                dir: library.root_dir()?.to_path_buf(),
            })
        });
        project.into_iter().chain(libraries).collect()
    }

    /// Whether the sheet in view draws or picks a template: its Format is
    /// Template, or it names one.
    fn sheet_uses_templates(&self) -> bool {
        self.active_render_snapshot().is_some_and(|sheet| {
            sheet.page.format == PageFormatMode::Template || sheet.page_template.is_some()
        })
    }

    /// Runs after every message: read the folders again when they changed
    /// and the sheet in view uses templates; once they are read, say a
    /// template the sheet names that nothing has.
    pub(crate) fn sync_sheet_templates(&mut self) -> Task<Message> {
        if !self.sheet_uses_templates() {
            return Task::none();
        }
        let roots = self.sheet_template_roots();
        if self.ui_state.sheet_templates.is_listed_for(&roots) {
            self.note_missing_sheet_template();
            return Task::none();
        }
        self.start_sheet_template_listing(roots)
    }

    /// Read the folders again, as they are now (the Template menu opened).
    pub(crate) fn relist_sheet_templates(&mut self) -> Task<Message> {
        let roots = self.sheet_template_roots();
        self.start_sheet_template_listing(roots)
    }

    /// Read `roots` in the task; a listing started later wins.
    fn start_sheet_template_listing(&mut self, roots: Vec<FrameRoot>) -> Task<Message> {
        let generation = self.ui_state.sheet_templates.begin_listing(roots.clone());
        // The reads are small and few; they run inside the task's future.
        let read = async move { read_frame_templates(&roots) };
        Task::perform(read, move |listing| {
            Message::Project(ProjectMsg::SheetTemplates(SheetTemplatesMsg::Listed {
                generation,
                listing: Arc::new(listing),
            }))
        })
    }

    /// A listing landed: keep it unless a newer one started, and say its
    /// new problems in Messages.
    pub(crate) fn dispatch_sheet_templates_message(
        &mut self,
        message: SheetTemplatesMsg,
    ) -> Task<Message> {
        match message {
            SheetTemplatesMsg::Listed {
                generation,
                listing,
            } => {
                let templates = &mut self.ui_state.sheet_templates;
                let before = templates.set().clone();
                let Some(new) = templates.take_listing(generation, &listing) else {
                    return Task::none();
                };
                // Another set moves the frames the layout rules read (#3665).
                if *templates.set() != before {
                    self.ui_state.live_erc.recheck_every_sheet();
                }
                for problem in &new {
                    let line = problem_line(&self.ui_state.i18n, problem);
                    // Whole: the error follows the full path.
                    crate::diagnostics::log_worded_warning(line);
                }
                // Page Options shows the new list.
                self.refresh_panel_ctx();
                Task::none()
            }
        }
    }
}

/// The Messages line of `problem`.
pub(crate) fn problem_line(i18n: &I18n, problem: &FrameProblem) -> String {
    let line = match problem {
        FrameProblem::Folder(why) => t!(
            i18n,
            ids::PANELS_PAGE_TEMPLATE_FOLDER_UNREADABLE,
            "why" => why.as_str()
        ),
        FrameProblem::Unreadable { file, error } => t!(
            i18n,
            ids::PANELS_PAGE_TEMPLATE_UNREADABLE,
            "file" => file.display().to_string(),
            "error" => error.as_str()
        ),
        FrameProblem::Shadowed { hidden, kept, id } => t!(
            i18n,
            ids::PANELS_PAGE_TEMPLATE_SHADOWED,
            "file" => hidden.as_str(),
            "kept" => kept.display().to_string(),
            "id" => id.as_str()
        ),
    };
    line.into_string()
}
