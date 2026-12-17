//! Save as column preset… (mockup row 113): the shown columns as a BOM
//! template (`snxbomt/1`, `docs/BOM_COLUMNS.md`), asked for a file here and
//! written through the BOM dialog's template path, which writes it
//! crash-safely off the UI thread.

use iced::Task;
use signex_i18n::ids;
use signex_output::bom::studio::StudioColumn;
use signex_output::bom::{BomColumn, template_of_columns};
use signex_types::bom_template::encode_bom_template;

use crate::app::state::ProjectId;
use crate::app::{BomColumnSetMsg, BomPreviewMsg, Message, Signex};

/// The extension of a BOM template file.
const PRESET_EXT: &str = "snxbomt";
/// The file name the picker starts with.
const PRESET_NAME: &str = "bom-columns";

/// The BOM column a Studio column exports as; `None` for one a BOM file has
/// no column for (the line number, the supplier PN no price cache holds, a
/// supplier's group, the status).
fn bom_column_of(column: &StudioColumn) -> Option<BomColumn> {
    Some(match column {
        StudioColumn::Value => BomColumn::Value,
        StudioColumn::Designators => BomColumn::Designator,
        StudioColumn::Qty => BomColumn::Qty,
        StudioColumn::Footprint => BomColumn::Footprint,
        StudioColumn::Mpn => BomColumn::Custom("MPN".to_string()),
        StudioColumn::Manufacturer => BomColumn::Custom("Manufacturer".to_string()),
        StudioColumn::Description => BomColumn::Description,
        StudioColumn::Supplier => BomColumn::Distributor,
        StudioColumn::UnitPrice => BomColumn::UnitPrice,
        StudioColumn::LineTotal => BomColumn::ExtendedPrice,
        StudioColumn::Stock => BomColumn::Stock,
        StudioColumn::BuyQty => BomColumn::BuyQty,
        StudioColumn::PriceAge => BomColumn::PriceAge,
        StudioColumn::Index
        | StudioColumn::SupplierPn
        | StudioColumn::PerSupplier(_)
        | StudioColumn::Status => return None,
    })
}

/// The template columns of the shown Studio columns, in order.
pub(super) fn preset_columns(shown: &[StudioColumn]) -> Vec<BomColumn> {
    shown.iter().filter_map(bom_column_of).collect()
}

impl Signex {
    /// Close the chooser and ask where to save the shown columns as a
    /// template. The file text is made now, so the file holds the columns of
    /// this moment.
    pub(super) fn save_bom_column_preset(&mut self, id: ProjectId) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        tab.menu = None;
        let columns = preset_columns(&tab.shown_columns());
        let text = match encode_bom_template(&template_of_columns(&columns)) {
            Ok(text) => text,
            Err(why) => {
                crate::diagnostics::log_warning(self.ui_state.i18n.message_plain(
                    ids::BOM_STUDIO_PRESET_NOT_SAVED,
                    &[("why", why.to_string().into())],
                ));
                return Task::none();
            }
        };
        let source = self.project_bom_source(id);
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::BOM_STUDIO_PRESET_TITLE)
            .filter_in(i18n, ids::BOM_TEMPLATE_FILTER, &[PRESET_EXT])
            .set_file_name(format!("{PRESET_NAME}.{PRESET_EXT}"));
        let target = self.save_target(source.as_deref());
        Task::perform(
            async move { target.dialog(dialog).await.save_file().await },
            move |path| {
                Message::BomPreview(BomPreviewMsg::ColumnSet(
                    BomColumnSetMsg::TemplateSavePicked {
                        columns: columns.clone(),
                        text: text.clone(),
                        path,
                    },
                ))
            },
        )
    }
}
