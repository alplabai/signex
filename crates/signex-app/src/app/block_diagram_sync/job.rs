//! The generate and regenerate run itself, off the update thread: the
//! project's sheets are assembled and stitched as for a compile
//! (`app::design_read`), `signex_net::derive_block_diagram` says what the
//! hierarchy holds, and `signex_types::block_diagram` makes or merges the
//! diagram. The bytes go to the document store when the run lands (`mod.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_types::block_diagram::{
    BlockDiagram, DerivedDiagram, LinkState, RegenerateOptions, Regenerated, encode_block_diagram,
    generate_block_diagram, read_block_diagram, regenerate_block_diagram_with,
};
use signex_types::document_id::DocumentId;
use signex_types::project::ChannelNaming;
use signex_types::schematic::SchematicSheet;

use crate::app::block_diagram::SyncFound;
use crate::app::design_read::DesignGraph;
use crate::app::engine_ids::app_ids;
use crate::app::handlers::document_files::{FileWriteEnd, SaveExpect};
use crate::app::notebook_project::target_exists;
use crate::app::project_sheets::{self, OpenSheets};
use crate::app::state::scope::CaseFold;
use crate::persist::{ContentHash, DiskDrift, SaveOutcome};

/// Which of the two commands runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyncMode {
    /// `generate_block_diagram`: a new diagram; an existing file is replaced
    /// only with `overwrite`.
    Generate { overwrite: bool },
    /// `regenerate_block_diagram`: the changes to the saved diagram, written
    /// only with `apply`.
    Regenerate { apply: bool },
}

impl SyncMode {
    /// Whether the run writes the `.snxblk`: a generate, or an applied
    /// regenerate.
    pub(crate) fn writes(self) -> bool {
        matches!(
            self,
            Self::Generate { .. } | Self::Regenerate { apply: true }
        )
    }
}

/// Everything a run needs, owned so it can leave the UI thread.
pub(crate) struct SyncJob {
    pub(crate) mode: SyncMode,
    /// The `.snxblk` file.
    pub(crate) target: PathBuf,
    pub(crate) project_dir: PathBuf,
    /// The open sheets of the project, as their tabs hold them.
    pub(crate) open: OpenSheets,
    pub(crate) pages: Vec<PathBuf>,
    pub(crate) root: PathBuf,
    pub(crate) fold: CaseFold,
    pub(crate) naming: ChannelNaming,
    /// A regenerate marks unlinked a block whose sheet left the project
    /// (`unlink=apply`); with `false` it is listed as skipped instead.
    pub(crate) unlink: bool,
    /// The version a generate with `overwrite` may replace: the one its file
    /// held when the run started, `None` when nothing was there. The run's
    /// worker reads it first.
    pub(crate) at_start: Option<ContentHash>,
    /// `CommandArgs::agreed_before_switch` of its command.
    pub(crate) agreed_before_switch: bool,
}

impl SyncJob {
    /// Read the hierarchy, then generate or regenerate. Blocking, and writes
    /// nothing: the caller writes what the run gives. `Err` says why there
    /// is nothing to write.
    pub(crate) fn derive_write(self) -> Result<SyncRun, Translatable> {
        let derived = self.derive()?;
        match self.mode {
            SyncMode::Generate { overwrite } => self.generate(&derived, overwrite),
            SyncMode::Regenerate { apply } => self.regenerate(&derived, apply),
        }
    }

    /// Regenerate into `base`, the diagram as its tab holds it: the answer
    /// and the regenerated diagram with its changes. Nothing is written; the
    /// tab takes it as an undo step and its Save writes it. With `unlink`
    /// off, a block that would become unlinked is left for the review
    /// (mockup row 210).
    pub(crate) fn run_merge(
        self,
        base: &BlockDiagram,
    ) -> Result<(Value, Regenerated), Translatable> {
        let derived = self.derive()?;
        let options = RegenerateOptions {
            unlink: self.unlink,
        };
        let regenerated = regenerate_block_diagram_with(base, &derived, &mut app_ids(), options)
            .map_err(|e| not_run(e.to_string()))?;
        let answer = json!({
            "path": self.target.display().to_string(),
            "applied": true,
            "written": false,
            "into_tab": true,
            "changes": regenerated.changes,
            "skipped": regenerated.skipped,
            "summary": summary(&regenerated.diagram),
            "diagram": regenerated.diagram,
        });
        Ok((answer, regenerated))
    }

    /// The sync check (#3179): what the hierarchy holds and the changes a
    /// Re-sync would make to `base`, a copy of the diagram as its tab holds
    /// it, with unlinking counted. Nothing is written and `base` is not the
    /// tab's diagram, so the check changes nothing.
    pub(crate) fn run_check(self, base: &BlockDiagram) -> Result<SyncFound, Translatable> {
        let derived = self.derive()?;
        let options = RegenerateOptions { unlink: true };
        let regenerated = regenerate_block_diagram_with(base, &derived, &mut app_ids(), options)
            .map_err(|e| not_run(e.to_string()))?;
        Ok(SyncFound {
            derived,
            changes: regenerated.changes,
        })
    }

    fn derive(&self) -> Result<DerivedDiagram, Translatable> {
        let mut set = project_sheets::assemble_project_sheets_from(
            &self.open,
            &self.pages,
            &self.root,
            self.fold,
        );
        if let Some((path, why)) = set.unreadable.first() {
            return Err(
                Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_SHEET_UNREADABLE)
                    .arg("path", path.display().to_string())
                    .arg("reason", why.to_string()),
            );
        }
        forget_unsaved_ids(&mut set.sheets, &self.open).map_err(|(path, why)| {
            Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_OPEN_SHEET_FILE_UNREADABLE)
                .arg("path", project_relative(&path, &self.project_dir))
                .arg("reason", why.to_string())
        })?;
        let design = DesignGraph::read(&set, &self.project_dir).map_err(not_run)?;
        let paths: HashMap<_, _> = design
            .graph
            .paths
            .iter()
            .map(|(key, path)| (key.clone(), project_relative(path, &self.project_dir)))
            .collect();
        let derived = signex_net::derive_block_diagram(&design.project(), &self.naming, &paths);
        // A sheet with no id cannot be linked: refuse rather than leave its
        // block out (an empty diagram, or an unlink on the next Re-sync).
        if let Some(path) = derived.unidentified.first() {
            return Err(Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_SHEET_NO_ID)
                .arg("path", path.clone())
                .arg("count", derived.unidentified.len()));
        }
        Ok(derived)
    }

    fn generate(&self, derived: &DerivedDiagram, overwrite: bool) -> Result<SyncRun, Translatable> {
        if !overwrite && self.target.exists() {
            if self.agreed_before_switch {
                return Err(target_exists(true, &self.target));
            }
            return Err(self.about(ids::PROJECT_BLOCK_DIAGRAM_EXISTS));
        }
        let mut id_source = app_ids();
        let document = DocumentId::from_source(&mut id_source);
        let diagram = generate_block_diagram(derived, &mut id_source, document)
            .map_err(|e| not_run(e.to_string()))?;
        let text = encode_block_diagram(&diagram).map_err(|e| self.not_written(e.to_string()))?;
        let expect = match overwrite {
            // The caller asked for the file there, as the run found it, to
            // go (#4508): no later version, and none that came since.
            true => SaveExpect::Seen(self.at_start),
            false => SaveExpect::Seen(None),
        };
        let answer = json!({
            "path": self.target.display().to_string(),
            "written": true,
            "summary": summary(&diagram),
            "diagram": diagram,
        });
        Ok(SyncRun {
            answer,
            write: Some(self.write_of(text, expect)),
        })
    }

    fn regenerate(&self, derived: &DerivedDiagram, apply: bool) -> Result<SyncRun, Translatable> {
        let read = read_block_diagram(&self.target).map_err(|e| {
            self.about(ids::PROJECT_BLOCK_DIAGRAM_UNREADABLE)
                .arg("reason", e.to_string())
        })?;
        if apply && read.is_read_only() {
            return Err(self
                .about(ids::PROJECT_BLOCK_DIAGRAM_READ_ONLY)
                .arg("format", read.token.clone()));
        }
        let options = RegenerateOptions {
            unlink: self.unlink,
        };
        let regenerated =
            regenerate_block_diagram_with(&read.diagram, derived, &mut app_ids(), options)
                .map_err(|e| not_run(e.to_string()))?;
        let write = if apply && !regenerated.changes.is_empty() {
            let text = encode_block_diagram(&regenerated.diagram)
                .map_err(|e| self.not_written(e.to_string()))?;
            // Over the version merged into, and no later one.
            let merged_into = ContentHash::from_raw(*read.source_hash);
            Some(self.write_of(text, SaveExpect::Seen(Some(merged_into))))
        } else {
            None
        };
        let answer = json!({
            "path": self.target.display().to_string(),
            "applied": apply,
            "written": write.is_some(),
            "changes": regenerated.changes,
            "skipped": regenerated.skipped,
            "summary": summary(&regenerated.diagram),
            "diagram": regenerated.diagram,
        });
        Ok(SyncRun { answer, write })
    }

    fn write_of(&self, text: String, expect: SaveExpect) -> SyncWrite {
        SyncWrite {
            target: self.target.clone(),
            fold: self.fold,
            bytes: text.into_bytes(),
            expect,
            overwrites: self.mode == (SyncMode::Generate { overwrite: true }),
        }
    }

    pub(super) fn not_written(&self, reason: String) -> Translatable {
        self.about(ids::PROJECT_BLOCK_DIAGRAM_NOT_WRITTEN)
            .arg("reason", reason)
    }
}

/// What a run came to: the command's JSON result, true once `write` landed.
pub(crate) struct SyncRun {
    pub(crate) answer: Value,
    /// `None` when the run changes no file.
    pub(crate) write: Option<SyncWrite>,
}

/// The `.snxblk` a run writes, through the document store (`mod.rs`).
#[derive(Debug, Clone)]
pub(crate) struct SyncWrite {
    pub(crate) target: PathBuf,
    /// The case rule `target` is compared with an open diagram's path under.
    pub(crate) fold: CaseFold,
    pub(crate) bytes: Vec<u8>,
    pub(crate) expect: SaveExpect,
    /// A generate with `overwrite=true`.
    pub(crate) overwrites: bool,
}

impl SyncWrite {
    /// Why the diagram was not written, from how its write ended.
    pub(crate) fn refusal(
        target: &Path,
        expect: SaveExpect,
        overwrites: bool,
        end: &FileWriteEnd,
    ) -> Translatable {
        let about = |id| Translatable::new(id).arg("path", target.display().to_string());
        let is_new = expect == SaveExpect::Seen(None);
        match (&end.result, end.landed()) {
            (Ok(SaveOutcome::DiskChanged(DiskDrift::Changed | DiskDrift::Missing)), _)
                if overwrites =>
            {
                about(ids::PROJECT_BLOCK_DIAGRAM_CHANGED_SINCE)
            }
            (Ok(SaveOutcome::DiskChanged(DiskDrift::Changed)), _) if is_new => {
                about(ids::PROJECT_BLOCK_DIAGRAM_EXISTS)
            }
            (_, landed) => {
                let reason = landed.err().unwrap_or_default();
                about(ids::PROJECT_BLOCK_DIAGRAM_NOT_WRITTEN).arg("reason", reason)
            }
        }
    }
}

impl SyncJob {
    /// The message `id` about the diagram file.
    fn about(&self, id: signex_i18n::MessageId) -> Translatable {
        Translatable::new(id).arg("path", self.target.display().to_string())
    }
}

/// Text from the reader or the model, which has no catalog id of its own.
pub(super) fn not_run(reason: String) -> Translatable {
    Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NOT_RUN).arg("reason", reason)
}

/// An open sheet whose id is not in its file yet (minted when it was opened,
/// not saved since) is read as having none: the id would change next
/// session, so a block linked to it would not stay linked. Reads the head of
/// each open sheet's file; off the UI thread. An open sheet whose file is
/// missing (never saved, or deleted since) or does not read is not one
/// without an id: `Err` names its path and why, for its own message.
fn forget_unsaved_ids(
    sheets: &mut HashMap<PathBuf, SchematicSheet>,
    open: &OpenSheets,
) -> Result<(), (PathBuf, std::io::Error)> {
    for (path, sheet) in sheets.iter_mut() {
        if !open.contains_key(path) {
            continue;
        }
        let on_disk = crate::app::document_ids::try_read_header_id(path)
            .map_err(|why| (path.clone(), why))?;
        if !sheet.uuid.is_nil() && on_disk.map(|id| id.as_uuid()) != Some(sheet.uuid) {
            sheet.uuid = uuid::Uuid::nil();
        }
    }
    Ok(())
}

/// The counts a person reads first.
fn summary(diagram: &BlockDiagram) -> Value {
    let unlinked = diagram
        .blocks
        .iter()
        .filter(|b| {
            b.sheet
                .as_ref()
                .is_some_and(|l| l.state == LinkState::Unlinked)
        })
        .count();
    json!({
        "blocks": diagram.blocks.len(),
        "connections": diagram.connections.len(),
        "unlinked": unlinked,
    })
}

/// `path` relative to `dir` with `/` between its parts; the whole path,
/// `/`-separated, when it is not under `dir`.
fn project_relative(path: &Path, dir: &Path) -> String {
    match path.strip_prefix(dir) {
        Ok(relative) => relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_path_is_written_relative_with_forward_slashes() {
        let dir = Path::new("/p/demo");
        assert_eq!(
            project_relative(&dir.join("power").join("buck.snxsch"), dir),
            "power/buck.snxsch"
        );
        assert_eq!(
            project_relative(Path::new("/x/y.snxsch"), dir),
            "/x/y.snxsch"
        );
    }
}
