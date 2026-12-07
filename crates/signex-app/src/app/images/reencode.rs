//! A copy sent to a free name (#3275): the sheet a save writes names the
//! path the picture landed at, never the taken one. The save encodes its
//! bytes before its copies run, so when one is renamed the copies' worker
//! encodes the sheet again with its images following, and the write, which
//! runs after the copies, takes those bytes. The open sheet follows in
//! `update` as before (`copy::images_follow_copy`).

use std::sync::{Arc, Mutex, PoisonError};

use signex_types::format::BodyStorage;
use signex_types::image_asset::PendingImageCopy;
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::{SchDrawing, SchematicSheet};

use super::copy::CopyResult;
use super::read::CopyLanded;
use crate::app::Signex;
use crate::app::project_bodies::RefsOnlySave;
use crate::persist::{DocumentSaveJob, SaveOutcome, SharedBytes};

/// Where the save puts the sheet's library symbol bodies, owned so a worker
/// can encode with it.
enum Bodies {
    /// A Save As: a new document with this id, its bodies embedded.
    Copy(uuid::Uuid),
    /// A plain save writing refs only into its project's table.
    Project {
        table: ProjectLibSymbols,
        pointer: String,
    },
    /// A plain save that keeps the bodies as the sheet holds them.
    AsHeld,
}

/// The sheet a save encoded, its text widths measured, kept for a second
/// encode once a copy took a free name.
pub(crate) struct SheetSnapshot {
    sheet: SchematicSheet,
    bodies: Bodies,
}

/// The bytes a write takes in place of its own: put by the copies' worker,
/// taken by the write that runs after it.
#[derive(Clone, Default)]
pub(crate) struct Reencoded(Arc<Mutex<Option<Result<Vec<u8>, String>>>>);

impl Reencoded {
    fn put(&self, bytes: Result<Vec<u8>, String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(bytes);
    }

    /// The re-encoded bytes, once; `None` when no copy was renamed.
    fn take(&self) -> Option<Result<Vec<u8>, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// A sheet write that takes the bytes its save's copies re-encoded, if any.
pub(crate) struct ReencodedWrite {
    job: DocumentSaveJob,
    reencoded: Reencoded,
}

impl ReencodedWrite {
    pub(crate) fn new(job: DocumentSaveJob, reencoded: Reencoded) -> Self {
        Self { job, reencoded }
    }

    /// Write, blocking: run it off the UI thread, after the copies. Returns
    /// the outcome and the bytes written. A failed re-encode writes nothing,
    /// so the file never names the taken path.
    pub(crate) fn run(self) -> (Result<SaveOutcome, String>, SharedBytes) {
        let job = match self.reencoded.take() {
            Some(Ok(bytes)) => self.job.with_bytes(bytes),
            Some(Err(reason)) => return (Err(reason), self.job.bytes()),
            None => self.job,
        };
        let bytes = job.bytes();
        (job.run(), bytes)
    }
}

impl SheetSnapshot {
    /// Encode the sheet again when a copy of `results` was renamed, its
    /// images naming that copy's path and content pointing where it landed,
    /// and hand the bytes to the write. A failed encode is handed on too:
    /// the write then fails rather than name the taken path.
    pub(crate) fn reencode_after(
        mut self,
        results: &[(PendingImageCopy, CopyResult)],
        reencoded: &Reencoded,
    ) {
        let mut renamed = false;
        for (copy, result) in results {
            if let Ok(CopyLanded::Renamed(to)) = result {
                renamed = true;
                follow_in_place(&mut self.sheet, &copy.file, &copy.hash, to);
            }
        }
        if renamed {
            reencoded.put(self.encode());
        }
    }

    /// The sheet's bytes, as the save encoded them. The widths were measured
    /// when the snapshot was taken, so the encode keeps them as recorded.
    fn encode(self) -> Result<Vec<u8>, String> {
        let engine = signex_engine::Engine::new(self.sheet).map_err(|e| e.to_string())?;
        let encoded = match &self.bodies {
            Bodies::Copy(id) => engine.serialize_as_copy_with_extents(*id, |_| None),
            Bodies::Project { table, pointer } => {
                let storage = BodyStorage::Project {
                    table,
                    project_file: pointer.as_str(),
                };
                engine.serialize_with_extents_as(Some(storage), |_| None)
            }
            Bodies::AsHeld => engine.serialize_with_extents_as(None, |_| None),
        };
        encoded
            .map(String::into_bytes)
            .map_err(|e| format!("the sheet could not be encoded again: {e}"))
    }
}

/// Point the images of `sheet` naming `(from, hash)` at `to`, as the follow
/// step does in the open sheet.
fn follow_in_place(sheet: &mut SchematicSheet, from: &str, hash: &str, to: &str) {
    for drawing in &mut sheet.drawings {
        if let SchDrawing::Image(image) = drawing
            && image.file == from
            && image.hash == hash
        {
            image.file = to.to_string();
        }
    }
}

impl Signex {
    /// The sheet `engine` holds as a save that wrote `encoded` encodes it:
    /// a Save As to a new document (`new_document`) under the id `encoded`
    /// carries, a plain save with its bodies stored as
    /// `encode_sheet_for_save` stores them under `refs_only`. `None` when
    /// the new document's id cannot be read back.
    pub(crate) fn sheet_snapshot(
        &self,
        engine: &signex_engine::Engine,
        new_document: bool,
        encoded: &[u8],
        refs_only: Option<&RefsOnlySave>,
    ) -> Option<SheetSnapshot> {
        let bodies = if new_document {
            let id = signex_types::format::document_id_in_header("snxsch", encoded)?;
            Bodies::Copy(id.as_uuid())
        } else {
            let project = |save: &RefsOnlySave| {
                let project = self.document_state.project_by_id(save.project)?;
                Some(Bodies::Project {
                    table: project.data.lib_symbols.clone(),
                    pointer: save.pointer.clone(),
                })
            };
            refs_only.and_then(project).unwrap_or(Bodies::AsHeld)
        };
        let mut sheet = engine.document().clone();
        let measure = crate::schematic_runtime::text_width::live_extent_measure();
        sheet.text_extents = sheet.text_extents.refreshed(&sheet, measure);
        Some(SheetSnapshot { sheet, bodies })
    }
}
