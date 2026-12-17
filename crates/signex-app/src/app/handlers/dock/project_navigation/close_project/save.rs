//! Saving the dirty files a project close or app quit holds, one path and its case spellings at a time.

use super::*;

impl Signex {
    /// Attempt to save a single dirty path during a Save-All flow
    /// (project close or app exit), routing by the kind of document the
    /// path backs:
    ///
    /// * a live schematic **engine** → `engine.save()`;
    /// * an open **symbol/footprint primitive editor** → `save_primitive_tab_at`.
    ///
    /// A project's own `.snxprj` is not saved here: it writes off the UI
    /// thread through `begin_project_save`.
    ///
    /// Both Save-All loops previously handled *only* engines, so a dirty
    /// `.snxsym`/`.snxfpt` draft (e.g. a freshly-added symbol library
    /// like `SymbolLibrary5.snxsym`) or a dirty `.snxprj` always fell
    /// through to the failure list and blocked the close with a bogus
    /// "Could not save …" — the file was never actually attempted (#104).
    ///
    /// On success the path's dirty markers are cleared: the primitive
    /// and project savers clear their own; the engine leg clears them
    /// here. Returns the failure reason so the caller can tell the user
    /// WHY a file couldn't be saved instead of only naming it.
    #[cfg(test)]
    pub(crate) fn try_save_dirty_path(&mut self, path: &std::path::Path) -> anyhow::Result<()> {
        self.try_save_dirty_path_with(path)
    }

    /// The project whose directory holds `path`; the deepest one when
    /// directories nest (the inner volume is the one the file lives on). An
    /// empty dir would claim every path, so it is skipped.
    pub(crate) fn project_owning(&self, path: &std::path::Path) -> Option<&LoadedProject> {
        project_owning(self, path)
    }

    /// The volume rule of the project that owns `path`. A loose document has
    /// no probe, so it keys by the host default.
    pub(crate) fn fold_for_path(&self, path: &std::path::Path) -> CaseFold {
        fold_for_path(self, path)
    }

    /// The blocking save, for the tests that drive one write on this thread.
    /// The app writes through [`Self::begin_save_all`] (#3734).
    #[cfg(test)]
    pub(in crate::app::handlers::dock::project_navigation) fn try_save_dirty_path_with(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<()> {
        // The maps are keyed by the exact spelling a document was opened
        // under. Whether two spellings are ONE file is the identity rule
        // open, Ctrl+S and Save All use. If one file, the second write would
        // silently replace the first's edits: refuse unless every variant is
        // an engine encoding to identical bytes; keep every marker and say so.
        let FoldAnswer { fold, decided } = self.identity_decision(path);
        let held = self.held_spellings(path, fold);
        if held.len() > 1 {
            self.ensure_variants_agree(&held)?;
        }
        let target = self.write_target(&held).clone();
        self.save_held_path(&target)?;
        if !decided {
            // The spellings may be two files: the others were not written.
            let kept = self.unsaved_spellings(&held, &target);
            self.release_saved_sheet(&target);
            return match kept {
                Some((_, message)) => Err(anyhow::Error::new(SpellingsKept(message))),
                None => Ok(()),
            };
        }
        let key = path_key_with(path, fold);
        self.document_state
            .mark_documents_clean_where(|p| path_key_with(p, fold) == key);
        for spelling in &held {
            self.release_saved_sheet(spelling);
        }
        Ok(())
    }

    /// The other spellings of a file still dirty after only `target` was
    /// written under an ASSUMED fold, with the Messages line that says so
    /// (advice first, paths last). `None` when none of them is dirty.
    pub(crate) fn unsaved_spellings(
        &self,
        held: &[std::path::PathBuf],
        target: &std::path::Path,
    ) -> Option<(Vec<std::path::PathBuf>, String)> {
        unsaved_spellings(self, held, target)
    }

    /// Ok only when every spelling is a schematic engine and all of them
    /// encode to the same bytes (so one write loses nothing). Otherwise errs
    /// with the advice first and the paths last, because Messages clips an
    /// entry; the caller logs it, so a refusal is one line.
    pub(crate) fn ensure_variants_agree(&self, held: &[std::path::PathBuf]) -> anyhow::Result<()> {
        ensure_variants_agree(self, held)
    }

    /// Every spelling an engine / editor / project is held under that matches
    /// `path` under `fold` (sorted, so the save order is deterministic), or
    /// `path` itself when nothing is held for it.
    pub(crate) fn held_spellings(
        &self,
        path: &std::path::Path,
        fold: CaseFold,
    ) -> Vec<std::path::PathBuf> {
        held_spellings(self, path, fold)
    }

    /// The save legs of [`Self::try_save_dirty_path`], for a path already
    /// spelled the way the document is held.
    #[cfg(test)]
    fn save_held_path(&mut self, path: &std::path::Path) -> anyhow::Result<()> {
        use anyhow::Context as _;
        // Reported as this file's failure; the rest of the batch still saves.
        self.refuse_during_branch_switch(path)?;
        self.refuse_while_path_op(path, "saved")?;
        self.refuse_save_while_restoring(path)?;
        // A write still running for this sheet could land after the one
        // below and put older content on disk; let it finish first.
        self.document_state.document_saves.barrier().wait();
        if self.document_state.engines.contains_key(path) {
            self.refuse_if_disk_drifted(path)?;
            // The pictures it shows that wait for their copy land first, as
            // in the async save; this save blocks already (#3249).
            self.write_image_copies_blocking(path);
        }
        if let Some(engine) = self.document_state.engines.get_mut(path) {
            let written = engine
                .save_with_extents(crate::schematic_runtime::text_width::live_extent_measure())
                .with_context(|| format!("save schematic {}", path.display()))?;
            self.record_disk_baseline(path, crate::persist::ContentHash::of(&written));
            // This save never reaches the async completion that removes
            // the recovery copy, so a write still running is stale here;
            // callers chain `autosave_sweep` to remove the copy on disk.
            self.document_state.autosave.supersede_in_flight(path);
            self.document_state.mark_document_clean(path);
            self.keep_unsaved_while_copy_owed(path);
            // Parity with the Ctrl+S schematic path (`save_active_document`):
            // auto-commit the saved sheet into the owning project's git
            // repo. Best-effort, no-op when `enable_git` is off — the
            // primitive and project legs already do the equivalent
            // internally, so the three routes stay uniform.
            let label = crate::app::state::sheet_refs::file_label(path);
            self.commit_save_to_project_git(path, &format!("Save {label}"));
            return Ok(());
        }
        if self.document_state.symbol_editors.contains_key(path)
            || self.document_state.footprint_editors.contains_key(path)
        {
            return self.save_primitive_tab_blocking(path);
        }
        if self.notebook_at_path(path).is_some() {
            return self.save_notebook_blocking(path);
        }
        if self.generated_report_at(path).is_some() {
            return self.save_generated_report_blocking(path);
        }
        anyhow::bail!("no open editor or engine backs this file — it can't be saved automatically")
    }
}

fn project_owning<'app>(app: &'app Signex, path: &std::path::Path) -> Option<&'app LoadedProject> {
    app.document_state.project_owning(path)
}

fn fold_for_path(app: &Signex, path: &std::path::Path) -> CaseFold {
    app.document_state.fold_for_path(path)
}

fn unsaved_spellings(
    app: &Signex,
    held: &[std::path::PathBuf],
    target: &std::path::Path,
) -> Option<(Vec<std::path::PathBuf>, String)> {
    let kept: Vec<_> = held
        .iter()
        .filter(|p| p.as_path() != target && app.document_state.is_document_dirty(p))
        .cloned()
        .collect();
    if kept.is_empty() {
        return None;
    }
    let names = kept
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" and ");
    let count = kept.len();
    let noun = if count == 1 { "spelling" } else { "spellings" };
    let message = format!(
        "Save each spelling separately, folder case rule unknown, {count} {noun} kept unsaved: {names}"
    );
    Some((kept, message))
}

fn ensure_variants_agree(app: &Signex, held: &[std::path::PathBuf]) -> anyhow::Result<()> {
    let encode = |p: &std::path::PathBuf| -> Option<String> {
        let engine = app.document_state.engines.get(p)?;
        signex_types::format::SnxSchematic::new(engine.document().clone())
            .write_string()
            .ok()
    };
    let first = encode(&held[0]);
    if first.is_some() && held[1..].iter().all(|p| encode(p) == first) {
        return Ok(());
    }
    let names = held
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" and ");
    anyhow::bail!(
        "Nothing was saved, no edits overwritten: one file is open under different \
             spellings with different contents, close one and retry: {names}"
    )
}

fn held_spellings(app: &Signex, path: &std::path::Path, fold: CaseFold) -> Vec<std::path::PathBuf> {
    let key = path_key_with(path, fold);
    let doc = &app.document_state;
    let mut held: Vec<std::path::PathBuf> = doc
        .engines
        .keys()
        .chain(doc.symbol_editors.keys())
        .chain(doc.footprint_editors.keys())
        .chain(doc.projects.iter().map(|p| &p.path))
        .filter(|held| path_key_with(held, fold) == key)
        .cloned()
        .collect();
    held.sort();
    held.dedup();
    if held.is_empty() {
        held.push(path.to_path_buf());
    }
    held
}
