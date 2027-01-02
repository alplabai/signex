//! `show_image_in_folder id=.. [document=..]` (#1116, mockup row 204): the
//! file's paths; a window also shows it in the file manager. It answers with
//! JSON; see docs/CLI.md, "Images". `set_image`, `place_graphic` and
//! `relink_image` are planned in the core (`state/commands/images.rs`,
//! `image_files.rs`).

use iced::Task;
use uuid::Uuid;

use super::placement_operands::text;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;

use super::Ran;

/// The `id` operand as an image id.
fn image_id(args: &CommandArgs) -> Result<Uuid, String> {
    let id = text(args, "id")?;
    Uuid::parse_str(id.trim()).map_err(|_| format!("`id` must be an image id (a uuid), got `{id}`"))
}

/// `show_image_in_folder id=.. [document=..]`: answers with the paths; in a
/// window the file manager shows the file too. A read-only sheet is fine.
pub(super) fn show_image_in_folder(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match image_id(args) {
        Ok(id) => id,
        Err(reason) => return super::operand_handlers::refused(reason),
    };
    let sheet = match args.operand("document") {
        Some(OperandValue::Document(_)) => {
            match super::document_operands::named_sheet(app, args, "show_image_in_folder") {
                Ok(path) => Some(path),
                Err(reason) => return super::operand_handlers::refused(reason),
            }
        }
        _ => None,
    };
    let run = |app: &mut Signex| match app.image_folder_answer(id) {
        Ok(answer) => {
            let shown = answer["shown"].as_bool().unwrap_or(false);
            let task = if shown {
                app.show_image_in_folder(id)
            } else {
                Task::none()
            };
            (CommandOutcome::Answered(answer), task)
        }
        Err(reason) => super::operand_handlers::refused(reason),
    };
    match sheet {
        Some(path) => app.on_edit_target(&path, run),
        None => run(app),
    }
}
