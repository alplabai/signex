//! The Variants panel (#3153): its view is built here while it is open,
//! from the Variant Manager's parts read (started here when the panel needs
//! one) and the BOM's price book, and its messages are routed to the
//! Variant Manager's own: a variant picked in the panel is the Variant
//! Manager's `ActiveVariantPicked`.

use iced::Task;
use signex_i18n::{ids, t};
use signex_output::RowChannel;
use signex_types::project::PartRef;

use crate::app::project_tab::parts_read_holds;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectTabMsg, ProjectTabState, Signex};
use crate::panels::PanelKind;
use crate::panels::variants::{
    VariantsPanelKey, VariantsPanelMsg, VariantsPanelView, VariantsSource, VariantsStatus, facts,
};

/// The Variant Manager message a panel message stands for, when it is one.
pub(super) fn project_tab_msg(msg: &VariantsPanelMsg) -> Option<ProjectTabMsg> {
    match msg {
        VariantsPanelMsg::VariantPicked { project_id, name } => {
            Some(ProjectTabMsg::ActiveVariantPicked {
                project_id: *project_id,
                name: name.clone(),
            })
        }
        _ => None,
    }
}

impl Signex {
    pub(super) fn handle_variants_panel_message(&mut self, msg: VariantsPanelMsg) -> Task<Message> {
        if let Some(tab_msg) = project_tab_msg(&msg) {
            let picked = self.dispatch_project_tab_message(tab_msg);
            let VariantsPanelMsg::VariantPicked { project_id, name } = msg else {
                return picked;
            };
            return Task::batch([picked, self.variant_row_clicked(project_id, name)]);
        }
        match msg {
            VariantsPanelMsg::VariantPicked { .. } => Task::none(),
            VariantsPanelMsg::ManagerRequested(project_id) => {
                self.open_variant_manager_of(project_id, false)
            }
            VariantsPanelMsg::NewVariantRequested(project_id) => {
                self.open_variant_manager_of(project_id, true)
            }
            VariantsPanelMsg::ChangePressed { part, channel } => {
                self.go_to_variant_part(&part, channel.as_ref())
            }
        }
    }

    /// A click on a variant row: the second within the double-click window
    /// opens that variant in the Variant Manager, selected there (mockup
    /// row 59: "Double-click a variant to open it in the Variant Manager").
    fn variant_row_clicked(
        &mut self,
        project_id: ProjectId,
        name: Option<String>,
    ) -> Task<Message> {
        let now = std::time::Instant::now();
        let clicks = &mut self.interaction_state.last_variants_panel_click;
        if !clicks.register((project_id, name.clone()), now) {
            return Task::none();
        }
        let opened = self.open_variant_manager_of(project_id, false);
        let selected =
            self.dispatch_project_tab_message(ProjectTabMsg::VariantSelected { project_id, name });
        Task::batch([opened, selected])
    }

    /// Build the Variants panel's view while it is open, and start a parts
    /// read when the last one no longer holds, for the panel and for the
    /// status bar's open variant list. Inside a window's event the main slot
    /// holds that window's context: the next main update fills it.
    pub(crate) fn sync_variants_panel(&mut self) -> Task<Message> {
        if self.interaction_state.acting_window.is_some() {
            return Task::none();
        }
        let popover = self.read_variant_parts_for_popover();
        let panel = self.sync_variants_panel_view();
        Task::batch([popover, panel])
    }

    /// The Variants panel's half of [`Self::sync_variants_panel`].
    fn sync_variants_panel_view(&mut self) -> Task<Message> {
        if !self.is_panel_open(PanelKind::Variants) {
            let view = &mut self.document_view.panel_ctx.variants;
            if view.built_from.is_some() || view.status != VariantsStatus::NoProject {
                **view = VariantsPanelView::default();
            }
            return Task::none();
        }
        let Some(project_id) = self
            .compile_target()
            .filter(|id| self.document_state.project_by_id(*id).is_some())
        else {
            *self.document_view.panel_ctx.variants = VariantsPanelView::default();
            return Task::none();
        };
        let read = self.read_variant_parts_unless_current(project_id);
        let Some(key) = self.variants_panel_key(project_id) else {
            return read;
        };
        if self.document_view.panel_ctx.variants.built_from.as_ref() == Some(&key) {
            return read;
        }
        let view = self.variants_panel_view(project_id, key);
        *self.document_view.panel_ctx.variants = view;
        read
    }

    /// What the panel of `project_id` is built from now.
    fn variants_panel_key(&self, project_id: ProjectId) -> Option<VariantsPanelKey> {
        let data = &self.document_state.project_by_id(project_id)?.data;
        let tab = self.document_view.project_tabs.get(&project_id);
        let read = (
            tab.map_or(0, |tab| tab.variant_parts_generation),
            tab.map_or(0, |tab| tab.variant_parts_epoch),
            tab.is_some_and(|tab| tab.variant_parts_reading),
            self.current_variant_parts(project_id).is_some(),
        );
        let libraries = &self.library.open_libraries;
        let priced = libraries.iter().map(|open| open.pricing.len()).sum();
        Some(VariantsPanelKey {
            project_id,
            definitions: data.variant_definitions.clone(),
            active: data.active_variant.clone(),
            settings: data.variant_settings.clone(),
            read,
            prices: (
                libraries.len(),
                priced,
                self.library.refresh_generation_counter,
            ),
            boards: signex_output::board_quantity(&data.requirements),
        })
    }

    fn variants_panel_view(
        &self,
        project_id: ProjectId,
        key: VariantsPanelKey,
    ) -> VariantsPanelView {
        let Some(project) = self.document_state.project_by_id(project_id) else {
            return VariantsPanelView::default();
        };
        // Only a read that holds is shown: after a sheet edit the panel says
        // it is reading until the new read lands, never the old one.
        let parts = self.current_variant_parts(project_id);
        let matrix = parts.and_then(|parts| parts.as_ref().ok());
        // The price book only matters once there are parts to price.
        let book = match matrix {
            Some(_) => crate::library::bom_prices::price_book(&self.library),
            None => Default::default(),
        };
        let data = &project.data;
        let source = VariantsSource {
            project_id,
            definitions: &data.variant_definitions,
            active: data.active_variant.as_deref(),
            default: data.default_variant(),
            settings: &data.variant_settings,
            matrix,
            read_failed: parts.is_some_and(Result::is_err),
            book: &book,
            boards: key.boards,
        };
        VariantsPanelView {
            status: VariantsStatus::Ready(Box::new(facts(&source))),
            built_from: Some(key),
        }
    }

    /// Start the Variant Manager's parts read of `project_id` when it has
    /// variants and the last read no longer holds; none while one runs. The
    /// open Variants panel and the status bar's variant list call it.
    pub(crate) fn read_variant_parts_unless_current(
        &mut self,
        project_id: ProjectId,
    ) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(project_id) else {
            return Task::none();
        };
        if project.data.variant_definitions.is_empty() {
            return Task::none();
        }
        let epoch = self.document_state.sheet_content_epoch;
        let tab = self.document_view.project_tabs.get(&project_id);
        let settled = |tab: &ProjectTabState| {
            tab.variant_parts_reading || parts_read_holds(tab, project, epoch)
        };
        if tab.is_some_and(settled) {
            return Task::none();
        }
        self.document_view
            .project_tabs
            .entry(project_id)
            .or_default();
        self.dispatch_project_tab_message(ProjectTabMsg::VariantPartsReadRequested { project_id })
    }

    /// A change row was clicked: go to its part as Compare variants does
    /// (`reveal_variant_part`), in the project in view: its sheet opens and
    /// the part is selected; a channel's copy on a repeated sheet opens on
    /// its own channel's tab, or the first when the sheet no longer has that
    /// channel (laptop call, 2026-11-30, as #3136). A part the project's
    /// sheets no longer place is said in Messages.
    fn go_to_variant_part(
        &mut self,
        part: &PartRef,
        channel: Option<&RowChannel>,
    ) -> Task<Message> {
        if let Some(project_id) = self.compile_target()
            && let Some(task) = self.reveal_variant_part(project_id, part.part.as_ref(), channel)
        {
            return task;
        }
        crate::diagnostics::log_warning(
            t!(
                self.ui_state.i18n,
                ids::PANELS_VARIANTS_PART_NOT_FOUND,
                "designator" => part.designator.clone()
            )
            .into_string(),
        );
        Task::none()
    }
}
