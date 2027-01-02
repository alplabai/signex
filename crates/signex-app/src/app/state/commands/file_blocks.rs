//! `place_design_block path=<.snxsch> at=x,y [document=..]` (#1667) and
//! `place_snippet name=.. [scope=..] at=x,y [document=..]` (#1283): the
//! content of another sheet file placed as one undo step, its parts numbered
//! as a paste is. The file was read before the command ran
//! (`command/edit_reads.rs`). The anchor is the grid-snapped centre of the
//! content, as the cursor holds it; the picker and the Snippets panel
//! (`handlers/placement_extras/design_block.rs`) make their copy with the
//! same [`design_block`].

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use signex_engine::DesignBlock;
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource;
use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::{Point, SchematicSheet};

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, path_operand,
    text,
};
use crate::app::core::call_context::ReuseFolders;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::reuse_names::{checked_name, scope_of};
use crate::app::state::DocumentState;

/// The snippet a call names.
pub(crate) struct NamedSnippet {
    scope: ReuseScope,
    name: String,
    /// Where it is kept, its extension as a new one is written; the file
    /// itself may spell it in another case (#3756).
    pub(crate) entry: PathBuf,
}

/// The design block in `sheet`, read from `path`, anchored at its centre on
/// a grid of `grid_mm`, or why there is none.
pub(crate) fn design_block(
    path: &Path,
    sheet: &SchematicSheet,
    grid_mm: f64,
    ids: &mut dyn IdSource,
) -> Result<DesignBlock, String> {
    DesignBlock::from_sheet(sheet, grid_mm, ids)
        .map_err(|error| format!("{} could not be placed ({error})", path.display()))?
        .ok_or_else(|| format!("{} holds nothing to place", path.display()))
}

/// What is said of the sheet symbols of `path` a block leaves out; `None`
/// when it has none.
pub(crate) fn left_out_notice(path: &Path, sheet_symbols: usize) -> Option<Notice> {
    (sheet_symbols > 0).then(|| {
        let line = Translatable::new(ids::NOTICE_DESIGN_BLOCK_SKIPPED)
            .arg("count", sheet_symbols.to_string())
            .arg("file", path.display().to_string());
        Notice::new(NoticeLevel::Info, line)
    })
}

/// What is said of a sheet of the project whose designators a block could not
/// count, for the reason `why`.
fn uncounted_notice((path, why): (PathBuf, String)) -> Notice {
    let line = Translatable::new(ids::NOTICE_DESIGN_BLOCK_UNCOUNTED)
        .arg("file", path.display().to_string())
        .arg("why", why);
    Notice::new(NoticeLevel::Warning, line)
}

impl DocumentState {
    pub(super) fn plan_place_design_block(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let path = path_operand(operands)?;
            let at = self.grid_point(call, sheet, operands, "at")?;
            let read = (self.prefetched_block(path)?)
                .ok_or_else(|| format!("there is no file at {}", path.display()))?;
            Ok(self.plan_block(call, (sheet, at), (path, &read), Map::new())?)
        })
    }

    pub(super) fn plan_place_snippet(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let NamedSnippet { scope, name, entry } =
                self.named_snippet(&call.reuse_folders, sheet, operands)?;
            let file = self.snippet_file(&entry);
            let at = self.grid_point(call, sheet, operands, "at")?;
            let read = (self.prefetched_sheet(&file)?)
                .ok_or_else(|| format!("the {} has no snippet named {name}", scope.token()))?;
            let answer = Map::from_iter([
                ("name".to_string(), name.into()),
                ("scope".to_string(), scope.token().into()),
                (
                    "file".to_string(),
                    file.to_string_lossy().into_owned().into(),
                ),
            ]);
            Ok(self.plan_block(call, (sheet, at), (&file, &read), answer)?)
        })
    }

    /// The content of `file` with its centre at a point of a sheet. What was
    /// placed is added to `answer`.
    fn plan_block(
        &self,
        call: &CommandCall,
        (sheet, at): (&Path, Point),
        (file, read): (&Path, &SchematicSheet),
        mut answer: Map<String, Value>,
    ) -> Result<SheetPlan, String> {
        let block = design_block(file, read, call.view_grid_mm, &mut &call.ids)?;
        // The file is of the branch there is now, so its sheet must be too.
        self.refuse_sheet_behind(sheet)?;
        let left_out = block.skipped_sheet_symbols;
        answer.insert("placed".into(), block.copied.payload.item_count().into());
        answer.insert("skipped_sheet_symbols".into(), left_out.into());
        let (mut numbering, uncounted) =
            self.block_numbering(sheet, &block.copied.payload, call.paste.clone())?;
        let commands = numbering
            .apply(&block.copied.payload)
            .place_commands(at, &mut &call.ids)
            .map_err(|error| format!("It could not be placed: {error}"))?;
        let mut notices: Vec<Notice> = left_out_notice(file, left_out).into_iter().collect();
        notices.extend(uncounted.into_iter().map(uncounted_notice));
        Ok(SheetPlan {
            sheet: sheet.to_path_buf(),
            commands,
            answer: SheetAnswer::Planned(Value::Object(answer)),
            shown: RunShown::PLACED_BLOCK,
            asked: AskedAs::Operands,
            notices,
        })
    }

    /// The snippet `operands` name for an edit of `sheet`. Reads no disk.
    pub(crate) fn named_snippet(
        &self,
        folders: &ReuseFolders,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<NamedSnippet, String> {
        let scope = scope_of(text(operands, "scope").ok())?;
        let name = checked_name(text(operands, "name").unwrap_or(""), "snippet")?;
        let folder = self.reuse_folder(folders, scope, Some(sheet))?;
        let entry = ReuseKind::Snippet.entry_path(&folder, &name);
        Ok(NamedSnippet { scope, name, entry })
    }

    /// The folder `scope` keeps its entries under: the folder of the project
    /// of `sheet` (else the project in view), or the user's library folder.
    pub(crate) fn reuse_folder(
        &self,
        folders: &ReuseFolders,
        scope: ReuseScope,
        sheet: Option<&Path>,
    ) -> Result<PathBuf, String> {
        match scope {
            ReuseScope::Library => (folders.library.clone())
                .ok_or_else(|| "this machine has no user folder for a library".to_string()),
            ReuseScope::Project => sheet
                .and_then(|sheet| self.document_project(sheet))
                .map(|project| project.dir().to_path_buf())
                .or_else(|| folders.project_in_view.clone())
                .ok_or_else(|| {
                    "no project is open; keep it in the `library` scope instead".to_string()
                }),
        }
    }

    /// The file of the snippet kept at `entry`: the one the edit's reads
    /// took, else as the listing the command runs on holds it.
    fn snippet_file(&self, entry: &Path) -> PathBuf {
        match (
            self.prefetched_snippet_file(entry),
            &self.agent_edits.reuse_listing,
        ) {
            (Some(file), _) => file.clone(),
            (None, Some(listing)) => listing.file_of(ReuseKind::Snippet, entry),
            (None, None) => entry.to_path_buf(),
        }
    }
}
