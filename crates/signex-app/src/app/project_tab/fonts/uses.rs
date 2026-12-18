//! The Fonts table's Used by read (#3455, mockup row 205): every sheet of the
//! project (open ones from memory with their unsaved edits, closed ones from
//! disk) counted by the family each text is drawn in. Off the UI thread; the
//! result lands as `ProjectFontsMsg::UsesRead` and holds until a sheet's
//! content changes.

use std::sync::Arc;

use iced::Task;
use signex_types::schematic::FontUses;

use super::{ProjectFontsMsg, message};
use crate::app::project_sheets::{
    assemble_project_sheets_quiet_from, open_sheets_snapshot, project_pages,
    project_root_sheet_path,
};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectSection, Signex};

impl Signex {
    /// Count the project's texts by family, unless the last count still
    /// holds for the sheets as they are now.
    pub(in crate::app::project_tab) fn read_font_uses(
        &mut self,
        project_id: ProjectId,
    ) -> Task<Message> {
        read_font_uses(self, project_id)
    }

    /// A count landed: keep it for the sheets it was read from, unless a
    /// newer count already landed.
    pub(super) fn install_font_uses(
        &mut self,
        project_id: ProjectId,
        epoch: u64,
        uses: Arc<FontUses>,
    ) {
        install_font_uses(self, project_id, epoch, uses)
    }

    /// While the Project tab in view shows Fonts, count again once a sheet's
    /// content changed, so Used by follows edits made on a sheet without
    /// the section being picked again. `finish_update` calls it.
    pub(crate) fn read_font_uses_in_view(&mut self) -> Task<Message> {
        read_font_uses_in_view(self)
    }
}

fn read_font_uses(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let epoch = app.document_state.sheet_content_epoch;
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let held = app
        .document_view
        .project_tabs
        .get(&project_id)
        .is_some_and(|tab| {
            tab.fonts.uses_reading == Some(epoch)
                || tab.fonts.uses.as_ref().is_some_and(|(at, _)| *at == epoch)
        });
    if held {
        return Task::none();
    }
    let Some(root) = project_root_sheet_path(project) else {
        return Task::none();
    };
    let pages = project_pages(Some(project));
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let open = open_sheets_snapshot(&app.document_state);
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.fonts.uses_reading = Some(epoch);
    }
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let set = assemble_project_sheets_quiet_from(&open, &pages, &root, fold);
                let mut uses = FontUses::default();
                for sheet in set.sheets.values() {
                    uses.add_sheet(sheet);
                }
                uses
            })
            .await
        },
        move |uses| match uses {
            Ok(uses) => message(
                project_id,
                ProjectFontsMsg::UsesRead {
                    epoch,
                    uses: Arc::new(uses),
                },
            ),
            Err(error) => {
                // The column then shows only the roles, no count.
                crate::diagnostics::log_warning(format!(
                    "Project fonts: the Used by read stopped: {error}"
                ));
                Message::noop()
            }
        },
    )
}

fn install_font_uses(app: &mut Signex, project_id: ProjectId, epoch: u64, uses: Arc<FontUses>) {
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        if tab.fonts.uses_reading == Some(epoch) {
            tab.fonts.uses_reading = None;
        }
        let newer = tab.fonts.uses.as_ref().is_some_and(|(at, _)| *at > epoch);
        if !newer {
            tab.fonts.uses = Some((epoch, uses));
        }
    }
}

fn read_font_uses_in_view(app: &mut Signex) -> Task<Message> {
    let shown = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|tab| tab.kind.as_project())
        .filter(|project_id| {
            app.document_view
                .project_tabs
                .get(project_id)
                .is_some_and(|tab| tab.section == ProjectSection::Fonts)
        });
    match shown {
        Some(project_id) => app.read_font_uses(project_id),
        None => Task::none(),
    }
}
