//! The Variants panel (#3153): its view is built here while it is open,
//! from the Variant Manager's parts read (started here when the panel needs
//! one) and the BOM's price book, and its messages are routed to the
//! Variant Manager's own: a variant picked in the panel is the Variant
//! Manager's `ActiveVariantPicked`.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{ids, t};
use signex_output::RowChannel;
use signex_types::project::PartRef;
use signex_types::schematic::{ChannelOccurrence, SelectedItem, SelectedKind};

use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::project_sheets::project_root_sheet_path;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, ProjectTabMsg, ProjectTabState, Signex};
use crate::panels::PanelKind;
use crate::panels::variants::{
    VariantsPanelKey, VariantsPanelMsg, VariantsPanelView, VariantsSource, VariantsStatus, facts,
};

/// How many boards the cost line prices for.
// TODO(p23 integration): read U1's board quantity (#3136); 1 until then.
const BOARDS: u32 = 1;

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

/// The channel tab (1-based index) that shows a copy in the channel
/// `channel` (its last name for a channel inside another, `A1/CH2`): its
/// own among `channels`, else the first; `None` when the sheet has none.
// TODO(p23 integration): share with U1's channel_tab_of
pub(super) fn channel_tab_of(channels: &[ChannelOccurrence], channel: &str) -> Option<u32> {
    let own = channel.rsplit('/').next().unwrap_or(channel);
    channels
        .iter()
        .find(|occurrence| occurrence.name == own)
        .or_else(|| channels.first())
        .map(|occurrence| occurrence.index)
}

impl Signex {
    pub(super) fn handle_variants_panel_message(&mut self, msg: VariantsPanelMsg) -> Task<Message> {
        if let Some(tab_msg) = project_tab_msg(&msg) {
            return self.dispatch_project_tab_message(tab_msg);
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

    /// Build the Variants panel's view while it is open, and start a parts
    /// read when the last one no longer holds. Inside a window's event the
    /// main slot holds that window's context: the next main update fills it.
    pub(crate) fn sync_variants_panel(&mut self) -> Task<Message> {
        if self.interaction_state.acting_window.is_some() {
            return Task::none();
        }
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
        let read = self.read_parts_for_variants_panel(project_id);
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
        let parts = self
            .document_view
            .project_tabs
            .get(&project_id)
            .and_then(|tab| tab.variant_parts.as_ref())
            .map(|parts| std::sync::Arc::as_ptr(parts) as usize);
        let libraries = &self.library.open_libraries;
        let priced = libraries.iter().map(|open| open.pricing.len()).sum();
        Some(VariantsPanelKey {
            project_id,
            definitions: data.variant_definitions.clone(),
            active: data.active_variant.clone(),
            settings: data.variant_settings.clone(),
            parts,
            prices: (
                libraries.len(),
                priced,
                self.library.refresh_generation_counter,
            ),
            boards: BOARDS,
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
        let parts = self
            .document_view
            .project_tabs
            .get(&project_id)
            .and_then(|tab| tab.variant_parts.as_deref());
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
            boards: BOARDS,
        };
        VariantsPanelView {
            status: VariantsStatus::Ready(Box::new(facts(&source))),
            built_from: Some(key),
        }
    }

    /// Start the Variant Manager's parts read of `project_id` when it has
    /// variants and the last read no longer holds; none while one runs.
    fn read_parts_for_variants_panel(&mut self, project_id: ProjectId) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(project_id) else {
            return Task::none();
        };
        if project.data.variant_definitions.is_empty() {
            return Task::none();
        }
        let epoch = self.document_state.sheet_edit_epoch;
        let tab = self.document_view.project_tabs.get(&project_id);
        let settled = |tab: &ProjectTabState| {
            tab.variant_parts_reading || read_is_current(tab, project, epoch)
        };
        if tab.is_some_and(settled) {
            return Task::none();
        }
        self.document_view.project_tabs.entry(project_id).or_default();
        self.dispatch_project_tab_message(ProjectTabMsg::VariantPartsReadRequested { project_id })
    }

    /// A change row was clicked: open the sheet that places the part,
    /// through its placement, and select it. A channel's copy on a repeated
    /// sheet opens on its own channel's tab, or the first when the sheet no
    /// longer has that channel (laptop call, 2026-11-30, as #3136). A part
    /// the project's sheets no longer place is said in Messages.
    fn go_to_variant_part(
        &mut self,
        part: &PartRef,
        channel: Option<&RowChannel>,
    ) -> Task<Message> {
        let site = match channel {
            // The copies share the repeated sheet: it is found at the
            // repeated placement, not at the channel's.
            Some(channel) => self.variant_part_site(&PartRef::new(
                channel.designator.clone(),
                Some(channel.part.clone()),
            )),
            None => self.variant_part_site(part),
        };
        let Some((path, placement, unit)) = site else {
            crate::diagnostics::log_warning(
                t!(
                    self.ui_state.i18n,
                    ids::PANELS_VARIANTS_PART_NOT_FOUND,
                    "designator" => part.designator.clone()
                )
                .into_string(),
            );
            return Task::none();
        };
        let item = Some(SelectedItem::new(unit, SelectedKind::Symbol));
        let open = match channel {
            Some(channel) => {
                let tab = channel_tab_of(&self.sheet_channels(&path), &channel.name);
                let tabs = &mut self.ui_state.compiled_design.channel_tabs;
                match tab {
                    Some(index) => tabs.insert(path.clone(), index),
                    None => tabs.remove(&path),
                };
                SheetOpen::plain()
            }
            None => SheetOpen::at(Some(placement)),
        };
        self.open_sheet(path, open.then(AfterOpen::Reveal { item }))
    }

    /// The sheet file, placement and unit of `part`, from the hierarchy of
    /// the project in view: of the files at its placement, the one holding
    /// the unit when it is open, else the first.
    fn variant_part_site(
        &self,
        part: &PartRef,
    ) -> Option<(PathBuf, signex_types::schematic::InstancePath, uuid::Uuid)> {
        let link = part.part.as_ref()?;
        let unit = *link.units.first()?;
        let project = self.document_state.project_by_id(self.compile_target()?)?;
        let root = project_root_sheet_path(project)?;
        let candidates: Vec<PathBuf> = self
            .hierarchy_describing(&root)
            .map(|(hierarchy, _)| {
                hierarchy
                    .paths_at(&link.sheet)
                    .into_iter()
                    .map(std::path::Path::to_path_buf)
                    .collect()
            })
            .unwrap_or_default();
        let holds_unit = |path: &PathBuf| {
            self.document_state
                .engines
                .get(path)
                .is_some_and(|engine| engine.document().symbols.iter().any(|s| s.uuid == unit))
        };
        let path = candidates
            .iter()
            .find(|path| holds_unit(path))
            .or_else(|| candidates.first())
            .cloned()
            .or_else(|| link.sheet.is_root().then_some(root))?;
        Some((path, link.sheet.clone(), unit))
    }
}

/// Whether the parts read `tab` keeps still holds for `project` at the
/// sheet edit count `epoch`: the same count, parameters and variant names.
/// A failed read holds until the next edit, so it is not retried in a loop.
// TODO(p23 integration): use the Variant Manager's `read_holds`
// (`project_tab/variants/mod.rs`), which U1 moves to a sheet-only epoch for
// #3135; this copy follows trunk's.
fn read_is_current(tab: &ProjectTabState, project: &LoadedProject, epoch: u64) -> bool {
    let Some(parts) = tab.variant_parts.as_deref() else {
        return false;
    };
    let definitions = &project.data.variant_definitions;
    let names_hold = match parts {
        Ok(matrix) => {
            matrix.variants.len() == definitions.len()
                && matrix
                    .variants
                    .iter()
                    .zip(definitions)
                    .all(|(read, defined)| read.eq_ignore_ascii_case(defined))
        }
        Err(_) => true,
    };
    tab.variant_parts_epoch == epoch
        && tab.variant_parts_parameters.as_ref() == Some(&project.data.parameters)
        && names_hold
}
