//! Compare variants' cross-probe (#3136, mockup row 59 view d): a line's
//! click opens its part's sheet, selects the part and zooms to it, the way a
//! reference jump does (`AfterOpen::Reveal`). A channel's copy of a part on a
//! repeated sheet opens on a channel tab, not on Editor (Caner, 2026-11-30):
//! its own channel's, else the sheet's first. A part that cannot be found is
//! said in Messages.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{ids, t};
use signex_output::RowChannel;
use signex_types::pcb::SymbolLink;
use signex_types::schematic::{InstancePath, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::app::compiled_design::{channel_tab_of, open_on_channel};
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
        probe_compared_part(self, project_id, designator, link, channel)
    }

    /// Open the sheet of the placed part `link` of `project_id`, select it
    /// and zoom to it; `channel` is set for a channel's copy of a part on a
    /// repeated sheet, which opens on its own channel's tab, else the
    /// sheet's first. `None` when the part is not found: the caller says so
    /// in Messages. Compare variants and the Variants panel both go to a
    /// part through here.
    pub(crate) fn reveal_variant_part(
        &mut self,
        project_id: ProjectId,
        link: Option<&SymbolLink>,
        channel: Option<&RowChannel>,
    ) -> Option<Task<Message>> {
        reveal_variant_part(self, project_id, link, channel)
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
        compared_part_sheet(self, project_id, placement, unit)
    }
}

fn probe_compared_part(
    app: &mut Signex,
    project_id: ProjectId,
    designator: &str,
    link: Option<SymbolLink>,
    channel: Option<RowChannel>,
) -> Task<Message> {
    if let Some(task) = app.reveal_variant_part(project_id, link.as_ref(), channel.as_ref()) {
        return task;
    }
    let line = t!(
        app.ui_state.i18n,
        ids::VARIANT_MANAGER_COMPARE_PART_GONE,
        "designator" => designator
    );
    // A warning, as the Variants panel's: the click did nothing.
    crate::diagnostics::log_warning(line.into_string());
    Task::none()
}

fn reveal_variant_part(
    app: &mut Signex,
    project_id: ProjectId,
    link: Option<&SymbolLink>,
    channel: Option<&RowChannel>,
) -> Option<Task<Message>> {
    // A channel's copy is placed on the repeated sheet's own placement.
    let placement = match (channel, link) {
        (Some(channel), _) => channel.part.sheet.clone(),
        (None, Some(link)) => link.sheet.clone(),
        (None, None) => return None,
    };
    let placed = link.or(channel.map(|channel| &channel.part))?;
    let unit = placed.units.first().copied()?;
    let path = app.compared_part_sheet(project_id, &placement, unit)?;
    let index =
        channel.and_then(|channel| channel_tab_of(&app.sheet_channels(&path), &channel.name));
    let open = match index {
        Some(_) => SheetOpen::plain(),
        None => SheetOpen::at(Some(placement)),
    };
    let item = Some(SelectedItem::new(unit, SelectedKind::Symbol));
    let open = open.then(AfterOpen::Reveal { item });
    Some(open_on_channel(app, path, index, open))
}

fn compared_part_sheet(
    app: &Signex,
    project_id: ProjectId,
    placement: &InstancePath,
    unit: Uuid,
) -> Option<PathBuf> {
    let docs = &app.document_state;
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
