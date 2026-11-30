//! Compare variants' cross-probe (#3136, mockup row 59 view d): a line's
//! click opens its part's sheet, selects the part and zooms to it, the way a
//! reference jump does (`AfterOpen::Reveal`). A channel's copy of a part on a
//! repeated sheet opens on a channel tab, not on Editor (Caner, 2026-11-30):
//! its own channel's, else the sheet's first. A part that cannot be found is
//! said in Messages.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{ids, t};
use signex_output::RowChannel;
use signex_types::pcb::SymbolLink;
use signex_types::schematic::{InstancePath, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::project_sheets::{project_pages, project_root_sheet_path};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Select and zoom to the part `designator` names: `link` is the placed
    /// part, `channel` set for a channel's copy of a part on a repeated sheet.
    pub(super) fn probe_compared_part(
        &mut self,
        project_id: ProjectId,
        designator: &str,
        link: Option<SymbolLink>,
        channel: Option<RowChannel>,
    ) -> Task<Message> {
        // A channel's copy is placed on the repeated sheet's own placement.
        let placement = match (&channel, link.as_ref()) {
            (Some(channel), _) => Some(&channel.part.sheet),
            (None, Some(link)) => Some(&link.sheet),
            (None, None) => None,
        };
        let unit = link.as_ref().and_then(|link| link.units.first().copied());
        let found = placement.zip(unit).and_then(|(placement, unit)| {
            let path = self.compared_part_sheet(project_id, placement, unit)?;
            Some((placement.clone(), unit, path))
        });
        let Some((placement, unit, path)) = found else {
            let line = t!(
                self.ui_state.i18n,
                ids::VARIANT_MANAGER_COMPARE_PART_GONE,
                "designator" => designator
            );
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        let index = channel.and_then(|channel| self.channel_tab_of(&path, &channel.name));
        let tabs = &mut self.ui_state.compiled_design.channel_tabs;
        let open = match index {
            Some(index) => {
                tabs.insert(path.clone(), index);
                SheetOpen::plain()
            }
            None => {
                tabs.remove(&path);
                SheetOpen::at(Some(placement))
            }
        };
        let item = Some(SelectedItem::new(unit, SelectedKind::Symbol));
        self.open_sheet(path, open.then(AfterOpen::Reveal { item }))
    }

    /// The sheet file of the part with the unit `unit` placed at
    /// `placement`: the walked hierarchy's, else an open sheet of the project
    /// holding the unit, else the root sheet for the root placement.
    fn compared_part_sheet(
        &self,
        project_id: ProjectId,
        placement: &InstancePath,
        unit: Uuid,
    ) -> Option<PathBuf> {
        let docs = &self.document_state;
        let project = docs.project_by_id(project_id)?;
        let walked = (!placement.is_root())
            .then(|| docs.project_fs.facts.hierarchy_of(project_id))
            .flatten()
            .and_then(|hierarchy| hierarchy.sheet_path_at(placement));
        let holds_unit = |path: &PathBuf| {
            docs.engines
                .get(path)
                .is_some_and(|engine| engine.document().symbols.iter().any(|s| s.uuid == unit))
        };
        walked
            .or_else(|| project_pages(Some(project)).into_iter().find(holds_unit))
            .or_else(|| {
                placement
                    .is_root()
                    .then(|| project_root_sheet_path(project))
                    .flatten()
            })
    }

    /// The channel tab of the sheet at `path` named `channel` (the innermost
    /// name of a nested channel, `A1/CH2`), else its first channel; `None`
    /// when the sheet shows no channels.
    fn channel_tab_of(&self, path: &Path, channel: &str) -> Option<u32> {
        let channels = self.sheet_channels(path);
        let innermost = channel.rsplit('/').next().unwrap_or(channel);
        channels
            .iter()
            .find(|occurrence| occurrence.name == innermost)
            .or_else(|| channels.first())
            .map(|occurrence| occurrence.index)
    }
}
