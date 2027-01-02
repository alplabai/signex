//! `import_dxf path=.. [layer=..] [document=..]` and `import_dxf_outline
//! path=.. [document=..]` (#2410): a file's drawing onto a layer of the named
//! board, else the board in view, or its largest closed shape as the board
//! outline. The command is checked here before the file is read; the router
//! starts the read, and the import is made from what it gave. Design note:
//! `docs/BOARD_IMPORT_AND_REUSE.md`, "DXF import".

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::dxf::{DxfImportSummary, DxfTarget, check_dxf_target, dxf_import_command};
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::object_id::IdSource;

use super::board::is_read_only;
use super::{CommandCall, CommandPlan, PlanRefusal, named, text};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::DocumentKind;
use crate::app::state::{DocumentState, untranslated};

/// A file to read, and where its drawing goes.
#[derive(Debug)]
pub(crate) struct DxfImportPlan {
    pub(crate) board: PathBuf,
    pub(crate) target: DxfTarget,
    pub(crate) path: PathBuf,
}

/// The import of a read file, to run as one undo step of its board.
#[derive(Debug)]
pub(crate) struct DxfImport {
    pub(crate) command: BoardCommand,
    pub(crate) summary: DxfImportSummary,
    /// The board revision the command was made for.
    pub(crate) revision: u64,
}

impl DocumentState {
    pub(super) fn plan_import_dxf(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        planned(self, call, operands, "import_dxf", |id| {
            let token = text(operands, "layer")?;
            parse_pcb_layer(token)
                .map(DxfTarget::Layer)
                .ok_or_else(|| format!("`{id}`: {token:?} is not a board layer"))
        })
    }

    pub(super) fn plan_import_dxf_outline(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        planned(self, call, operands, "import_dxf_outline", |_| {
            Ok(DxfTarget::Outline)
        })
    }

    /// The import of the file's `text` onto `board` at `target`.
    pub(crate) fn dxf_import(
        &self,
        board: &Path,
        target: DxfTarget,
        text: &str,
        ids: &mut dyn IdSource,
    ) -> Result<DxfImport, Translatable> {
        let engine = self.board_engine(board).ok_or_else(|| {
            Translatable::new(ids::PCB_PRIM_BOARD_GONE)
                .arg("what", Translatable::new(ids::PCB_DXF_IMPORT_STEP))
        })?;
        if is_read_only(engine.board()) {
            return Err(Translatable::new(ids::PCB_PRIM_READ_ONLY));
        }
        let (command, summary) = dxf_import_command(engine.board(), text, target, ids)
            .map_err(|why| untranslated(why.to_string()))?;
        Ok(DxfImport {
            command,
            summary,
            revision: engine.revision(),
        })
    }
}

/// The import the command `id` asks for: its file, then its board, then where
/// on the board it goes.
fn planned(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    id: &str,
    target: impl FnOnce(&str) -> Result<DxfTarget, String>,
) -> Result<CommandPlan, PlanRefusal> {
    let path = match operands.get("path") {
        Some(OperandValue::Path(path)) => PathBuf::from(path),
        _ => return Err(format!("`{id}` needs the operand `path`").into()),
    };
    let board = import_board(docs, call, operands, id)?;
    let target = target(id)?;
    check_dxf_target(target).map_err(|why| format!("`{id}`: {why}"))?;
    Ok(CommandPlan::ImportDxf(DxfImportPlan {
        board,
        target,
        path,
    }))
}

/// The board the `document` operand names, else the board in view.
fn import_board(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    id: &str,
) -> Result<PathBuf, String> {
    if !matches!(operands.get("document"), Some(OperandValue::Document(_))) {
        return (call.implied_board.clone())
            .ok_or_else(|| format!("`{id}` needs a board in view or the operand `document`"));
    }
    let entry = named(call)?;
    if entry.kind != DocumentKind::Pcb {
        return Err(format!(
            "`{id}` imports onto a board, and {} is not one",
            entry.name
        ));
    }
    let path = (entry.path.clone()).ok_or_else(|| format!("{} has no file", entry.name))?;
    if docs.board_engine(&path).is_none() {
        return Err(format!("`{id}`: {} is not open", entry.name));
    }
    Ok(path)
}
