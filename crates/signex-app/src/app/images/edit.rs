//! The edits of a placed image (#1116, mockup row 204) from the Properties ▸
//! Image rows and the resize handles. The core plans each as it plans
//! `set_image` (`state/commands/images.rs`), so one edit is one engine
//! command and one undo step on every surface.

use signex_types::schematic::SchImage;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::handlers::dock::row_edit::row_edit_reporting;
use crate::app::state::commands::images::image_in;

pub(crate) use crate::app::state::commands::images::{ImageFieldEdit, parse_image_field};

impl Signex {
    /// The image `id` on the sheet an edit acts on.
    pub(crate) fn image_on_edit_sheet(&self, id: Uuid) -> Result<SchImage, String> {
        image_on_edit_sheet(self, id)
    }

    /// Apply `edit` to the image `id` on the sheet an edit acts on, as one
    /// undo step; an edit that changes nothing sends nothing.
    pub(crate) fn edit_image(&mut self, id: Uuid, edit: &ImageFieldEdit) -> Result<(), String> {
        edit_image(self, id, edit)
    }
}

fn image_on_edit_sheet(app: &Signex, id: Uuid) -> Result<SchImage, String> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    image_in(engine.document(), id)
        .cloned()
        .ok_or_else(|| format!("no image {id} on this sheet"))
}

fn edit_image(app: &mut Signex, id: Uuid, edit: &ImageFieldEdit) -> Result<(), String> {
    let state = &app.document_state;
    let sheet = state.edit_path().ok_or("no schematic is open")?;
    let plan = state.plan_image_edit(sheet, id, edit)?;
    row_edit_reporting(app, plan.shown, plan.commands).map(|_| ())
}
