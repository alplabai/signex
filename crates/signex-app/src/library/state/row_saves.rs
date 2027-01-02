//! A save and a reload of one component row: may the save start, what it
//! writes, and what the row holds unsaved once the answer is in. Typed text
//! is the interface's and arrives as an argument. The operations over every
//! open row are in `app/state/row_saves.rs`.

use anyhow::Context as _;
use chrono::{DateTime, Utc};
use signex_library::{ComponentRow, PdfAsset, SimModel};

use super::RowDraft;

/// Whether a save of a row may start now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowSaveStart {
    /// It may. `has_staged_pdfs`: the PDFs the row pins are stored first.
    Ready { has_staged_pdfs: bool },
    /// A primitive bind of the row is still being written.
    AwaitsBind,
    /// A save of the row is still running.
    Saving,
}

/// What a save of a row writes.
pub(crate) struct RowContent {
    /// The copy to write (hashed, stamped).
    pub(crate) row: ComponentRow,
    /// Library-relative paths of the pinned PDFs committed with the row.
    pub(crate) needed: Vec<String>,
    /// Hashes of the staged PDFs the row pins.
    pub(crate) saved_hashes: Vec<String>,
    /// The edited SPICE model the row points at.
    pub(crate) sim: Option<SimModel>,
}

/// A row read again for an open copy of it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowReread {
    /// The copy takes only what a cascade changed, and keeps its edits (#1840).
    pub(crate) rebase: bool,
    /// The copy was clean when the read was planned and must still be.
    pub(crate) require_clean: bool,
    /// [`RowDraft::edit_epoch`] when the read was planned.
    pub(crate) epoch_at_plan: u64,
}

/// What the row read again does to the open copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RereadEffect {
    Replace,
    Rebase,
    /// Nothing: the write that runs settles the edited copy itself.
    LeaveToWrite,
    /// Nothing: the copy was edited after the read was planned.
    KeepEdits,
    /// Nothing: the copy is being written.
    BeingWritten,
}

/// Paths, relative to the library root, of `assets` as git names them.
pub(crate) fn asset_rel_paths(assets: &[PdfAsset]) -> Vec<String> {
    assets
        .iter()
        .filter_map(|a| signex_library::datasheet_asset_rel_path(&a.hash))
        .collect()
}

impl RowDraft {
    /// Whether a save or a primitive bind of this row still runs.
    pub(crate) fn is_being_written(&self) -> bool {
        self.saving_row.is_some() || self.binding_primitive
    }

    pub(crate) fn save_start(&self) -> RowSaveStart {
        if self.binding_primitive {
            RowSaveStart::AwaitsBind
        } else if self.saving_row.is_some() {
            RowSaveStart::Saving
        } else {
            RowSaveStart::Ready {
                has_staged_pdfs: !self.staged_assets_in_use().is_empty(),
            }
        }
    }

    /// The save `generation` of the row as it is now runs, for the Save All
    /// `batch` if one waits on it.
    pub(crate) fn start_save(&mut self, generation: u64, batch: Option<u64>) {
        self.begin_save();
        self.saving_generation = generation;
        self.saving_batch = batch;
    }

    /// Whether the save `generation` is the one running. The answer to an
    /// older one (the editor was closed and reopened meanwhile) must not
    /// settle this row.
    pub(crate) fn is_saving_as(&self, generation: u64) -> bool {
        self.saving_row.is_some() && self.saving_generation == generation
    }

    /// A Save All's write of this row stopped without an answer: the row is
    /// no longer saving. `stored_as` is the save whose PDFs were being stored
    /// then, if one was; a newer save of the row runs on.
    pub(crate) fn save_stopped(&mut self, stored_as: Option<u64>) {
        let is_stopped = match stored_as {
            Some(generation) => self.is_saving_as(generation),
            None => self.saving_row.is_some(),
        };
        if is_stopped {
            self.abort_save();
            self.saving_batch = None;
        }
    }

    /// What the save writes at `now`: the copy taken when Save was pressed,
    /// else the row as it is. Refused while a PDF it pins is not among
    /// `written_assets`, the ones stored beside the library.
    pub(crate) fn save_content(
        &self,
        written_assets: &[String],
        now: DateTime<Utc>,
    ) -> anyhow::Result<RowContent> {
        let mut row = self.saving_row.clone().unwrap_or_else(|| self.row.clone());
        let pinned = self.staged_assets_pinned_by(&row);
        let needed = asset_rel_paths(&pinned);
        if let Some(missing) = needed.iter().find(|rel| !written_assets.contains(rel)) {
            anyhow::bail!("a datasheet PDF ({missing}) is not stored yet; save again");
        }
        let sim = self.unsaved_model_of(&row);
        // A document added and never filled in is not saved (#1231).
        row.drop_empty_documents();
        row.updated = now;
        // A stale hash would be written alongside the new content, so a
        // hash failure fails the save instead of being warned past.
        row.refresh_content_hash()
            .context("refresh row content hash")?;
        Ok(RowContent {
            row,
            needed,
            saved_hashes: pinned.into_iter().map(|asset| asset.hash).collect(),
            sim,
        })
    }

    /// The edited model `row` points at, owed to the library. `None` when
    /// there is no model, it was not edited, or the row points at another one.
    fn unsaved_model_of(&self, row: &ComponentRow) -> Option<SimModel> {
        let sim = self.sim.as_ref().filter(|_| self.has_unsaved_sim)?;
        row.sim_ref
            .is_some_and(|r| r.uuid == sim.uuid)
            .then(|| sim.clone())
    }

    /// The library stored `row`, with the PDFs `saved_hashes` and the model
    /// `saved_sim`. `true` when the row was edited since the save started:
    /// those edits stay unsaved.
    pub(crate) fn save_landed(
        &mut self,
        row: ComponentRow,
        saved_hashes: &[String],
        saved_sim: Option<&SimModel>,
    ) -> bool {
        let snapshot = self.saving_row.take();
        let edited_since_save = snapshot.is_some_and(|saved| saved != self.row);
        self.stale_base = false;
        if edited_since_save {
            // The saved copy is stored; what was typed since is not.
            // Only the new base revision is taken over, and the pins and
            // version a cascade moved the saved copy to (#1840).
            self.rebase_onto_cascade(&row);
            // Whatever the history says, the row differs from the copy
            // stored: no undo may read it clean.
            if !self.history.is_dirty() {
                self.history.forget();
            }
            self.dirty = true;
            self.settle_saved_model(saved_sim, &row);
        } else {
            // The pins the write set (the SPICE model version) reach every
            // history state, so an undo cannot bring back an older pin.
            self.history.rebase_onto_cascade(&row);
            self.settle_saved_model(saved_sim, &row);
            self.row = row;
            // Clean at the saved position; a position forgotten meanwhile
            // (an edit the history cannot reproduce) stays dirty.
            self.sync_dirty();
            self.dirty |= self.has_unsaved_sim;
        }
        // Written and committed: those staged copies are spent (a PDF
        // picked since stays staged).
        self.staged_datasheets
            .retain(|hash, _| !saved_hashes.contains(hash));
        edited_since_save
    }

    /// Settle the model after its row was written: still owed only when it was
    /// edited again since the save started, and its version follows the one the
    /// row now pins.
    fn settle_saved_model(&mut self, saved: Option<&SimModel>, row: &ComponentRow) {
        let owed = self.unsaved_model_of(&self.row).is_some();
        self.has_unsaved_sim = owed && saved != self.sim.as_ref();
        let pinned = |sim: &SimModel| row.sim_ref.is_some_and(|r| r.uuid == sim.uuid);
        // What the library now stores is the base the next write is checked
        // against.
        if let Some(saved) = saved.filter(|sim| pinned(sim)) {
            let mut base = saved.clone();
            base.version.clone_from(&row.sim_version);
            self.sim_base = Some(base);
        }
        if let Some(sim) = self.sim.as_mut()
            && pinned(sim)
            && !row.sim_version.is_empty()
        {
            sim.version.clone_from(&row.sim_version);
        }
    }

    /// What a row read again, as `read` says, does to this copy.
    pub(crate) fn reread_effect(&self, read: RowReread, has_typed_text: bool) -> RereadEffect {
        // A typed name or pin override bumps the epoch without counting as
        // unsaved, so a cascade reload rebases then too rather than drop.
        let unsaved = self.has_unsaved_work(has_typed_text);
        let edited_since_plan = self.edit_epoch != read.epoch_at_plan;
        let is_written = self.is_being_written();
        if read.rebase && (unsaved || edited_since_plan) {
            if is_written {
                RereadEffect::LeaveToWrite
            } else {
                RereadEffect::Rebase
            }
        } else if edited_since_plan || (read.require_clean && unsaved) {
            RereadEffect::KeepEdits
        } else if is_written {
            RereadEffect::BeingWritten
        } else {
            RereadEffect::Replace
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_library::{PrimitiveRef, SimKind};
    use uuid::Uuid;

    use super::*;
    use crate::library::component_preview::test_row;

    fn draft() -> RowDraft {
        RowDraft::from_row(test_row())
    }

    #[test]
    fn a_bind_is_named_before_a_running_save() {
        let mut row = draft();
        let has_staged_pdfs = false;
        assert_eq!(row.save_start(), RowSaveStart::Ready { has_staged_pdfs });
        row.start_save(7, None);
        assert_eq!(row.save_start(), RowSaveStart::Saving);
        assert!(row.is_saving_as(7) && !row.is_saving_as(6));
        row.binding_primitive = true;
        assert_eq!(row.save_start(), RowSaveStart::AwaitsBind);
    }

    #[test]
    fn a_stopped_write_ends_only_the_save_it_belongs_to() {
        for (stored_as, is_running) in [(None, false), (Some(7), false), (Some(6), true)] {
            let mut row = draft();
            row.start_save(7, Some(41));
            row.save_stopped(stored_as);
            assert_eq!(row.saving_row.is_some(), is_running, "{stored_as:?}");
            assert_eq!(row.saving_batch.is_some(), is_running, "{stored_as:?}");
            // The position it named never reached the disk.
            assert_eq!(row.history.is_dirty(), !is_running, "{stored_as:?}");
        }
        let mut idle = draft();
        idle.save_stopped(None);
        assert!(
            !idle.history.is_dirty(),
            "nothing ran, nothing is forgotten"
        );
    }

    #[test]
    fn a_save_writes_the_copy_taken_when_it_started() {
        let mut row = draft();
        row.row.description = "pressed".to_string();
        row.start_save(7, None);
        row.row.description = "typed since".to_string();
        let now = Utc::now();
        let written = row.save_content(&[], now).expect("nothing is missing");
        assert_eq!(written.row.description, "pressed");
        assert_eq!(written.row.updated, now);
        assert!(written.needed.is_empty() && written.sim.is_none());
    }

    #[test]
    fn a_landed_save_settles_the_model_and_the_pdfs_it_wrote() {
        for is_model_edited_since in [false, true] {
            let mut row = draft();
            let model = SimModel::empty("M", SimKind::Spice3);
            row.row.sim_ref = Some(PrimitiveRef::new(Uuid::now_v7(), model.uuid));
            row.sim = Some(model.clone());
            row.has_unsaved_sim = true;
            for hash in ["written", "picked since"].map(str::to_string) {
                let bytes = Vec::<u8>::new().into();
                let asset = PdfAsset { hash, bytes };
                row.staged_datasheets.insert(asset.hash.clone(), asset);
            }
            row.start_save(7, None);
            if is_model_edited_since && let Some(sim) = row.sim.as_mut() {
                sim.body.push('x');
            }
            let mut stored = row.row.clone();
            stored.sim_version = "0.0.2".to_string();

            row.save_landed(stored, &["written".to_string()], Some(&model));

            assert_eq!(row.has_unsaved_sim, is_model_edited_since);
            assert_eq!(row.dirty, is_model_edited_since);
            let version = |sim: &Option<SimModel>| sim.as_ref().map(|sim| sim.version.clone());
            assert_eq!(version(&row.sim).as_deref(), Some("0.0.2"));
            assert_eq!(version(&row.sim_base).as_deref(), Some("0.0.2"));
            let staged: Vec<_> = row.staged_datasheets.keys().collect();
            assert_eq!(staged, ["picked since"]);
        }
    }

    #[test]
    fn a_row_read_again_replaces_only_a_copy_with_nothing_to_lose() {
        use RereadEffect::{BeingWritten, KeepEdits, LeaveToWrite, Rebase, Replace};
        // Asked for, asked for a clean copy, after a cascade.
        let reads = [(false, false), (false, true), (true, false)];
        let cases = [
            // unsaved, edited since, being written, the effect on each read
            (false, false, false, [Replace, Replace, Replace]),
            (true, false, false, [Replace, KeepEdits, Rebase]),
            (false, true, false, [KeepEdits, KeepEdits, Rebase]),
            (false, false, true, [BeingWritten; 3]),
            (true, false, true, [BeingWritten, KeepEdits, LeaveToWrite]),
            (true, true, true, [KeepEdits, KeepEdits, LeaveToWrite]),
        ];
        for (unsaved, edited_since, is_written, effects) in cases {
            let mut row = draft();
            row.dirty = unsaved;
            row.binding_primitive = is_written;
            let epoch_at_plan = row.edit_epoch;
            row.edit_epoch += u64::from(edited_since);
            for ((rebase, require_clean), effect) in reads.into_iter().zip(effects) {
                let read = RowReread {
                    rebase,
                    require_clean,
                    epoch_at_plan,
                };
                assert_eq!(row.reread_effect(read, false), effect, "{read:?}");
            }
        }
    }
}
