//! The operand forms of the placement extras that read a file (#1667):
//! `place_design_block path=.. at=x,y` and `import_graphics path=.. at=x,y`.
//! Each ends in the commit its click ends in, as one undo step. The file is
//! read off the UI thread before the edit runs (`edit_reads`). The anchor is
//! the grid-snapped centre of the content, as the cursor holds it, and `at` is
//! refused off the grid as for any placement.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;

use super::part_operands::place_from_payload;
use super::placement_operands::run_on_document;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;

use super::Ran;

/// The `path` operand.
pub(super) fn path_operand(args: &CommandArgs) -> Result<PathBuf, String> {
    match args.operand("path") {
        Some(OperandValue::Path(path)) => Ok(PathBuf::from(path)),
        _ => Err("operand `path` is missing".to_string()),
    }
}

/// `place_design_block path=<.snxsch> at=x,y [document=..]`: answers with
/// how many objects were placed and how many sheet symbols were left out.
pub(super) fn place_design_block(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_on_document(app, args, |app| {
        let (_, answer) = place_from_payload(app, |app, sheet| {
            let path = path_operand(args)?;
            let at = app.grid_point(sheet, args, "at")?;
            let read = app
                .document_state
                .prefetched_sheet(&path)?
                .ok_or_else(|| format!("there is no file at {}", path.display()))?;
            let block = app.design_block_from(&path, Ok(Arc::new(read)))?;
            let answer = json!({
                "placed": block.copied.payload.item_count(),
                "skipped_sheet_symbols": block.skipped_sheet_symbols,
            });
            let commands = app.fragment_commands(&block.copied, sheet, at)?;
            Ok((commands, answer))
        })?;
        Ok(CommandOutcome::Answered(answer))
    })
}

/// `import_graphics path=<.dxf> at=x,y [document=..]`: answers with how
/// many drawings were placed and how many entities were skipped.
pub(super) fn import_graphics(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_on_document(app, args, |app| {
        let (_, answer) = place_from_payload(app, |app, sheet| {
            let path = path_operand(args)?;
            let at = app.grid_point(sheet, args, "at")?;
            let dxf = app.document_state.prefetched_text(&path)?;
            let graphics = signex_engine::drawings_from_dxf(
                &dxf,
                app.imported_graphics_width_mm(),
                &mut crate::app::engine_ids::app_ids(),
            )
            .map(Arc::new)
            .map_err(|error| format!("{}: {error}", path.display()));
            let skipped = graphics.as_ref().map_or(0, |g| g.skipped);
            let copied = app.graphics_from(&path, graphics)?;
            let answer = json!({
                "placed": copied.payload.item_count(),
                "skipped": skipped,
            });
            Ok((app.fragment_commands(&copied, sheet, at)?, answer))
        })?;
        Ok(CommandOutcome::Answered(answer))
    })
}
