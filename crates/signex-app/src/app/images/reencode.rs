//! A copy sent to a free name (#3275): the sheet a save writes names the
//! path the picture landed at, never the taken one. The save encodes its
//! bytes before its copies run, so the copies note which were renamed, and
//! the write, which runs after them on its own blocking thread, encodes the
//! sheet again with its images following and writes those bytes. The open
//! sheet follows in `update` as before (`copy::images_follow_copy`).

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use signex_i18n::{ids, t};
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

/// One copy sent to a free name: the path it was to take, its content and
/// the path it landed at.
struct Renamed {
    from: String,
    hash: String,
    to: String,
}

/// The copies a save renamed: noted by the copies, read by the write that
/// runs after them.
#[derive(Clone, Default)]
pub(crate) struct Reencoded(Arc<Mutex<Vec<Renamed>>>);

impl Reencoded {
    /// Note the copies of `results` sent to a free name.
    pub(crate) fn note(&self, results: &[(PendingImageCopy, CopyResult)]) {
        let renamed = results.iter().filter_map(|(copy, result)| match result {
            Ok(CopyLanded::Renamed(to)) => Some(Renamed {
                from: copy.file.clone(),
                hash: copy.hash.clone(),
                to: to.clone(),
            }),
            _ => None,
        });
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.extend(renamed);
    }

    /// The renamed copies, once.
    fn take(&self) -> Vec<Renamed> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What a save with copies hands its write: the copies it renamed, and the
/// sheet to encode again, or the worded reason the write is refused should
/// one be renamed while there is no sheet to encode (#3275).
pub(crate) struct Reencode {
    sheet: Result<SheetSnapshot, String>,
    renamed: Reencoded,
}

impl Reencode {
    /// Where the copies note the ones they renamed.
    pub(crate) fn renamed(&self) -> Reencoded {
        self.renamed.clone()
    }
}

/// A sheet write that encodes its sheet again when its save's copies
/// renamed one.
pub(crate) struct ReencodedWrite {
    job: DocumentSaveJob,
    reencode: Option<Reencode>,
}

impl ReencodedWrite {
    pub(crate) fn new(job: DocumentSaveJob, reencode: Option<Reencode>) -> Self {
        Self { job, reencode }
    }

    /// The save's place in its document's save order.
    pub(crate) fn sequence(&self) -> u64 {
        self.job.sequence()
    }

    /// The bytes the save was handed, before any encode again.
    pub(crate) fn bytes(&self) -> SharedBytes {
        self.job.bytes()
    }

    /// Write, blocking: run it off the UI thread, after the copies. Returns
    /// the outcome and the bytes written. When a copy was renamed and the
    /// sheet cannot be encoded again, nothing is written, so the file never
    /// names the taken path; the sheet stays unsaved.
    pub(crate) fn run(self) -> (Result<SaveOutcome, String>, SharedBytes) {
        match self.prepared() {
            Ok(job) => {
                let bytes = job.bytes();
                (job.run(), bytes)
            }
            Err((reason, bytes)) => (Err(reason), bytes),
        }
    }

    /// The job with the bytes it is to write, after the copies, blocking:
    /// encoded again when one was renamed. When that fails, why, with the
    /// bytes the save was handed.
    pub(crate) fn prepared(self) -> Result<DocumentSaveJob, (String, SharedBytes)> {
        let Some(Reencode { sheet, renamed }) = self.reencode else {
            return Ok(self.job);
        };
        let renamed = renamed.take();
        if renamed.is_empty() {
            return Ok(self.job);
        }
        match sheet.and_then(|snapshot| snapshot.encode_following(&renamed)) {
            Ok(encoded) => Ok(self.job.with_bytes(encoded)),
            Err(reason) => Err((reason, self.job.bytes())),
        }
    }
}

impl SheetSnapshot {
    /// The sheet's bytes with the images naming each `renamed` copy's path
    /// and content pointing where it landed.
    fn encode_following(mut self, renamed: &[Renamed]) -> Result<Vec<u8>, String> {
        for copy in renamed {
            follow_in_place(&mut self.sheet, &copy.from, &copy.hash, &copy.to);
        }
        self.encode()
    }

    /// The sheet's bytes, as the save encoded them. The widths were measured
    /// when the snapshot was taken, so the encode keeps them as recorded.
    fn encode(self) -> Result<Vec<u8>, String> {
        let engine = signex_engine::Engine::new(self.sheet)
            .map(crate::app::engine_ids::with_app_ids)
            .map_err(|e| e.to_string())?;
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
    /// What the write of a save of `engine` to `target` that has copies
    /// needs to name a renamed one ([`Self::sheet_snapshot`]); when the
    /// sheet cannot be prepared, the worded reason its write is refused
    /// should a copy be renamed.
    pub(crate) fn reencode_for(
        &self,
        engine: &signex_engine::Engine,
        new_document: bool,
        encoded: &[u8],
        refs_only: Option<&RefsOnlySave>,
        target: &Path,
    ) -> Reencode {
        reencode_for(self, engine, new_document, encoded, refs_only, target)
    }

    /// The sheet `engine` holds as a save that wrote `encoded` encodes it:
    /// a Save As to a new document (`new_document`) under the id `encoded`
    /// carries, a plain save with its bodies stored as
    /// `encode_sheet_for_save` stores them under `refs_only`. `None` when
    /// the new document's id cannot be read back.
    fn sheet_snapshot(
        &self,
        engine: &signex_engine::Engine,
        new_document: bool,
        encoded: &[u8],
        refs_only: Option<&RefsOnlySave>,
    ) -> Option<SheetSnapshot> {
        sheet_snapshot(self, engine, new_document, encoded, refs_only)
    }
}

fn reencode_for(
    app: &Signex,
    engine: &signex_engine::Engine,
    new_document: bool,
    encoded: &[u8],
    refs_only: Option<&RefsOnlySave>,
    target: &Path,
) -> Reencode {
    let sheet = app
        .sheet_snapshot(engine, new_document, encoded, refs_only)
        .ok_or_else(|| {
            let name = target.file_name().map_or_else(
                || target.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let i18n = &app.ui_state.i18n;
            t!(i18n, ids::IMAGES_SHEET_NOT_REENCODED, "sheet" => name).into_string()
        });
    Reencode {
        sheet,
        renamed: Reencoded::default(),
    }
}

fn sheet_snapshot(
    app: &Signex,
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
            let project = app.document_state.project_by_id(save.project)?;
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
