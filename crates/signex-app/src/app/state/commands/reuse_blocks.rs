//! `place_board_reuse_block document=<board> name=<name> (ids=.. |
//! designator=..) [degrees=<turn>]` (#2410): a saved block of the board's
//! project laid down around a component, its copper with it, as one undo
//! step. The project's blocks are read before the command is planned. Rules:
//! `docs/PCB_TOOLS.md`, "Design reuse blocks".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::pcb::reuse_block::{self, ReusePlacement};
use signex_engine::pcb::{BoardCommand, placement};
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// A block placed around a component, run as one undo step.
#[derive(Debug)]
pub(crate) struct ReuseBlockPlan {
    pub(crate) board: PathBuf,
    pub(crate) name: String,
    pub(crate) anchor: Uuid,
    pub(crate) degrees: f64,
    /// None when the block lays nothing down.
    pub(crate) commands: Vec<BoardCommand>,
    /// What the placement made, for the answer and the line in Messages.
    placed: PlacedBlock,
}

#[derive(Debug)]
struct PlacedBlock {
    anchor: String,
    /// Each block designator and the component it placed.
    footprints: Vec<(String, String)>,
    tracks: usize,
    vias: usize,
}

impl ReuseBlockPlan {
    /// What the command answers once the block is on the board.
    pub(crate) fn answer(&self) -> Value {
        json!({
            "document": self.board.display().to_string(),
            "name": self.name.trim(),
            "anchor": self.placed.anchor,
            "footprints": self.placed.footprints,
            "tracks": self.placed.tracks,
            "vias": self.placed.vias,
        })
    }

    /// The line Messages gets once the block is on the board.
    pub(crate) fn notice(&self) -> Notice {
        let placed = &self.placed;
        let text = Translatable::new(ids::PCB_REUSE_BLOCK_PLACED)
            .arg("name", self.name.trim())
            .arg("anchor", placed.anchor.as_str())
            .arg("footprints", placed.footprints.len().to_string())
            .arg("tracks", placed.tracks.to_string())
            .arg("vias", placed.vias.to_string());
        Notice::new(NoticeLevel::Info, text)
    }
}

/// Why a block is not placed.
#[derive(Debug)]
pub(crate) enum BlockNotPlaced {
    /// The block folder of the project in `folder` could not be listed, or no
    /// block `name` is kept from it. The store words which one, and marks a
    /// failed read answered (`board_reuse::reuse_block_refused`).
    NotKept {
        folder: PathBuf,
        name: String,
    },
    Text(String),
}

impl From<String> for BlockNotPlaced {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

impl DocumentState {
    pub(super) fn plan_place_board_reuse_block(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        self.reuse_block_folder(&path)?;
        let anchor = self.board_component(&path, board, operands)?;
        let degrees = match operands.get("degrees") {
            Some(OperandValue::Angle(degrees)) => *degrees,
            _ => 0.0,
        };
        let name = text(operands, "name").unwrap_or_default().trim();
        self.reuse_block_placement(&path, name, anchor, degrees, &mut &call.ids)
            .map(CommandPlan::ReuseBlock)
            .map_err(PlanRefusal::ReuseBlock)
    }

    /// The folder of the project `board` belongs to: where its blocks live.
    pub(crate) fn reuse_block_folder(&self, board: &Path) -> Result<PathBuf, String> {
        (self.document_project(board))
            .or_else(|| self.project_for_path(board))
            .and_then(|project| project.path.parent().map(Path::to_path_buf))
            .ok_or_else(|| {
                "the board is in no open project, and reuse blocks are kept per project".to_string()
            })
    }

    /// The block `name` of the project of `board`, as kept in the Model;
    /// refused when the project's blocks or its file could not be read, or it
    /// has none so named.
    pub(crate) fn reuse_block(
        &self,
        board: &Path,
        name: &str,
    ) -> Result<&PcbBoard, BlockNotPlaced> {
        let folder = self.reuse_block_folder(board)?;
        let name = name.trim();
        let kept = match self.reuse_blocks.read_failure(&folder) {
            Some(_) => None,
            None => self.reuse_blocks.block(&folder, name),
        };
        kept.ok_or_else(|| BlockNotPlaced::NotKept {
            folder,
            name: name.to_string(),
        })
    }

    /// The project's block `name` placed on `board` around `anchor`, turned by
    /// `degrees`. The block must be in the Model.
    pub(crate) fn reuse_block_placement(
        &self,
        board: &Path,
        name: &str,
        anchor: Uuid,
        degrees: f64,
        ids: &mut dyn IdSource,
    ) -> Result<ReuseBlockPlan, BlockNotPlaced> {
        let block = self.reuse_block(board, name)?;
        let on = self
            .pcb_board(board)
            .ok_or_else(|| "the board is not open".to_string())?;
        let anchor_name = (on.footprints.iter())
            .find(|fp| fp.uuid == anchor)
            .map(placement::name)
            .unwrap_or_default();
        let ReusePlacement {
            commands,
            footprints,
            tracks,
            vias,
        } = reuse_block::place(block, on, anchor, degrees, &mut || ids.next_id())
            .map_err(|refusal| refusal.to_string())?;
        Ok(ReuseBlockPlan {
            board: board.to_path_buf(),
            name: name.to_string(),
            anchor,
            degrees,
            commands,
            placed: PlacedBlock {
                anchor: anchor_name,
                footprints,
                tracks,
                vias,
            },
        })
    }
}
