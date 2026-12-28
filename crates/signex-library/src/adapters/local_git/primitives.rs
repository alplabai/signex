//! Primitive read/write + git-commit inherent methods on `LocalGitAdapter`.

use super::helpers::*;
use super::tree_path::is_safe_to_write;
use super::walk_error::{WalkErrorAction, walk_error_action};
use super::*;
use crate::git_identity::identity_for_repo;
use crate::io_ports::{LocalSkipStamp, SkipStamp};

impl LocalGitAdapter {
    /// Refuse before a write when the commit that must follow cannot be made.
    /// A library without `.git/` never commits, so it never needs an identity.
    /// Called first in every write-then-commit path so a refusal changes
    /// nothing on disk or in memory.
    fn ensure_commit_identity(&self) -> Result<(), LibraryError> {
        if !self.root_dir.join(".git").exists() {
            return Ok(());
        }
        let repo = git2::Repository::open(&self.root_dir)
            .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        identity_for_repo(&repo).map(|_| ())
    }

    fn primitive_dir(&self, kind: PrimitiveKind) -> PathBuf {
        self.root_dir.join(primitive_subdir(kind))
    }

    pub(super) fn primitive_path(&self, kind: PrimitiveKind, uuid: Uuid) -> PathBuf {
        self.primitive_dir(kind)
            .join(format!("{uuid}.{}", primitive_ext(kind)))
    }

    /// Bytes of the primitive file at `<root>/<subdir>/<uuid>.<ext>`.
    pub(super) fn read_primitive_bytes(
        &self,
        kind: PrimitiveKind,
        uuid: Uuid,
    ) -> Result<Vec<u8>, LibraryError> {
        let path = self.primitive_path(kind, uuid);
        if !path.exists() {
            return Err(LibraryError::NotFound(format!(
                "{} {uuid}",
                primitive_kind_str(kind)
            )));
        }
        Ok(fs::read(&path)?)
    }

    /// Read the first model of the `.snxsim` TOML envelope (v0.18.5).
    pub(super) fn read_sim(&self, uuid: Uuid) -> Result<SimModel, LibraryError> {
        let bytes = self.read_primitive_bytes(PrimitiveKind::Sim, uuid)?;
        SimFile::from_bytes(&bytes)
            .map_err(|e| LibraryError::Backend(format!("read .snxsim: {e}")))?
            .models
            .into_iter()
            .next()
            .ok_or_else(|| LibraryError::Backend("empty SimFile".into()))
    }

    /// Persist `fp` into `<root>/footprints/<uuid>.snxfpt`, merging into the
    /// existing envelope (HI-7) so sibling footprints survive, then commit.
    pub(super) fn write_footprint(
        &self,
        fp: &Footprint,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        let (rel_path, abs_path) =
            self.prepare_primitive_write(PrimitiveKind::Footprint, fp.uuid)?;
        // The container is read, merged and rewritten: another Signex
        // process doing the same would drop this edit (#893, see
        // `write_lock`). The cascade that follows takes the lock itself.
        let _write_lock = self.lock_for_write()?;
        let mut file = match fs::read(&abs_path) {
            Ok(existing) => {
                crate::primitive::FootprintFile::from_bytes(&existing).map_err(|e| {
                    LibraryError::Backend(format!("re-read {}: {e}", abs_path.display()))
                })?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                crate::primitive::FootprintFile::from_footprint(fp.clone())
            }
            Err(e) => return Err(LibraryError::from(e)),
        };
        // Replace by uuid; preserve siblings.
        if let Some(slot) = file.footprints.iter_mut().find(|f| f.uuid == fp.uuid) {
            *slot = fp.clone();
        } else {
            file.footprints.push(fp.clone());
        }
        file.updated = chrono::Utc::now();
        file.embed_models_from_step_dir(&self.step_dir());
        let bytes = file
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("emit .snxfpt: {e}")))?
            .into_bytes();
        self.persist_primitive(
            PrimitiveKind::Footprint,
            fp.uuid,
            &rel_path,
            &abs_path,
            &bytes,
            message,
        )
    }

    /// Persist `model` into `<root>/sims/<uuid>.snxsim`, merging into the
    /// existing envelope (HI-7) so a multi-model file is not clobbered.
    pub(super) fn write_sim(
        &self,
        model: &SimModel,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        let (rel_path, abs_path) = self.prepare_primitive_write(PrimitiveKind::Sim, model.uuid)?;
        // The container is read, merged and rewritten: another Signex
        // process doing the same would drop this edit (#893, see
        // `write_lock`). The cascade that follows takes the lock itself.
        let _write_lock = self.lock_for_write()?;
        let mut file = match fs::read(&abs_path) {
            Ok(existing) => SimFile::from_bytes(&existing)
                .map_err(|e| LibraryError::Backend(format!("re-read .snxsim: {e}")))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                SimFile::from_model(model.clone())
            }
            Err(e) => return Err(LibraryError::from(e)),
        };
        if let Some(slot) = file.models.iter_mut().find(|m| m.uuid == model.uuid) {
            *slot = model.clone();
        } else {
            file.models.push(model.clone());
        }
        file.updated = chrono::Utc::now();
        let bytes = file
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("emit .snxsim: {e}")))?
            .into_bytes();
        self.persist_primitive(
            PrimitiveKind::Sim,
            model.uuid,
            &rel_path,
            &abs_path,
            &bytes,
            message,
        )
    }

    /// Refuse a write into a library whose folder is gone (moved or deleted
    /// outside the app) instead of re-creating it (#1828).
    fn require_root_dir(&self) -> Result<(), LibraryError> {
        if self.root_dir.is_dir() {
            return Ok(());
        }
        // The caller appends no path here, so name the library folder.
        let refusal = signex_types::atomic_io::MissingParentDir {
            dir: self.root_dir.clone(),
        };
        Err(LibraryError::Backend(format!(
            "{}: {refusal}",
            self.root_dir.display()
        )))
    }

    /// Refuse before touching disk if the commit cannot be made, create the
    /// primitive directory, and return the (repo-relative, absolute) path.
    /// Symbols go through `save_symbol_in_container` instead.
    fn prepare_primitive_write(
        &self,
        kind: PrimitiveKind,
        uuid: Uuid,
    ) -> Result<(String, PathBuf), LibraryError> {
        self.ensure_commit_identity()?;
        self.require_root_dir()?;
        fs::create_dir_all(self.primitive_dir(kind))?;
        let rel_path = format!("{}/{uuid}.{}", primitive_subdir(kind), primitive_ext(kind));
        let abs_path = self.root_dir.join(&rel_path);
        Ok((rel_path, abs_path))
    }

    fn persist_primitive(
        &self,
        kind: PrimitiveKind,
        uuid: Uuid,
        rel_path: &str,
        abs_path: &Path,
        bytes: &[u8],
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        // HI-6: atomic write — primitive containers (`.snxsim`,
        // `.snxfpt`, `.snxsym`) are TOML+TSV envelopes; a half-written
        // file destroys all primitives in the container, so we cannot
        // afford the in-place truncate that `fs::write` does on
        // existing destinations.
        crate::adapter::ensure_inside_library(&self.root_dir, abs_path)?;
        signex_types::atomic_io::atomic_write_existing_dir(abs_path, bytes)?;
        let fallback = format!("save {} {uuid}", primitive_kind_str(kind));
        // The file is saved: a failed commit is an outcome, not an error.
        Ok(self.commit_path(rel_path, message, &fallback))
    }

    /// `abs_path` relative to the library's folder, for the write `asked`
    /// names. Refused outside the folder and where [`is_safe_to_write`] says
    /// no.
    pub(super) fn writable_rel_path<'p>(
        &self,
        asked: &str,
        abs_path: &'p Path,
    ) -> Result<&'p Path, LibraryError> {
        let rel = abs_path.strip_prefix(&self.root_dir).map_err(|_| {
            LibraryError::Backend(format!(
                "{asked}: {} is not under {}",
                abs_path.display(),
                self.root_dir.display(),
            ))
        })?;
        if is_safe_to_write(&self.root_dir, rel) {
            return Ok(rel);
        }
        Err(LibraryError::Backend(format!(
            "{asked}: {} is not a plain path in the library's folder, or one of its folders is a link",
            abs_path.display()
        )))
    }

    /// Stage `rel_path` and create a new commit, unless the staged tree
    /// matches HEAD's (an unchanged save). Used by primitive saves
    /// (`*.snx*` files) and table writes (the `.snxlib` itself). When
    /// the parent directory has no `.git/`, this is a no-op — the file
    /// has already been written to disk by the caller, and the user
    /// opted out of version control at create time. They can opt in
    /// later via the (forthcoming) Enable Version Control flow.
    ///
    /// Callers have written the file already, so a failed commit is the
    /// returned [`CommitOutcome::NotCommitted`], not an error (#858).
    pub(super) fn commit_path(
        &self,
        rel_path: &str,
        message: &str,
        fallback_message: &str,
    ) -> CommitOutcome {
        self.commit_change(None, rel_path, message, fallback_message)
    }

    /// Like [`commit_path`](Self::commit_path), but also drops
    /// `removed_rel_path` from the index, so a file moved to `rel_path` is
    /// recorded as a rename rather than left tracked at its old name.
    pub(super) fn commit_change(
        &self,
        removed_rel_path: Option<&str>,
        rel_path: &str,
        message: &str,
        fallback_message: &str,
    ) -> CommitOutcome {
        self.commit_change_with(removed_rel_path, rel_path, &[], message, fallback_message)
    }

    /// Refuse an asset path that is not a pinned-datasheet file already
    /// written beside this library: only `assets/datasheets/<hash>.pdf`
    /// is ever committed with a row, whatever the caller passes.
    pub(super) fn check_datasheet_assets(&self, rels: &[String]) -> Result<(), LibraryError> {
        for rel in rels {
            let hash = rel
                .strip_prefix(crate::datasheet_asset::DATASHEET_ASSET_DIR)
                .and_then(|r| r.strip_prefix('/'))
                .and_then(|r| r.strip_suffix(".pdf"));
            let named = hash.and_then(crate::datasheet_asset::datasheet_asset_rel_path);
            if named.as_deref() != Some(rel.as_str()) {
                return Err(LibraryError::Backend(format!(
                    "{rel} is not a pinned datasheet path"
                )));
            }
            if !self.root_dir.join(rel).is_file() {
                return Err(LibraryError::Backend(format!(
                    "pinned datasheet {rel} is not on disk"
                )));
            }
        }
        Ok(())
    }

    // ── Table helpers ──────────────────────────────────────────────────────

    pub(super) fn snxlib_rel_path(&self) -> Result<String, LibraryError> {
        file_name_str(&self.file_path)
    }

    /// Mutate the in-memory `library_file`, persist it, and commit the
    /// `.snxlib` with the supplied message.
    pub(super) fn mutate_library_file<F>(
        &self,
        f: F,
        message: &str,
        fallback: &str,
    ) -> Result<(), LibraryError>
    where
        F: FnOnce(&mut LibraryFile) -> Result<(), LibraryError>,
    {
        self.mutate_library_file_if_changed(
            |lf| {
                f(lf)?;
                Ok(true)
            },
            message,
            fallback,
        )
    }

    /// Like [`Self::mutate_library_file`], but the closure reports whether it
    /// changed anything. `Ok(false)` skips both the write and the commit so a
    /// no-op never lands an empty commit in the library's history.
    pub(super) fn mutate_library_file_if_changed<F>(
        &self,
        f: F,
        message: &str,
        fallback: &str,
    ) -> Result<(), LibraryError>
    where
        F: FnOnce(&mut LibraryFile) -> Result<bool, LibraryError>,
    {
        self.mutate_library_file_with_assets(f, &[], message, fallback)
    }

    /// [`Self::mutate_library_file_if_changed`] whose commit also takes the
    /// working-tree files `asset_rel_paths` (already written).
    pub(super) fn mutate_library_file_with_assets<F>(
        &self,
        f: F,
        asset_rel_paths: &[String],
        message: &str,
        fallback: &str,
    ) -> Result<(), LibraryError>
    where
        F: FnOnce(&mut LibraryFile) -> Result<bool, LibraryError>,
    {
        self.mutate_library_file_deferred(f, asset_rel_paths, &|| message.to_string(), fallback)
    }

    /// [`Self::mutate_library_file_with_assets`] whose commit message is
    /// built after the edit ran, so it can say what the edit did.
    pub(super) fn mutate_library_file_deferred<F>(
        &self,
        f: F,
        asset_rel_paths: &[String],
        message: &dyn Fn() -> String,
        fallback: &str,
    ) -> Result<(), LibraryError>
    where
        F: FnOnce(&mut LibraryFile) -> Result<bool, LibraryError>,
    {
        self.save_edit(
            |lf, _| {
                if !f(lf)? {
                    return Ok(None);
                }
                // Cached prices follow their rows: a deleted row, or a SKU
                // edited away, takes its prices with it in this same save.
                super::helpers::prune_stale_pricing(lf);
                // Rebased, so what this save removed is gone from the text
                // later saves start from.
                let text = lf.write_and_rebase()?;
                // Lines of rows this edit replaced or removed go now, not
                // at the next row write.
                self.row_lines().retain_rows(lf);
                Ok(Some(text))
            },
            asset_rel_paths,
            message,
            fallback,
        )
        .map(drop)
    }

    /// The one save protocol of the `.snxlib`: under both write locks,
    /// reload, edit a clone, write it atomically, then let memory take it
    /// and commit, with `asset_rel_paths` and every pinned PDF not yet in
    /// HEAD (#1471). `edit` changes the clone and returns its encoded text,
    /// or `None` when nothing changed (no write, no commit). Its flag says
    /// whether memory holds this adapter's own last write (see
    /// `holds_own_write`). Once the file is written the save is a success;
    /// a failed commit is the returned outcome (#858).
    pub(super) fn save_edit<F>(
        &self,
        edit: F,
        asset_rel_paths: &[String],
        message: &dyn Fn() -> String,
        fallback: &str,
    ) -> Result<CommitOutcome, LibraryError>
    where
        F: FnOnce(&mut LibraryFile, bool) -> Result<Option<String>, LibraryError>,
    {
        self.ensure_commit_identity()?;
        // Another Signex process could otherwise reload and write between
        // our reload and our write (see `write_lock`). Taken before the
        // in-process guard, and held until the write is done.
        let _write_lock = self.lock_for_write()?;
        let mut guard = self
            .library_file
            .write()
            .map_err(|_| LibraryError::Backend("library_file write lock poisoned".into()))?;
        // An external edit must be merged in, not overwritten by a stale
        // copy; an unreadable file refuses the edit (see `disk_sync`).
        self.reload_if_stale(&mut guard, super::disk_sync::Verify::Content)?;
        // Resolve the manifest path before any write: nothing after the
        // atomic write below may return an error.
        let rel = self.snxlib_rel_path()?;
        // #831: edit a clone. An encode or write failure discards it, so
        // memory and the `.snxlib` on disk stay exactly as they were. Rows
        // are shared, so the clone is cheap (#416).
        let mut candidate = guard.clone();
        let Some(text) = edit(&mut candidate, self.holds_own_write())? else {
            return Ok(CommitOutcome::NothingToCommit);
        };
        // Every row's pins are in `text`, so every pinned PDF that is on
        // disk and not yet in HEAD goes into this commit, whichever row the
        // edit was about (#1471). Read under the write lock.
        let asset_rel_paths = &self.pinned_assets_to_commit(&candidate, asset_rel_paths);
        // Built before the write: nothing after it may fail or panic.
        let message = message();
        // HI-6: atomic write — never half-write the manifest.
        crate::adapter::ensure_inside_library(&self.root_dir, &self.file_path)?;
        signex_types::atomic_io::atomic_write_existing_dir(&self.file_path, text.as_bytes())?;
        self.warn_plain_token_once(&candidate.manifest.mode);
        // Disk now holds the edit, so memory takes it too. Memory and disk
        // stay equal whatever happens next: a failed commit leaves both on
        // the edit (#858).
        *guard = candidate;
        // A failed stamp only costs one extra reload on the next access.
        if let Err(stamp_err) = self.note_own_write(&text) {
            tracing::warn!(
                target: "signex::library",
                path = %self.file_path.display(),
                "saved, but the disk stamp could not be recorded: {stamp_err}"
            );
        }
        Ok(self.commit_change_with(None, &rel, asset_rel_paths, &message, fallback))
    }

    /// Read the table named `table` as a snapshot of [`ComponentRow`]s,
    /// scoped to whatever the legacy [`TABLE_HEADER`] columns are.
    /// Returns an empty vec for unknown tables.
    pub(super) fn snapshot_table(&self, name: &str) -> Result<Vec<ComponentRow>, LibraryError> {
        self.refresh_for_read();
        let guard = self
            .library_file
            .read()
            .map_err(|_| LibraryError::Backend("library_file read lock poisoned".into()))?;
        self.row_reads.retain_tables(guard.tables.keys());
        let Some(table) = guard.tables.get(name) else {
            return Ok(Vec::new());
        };
        // Verify the on-disk header matches the legacy schema. Once
        // Stage 12 lifts the fixed-column constraint this guard goes
        // away, but for v0.9 we want a loud error if a hand-edited
        // .snxlib drifts the schema.
        validate_legacy_header(name, &table.columns)?;
        self.row_reads.table(name, &table.rows)
    }

    // ── Symbol container helpers (v0.9 phase 2 multi-symbol files) ────────

    pub(super) fn scan_symbol_files(&self) -> Result<Vec<(PathBuf, SymbolFile)>, LibraryError> {
        let dir = self.primitive_dir(PrimitiveKind::Symbol);
        // Only a folder that is really absent is empty; one that cannot be
        // checked or listed is a backend failure, never "not found" (#1903).
        let present = dir
            .try_exists()
            .map_err(|e| LibraryError::Backend(format!("check {}: {e}", dir.display())))?;
        let empty = |this: &Self| {
            this.record_symbol_problems(&[]);
            this.symbol_index.rebuild(&[]);
            Ok(Vec::new())
        };
        if !present {
            return empty(self);
        }
        let suffix = format!(".{SYMBOL_EXT}");
        let mut out: Vec<(PathBuf, SymbolFile)> = Vec::new();
        let mut problems: Vec<SymbolFileProblem> = Vec::new();
        for entry in walkdir::WalkDir::new(&dir)
            .min_depth(1)
            .max_depth(1)
            .into_iter()
        {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    let kind = e.io_error().map(std::io::Error::kind);
                    match walk_error_action(e.depth(), kind, e.path(), &suffix) {
                        WalkErrorAction::Fail => {
                            return Err(LibraryError::Backend(format!(
                                "list {}: {e}",
                                dir.display()
                            )));
                        }
                        WalkErrorAction::Problem => {
                            let at = e.path().map_or_else(|| dir.clone(), Path::to_path_buf);
                            problems.push(SymbolFileProblem::new(at, &e.to_string()));
                        }
                        WalkErrorAction::Skip => {}
                    }
                    continue;
                }
            };
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.ends_with(&suffix) {
                continue;
            }
            // Only regular files (or links to one) are read: a link to a
            // device or FIFO must not be read. A stat that fails is a problem,
            // not a skip, so the listing never reads as complete without it.
            match fs::metadata(path) {
                Ok(meta) if meta.is_file() => {}
                Ok(_) => continue,
                Err(e) => {
                    problems.push(SymbolFileProblem::new(path.to_path_buf(), &e.to_string()));
                    continue;
                }
            }
            // #690 — a container that cannot be read or parsed affects only
            // itself: skip it, never rewrite it, and record it so it is
            // reported (see `symbol_file_problems`).
            let parsed = fs::read(path)
                .map_err(|e| e.to_string())
                // TOML-only (alpha policy, no legacy JSON support —
                // pre-v0.18.4 libraries must be regenerated). `from_bytes`
                // decodes UTF-8 and hands off to `from_toml_str`; the
                // format-token check inside surfaces `UnsupportedFormat`
                // for any drift.
                .and_then(|bytes| SymbolFile::from_bytes(&bytes).map_err(|e| e.to_string()));
            match parsed {
                Ok(file) => out.push((path.to_path_buf(), file)),
                Err(error) => problems.push(SymbolFileProblem::new(path.to_path_buf(), &error)),
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        self.record_symbol_problems(&problems);
        self.symbol_index.rebuild(&out);
        Ok(out)
    }

    /// Containers the most recent symbol scan skipped because they could not
    /// be read or parsed. Empty when every `.snxsym` is healthy.
    pub fn symbol_file_problems(&self) -> Vec<SymbolFileProblem> {
        self.symbol_problems
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .current()
    }

    /// Update the ledger and log each newly seen problem once. The app's
    /// logger routes `tracing::warn!` into the Messages panel.
    fn record_symbol_problems(&self, found: &[SymbolFileProblem]) {
        let fresh = self
            .symbol_problems
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .observe(found);
        for p in fresh {
            tracing::warn!(
                "Skipped unreadable symbol file {} (left untouched): {}",
                p.path.display(),
                p.error
            );
        }
    }

    pub(super) fn refuse_if_skipped_file_mentions(&self, uuid: Uuid) -> Result<(), LibraryError> {
        let hyphenated = uuid.hyphenated().to_string();
        let simple = uuid.simple().to_string();
        let files: &dyn PrimitiveFiles = &DiskFiles;
        for p in self.symbol_file_problems() {
            // A file we cannot read may hold this symbol, so treat it as a match.
            let mentions = files
                .read(&p.path)
                .map(|bytes| {
                    let text = String::from_utf8_lossy(&bytes).to_lowercase();
                    text.contains(&hyphenated) || text.contains(&simple)
                })
                .unwrap_or(true);
            if mentions {
                return Err(LibraryError::Backend(format!(
                    "symbol {uuid} appears in unreadable symbol file {} ({}); \
                     not saving a second copy",
                    p.path.display(),
                    p.error
                )));
            }
        }
        Ok(())
    }

    /// Error for a symbol lookup that found nothing while some containers
    /// were skipped: the symbol may live in one of them, so "not found"
    /// would be a guess.
    pub(super) fn symbol_lookup_undetermined(&self, uuid: Uuid) -> Option<LibraryError> {
        let problems = self.symbol_file_problems();
        if problems.is_empty() {
            return None;
        }
        let names: Vec<String> = problems
            .iter()
            .map(|p| p.path.display().to_string())
            .collect();
        Some(LibraryError::Backend(format!(
            "symbol {uuid} not found; {} symbol file(s) could not be read: {}",
            problems.len(),
            names.join(", ")
        )))
    }

    pub(super) fn save_symbol_in_container(
        &self,
        sym: Symbol,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        self.ensure_commit_identity()?;
        // The container is read, merged and rewritten: another Signex
        // process doing the same would drop this edit (#893, see
        // `write_lock`). The cascade that follows takes the lock itself.
        let _write_lock = self.lock_for_write()?;
        let dir = self.primitive_dir(PrimitiveKind::Symbol);
        self.require_root_dir()?;
        fs::create_dir_all(&dir)?;

        // The path is made library-relative before the write: nothing after
        // the atomic write may return an error (#858).
        let (path, file, rel_path) = match self.locate_symbol_file(sym.uuid)? {
            Some((path, mut file)) => {
                if !file.upsert(sym.clone()) {
                    file.symbols.push(sym.clone());
                    file.updated = chrono::Utc::now();
                }
                let rel_path = self.library_rel_path(&path)?;
                (path, file, rel_path)
            }
            None => {
                // A skipped container whose text mentions this uuid may
                // already hold the symbol; writing a second copy elsewhere
                // would fork it. Refuse that one case, name the file.
                self.refuse_if_skipped_file_mentions(sym.uuid)?;
                let file = SymbolFile::from_symbol(sym.clone());
                let path = self.fresh_symbol_file_path(&dir, &file)?;
                let rel_path = self.library_rel_path(&path)?;
                (path, file, rel_path)
            }
        };
        // v0.18.4 — emit TOML envelope.
        let text = file
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("write symbol container: {e}")))?;
        // HI-6: atomic write — the symbol container is a TOML+TSV
        // envelope holding every symbol; an in-place truncate by
        // `fs::write` would destroy them all on a crash mid-save.
        crate::adapter::ensure_inside_library(&self.root_dir, &path)?;
        signex_types::atomic_io::atomic_write_existing_dir(&path, text.as_bytes())?;
        self.symbol_index.record(&file, &path);

        let fallback = format!("save symbol {} into {rel_path}", sym.uuid);
        Ok(self.commit_path(&rel_path, message, &fallback))
    }

    /// `path` as a library-relative, forward-slash path.
    fn library_rel_path(&self, path: &Path) -> Result<String, LibraryError> {
        Ok(path
            .strip_prefix(&self.root_dir)
            .map_err(|_| {
                LibraryError::Backend(format!(
                    "could not relativise {} against root",
                    path.display()
                ))
            })?
            .to_string_lossy()
            .replace('\\', "/"))
    }

    pub(super) fn locate_symbol_file(
        &self,
        uuid: Uuid,
    ) -> Result<Option<(PathBuf, SymbolFile)>, LibraryError> {
        if let Some(hit) = self.indexed_symbol_file(uuid) {
            return Ok(Some(hit));
        }
        for (path, file) in self.scan_symbol_files()? {
            if file.symbols.iter().any(|s| s.uuid == uuid) {
                return Ok(Some((path, file)));
            }
        }
        Ok(None)
    }

    fn fresh_symbol_file_path(
        &self,
        dir: &Path,
        file: &SymbolFile,
    ) -> Result<PathBuf, LibraryError> {
        let raw = if !file.display_name.is_empty() {
            file.display_name.as_str()
        } else if let Some(first) = file.symbols.first() {
            first.name.as_str()
        } else {
            "Untitled"
        };
        let slug = slugify(raw);
        let candidate = dir.join(format!("{slug}.{SYMBOL_EXT}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
        // Collision — fall back to the file uuid which is guaranteed unique.
        Ok(dir.join(format!("{}.{SYMBOL_EXT}", file.file_uuid)))
    }

    /// One [`PrimitiveSummary`] per `<uuid>.<ext>` file directly under
    /// `<root>/<subdir>`, sorted by name.
    ///
    /// Only the primitive's *name* survives, so the envelope is parsed
    /// into its concrete type and `.name` lifted straight off it. This
    /// used to be generic over `T: DeserializeOwned` with a `name_of`
    /// extractor, which forced a full `serde_json` serialise +
    /// deserialise **per file** purely to teach the compiler that
    /// `T == Footprint` / `T == SimModel` — every byte of which was
    /// discarded on the next line (#99).
    pub(super) fn list_primitive_summaries(
        &self,
        kind: PrimitiveKind,
    ) -> Result<Vec<PrimitiveSummary>, LibraryError> {
        let dir = self.primitive_dir(kind);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let suffix = format!(".{}", primitive_ext(kind));
        let mut out: Vec<PrimitiveSummary> = Vec::new();
        let files: &dyn PrimitiveFiles = &DiskFiles;
        let stamp: &dyn SkipStamp = &LocalSkipStamp;
        for entry in walkdir::WalkDir::new(&dir)
            .min_depth(1)
            .max_depth(1)
            .into_iter()
        {
            // An entry that cannot be listed is left out with a warning, once
            // per file version; a folder that cannot be listed at all, or an
            // error naming no entry, may hide any file and fails the listing.
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    let io_kind = err.io_error().map(std::io::Error::kind);
                    match (
                        walk_error_action(err.depth(), io_kind, err.path(), &suffix),
                        err.path(),
                    ) {
                        (WalkErrorAction::Skip, _) => continue,
                        (WalkErrorAction::Problem, Some(skipped)) => {
                            self.warn_listing_skipped_once(stamp, skipped, &err.to_string());
                            continue;
                        }
                        (WalkErrorAction::Problem | WalkErrorAction::Fail, _) => {
                            return Err(LibraryError::Backend(format!(
                                "list {}: {err}",
                                dir.display()
                            )));
                        }
                    }
                }
            };
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.ends_with(&suffix) {
                continue;
            }
            let stem = &name[..name.len() - suffix.len()];
            let Ok(uuid) = stem.parse::<Uuid>() else {
                continue;
            };
            let bytes = match files.read(path) {
                Ok(bytes) => bytes,
                Err(unread) => {
                    self.warn_listing_skipped_once(stamp, path, &unread.to_string());
                    continue;
                }
            };
            let name = match primitive_name_in_envelope(kind, &bytes, name)? {
                Ok(n) => n,
                Err(e) => {
                    self.warn_footprint_skipped_once(path, &e);
                    continue;
                }
            };
            out.push(PrimitiveSummary {
                uuid,
                name,
                kind,
                used_by_count: 0,
                file: Some(path.to_path_buf()),
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Warn about a skipped `.snxfpt` once per (path, mtime): listings run
    /// on every library refresh and must not repeat the same line.
    /// Returns whether this call was the first for that file version.
    pub(super) fn warn_footprint_skipped_once(&self, path: &std::path::Path, err: &str) -> bool {
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let first = self
            .skipped_footprints
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((path.to_path_buf(), mtime));
        if first {
            tracing::warn!(
                "Skipped unreadable footprint {} (left untouched): {err}",
                path.display()
            );
        }
        first
    }

    /// Warn about a file a listing could not list or read, once per (path,
    /// mtime) like [`Self::warn_footprint_skipped_once`], with the file
    /// version read through `stamp`. Returns whether this was the first.
    pub(super) fn warn_listing_skipped_once(
        &self,
        stamp: &dyn SkipStamp,
        path: &Path,
        err: &str,
    ) -> bool {
        let first = self
            .skipped_footprints
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((path.to_path_buf(), stamp.modified(path)));
        if first {
            tracing::warn!(
                "Skipped unreadable footprint {} (left untouched): {err}",
                path.display()
            );
        }
        first
    }
}

/// How a primitive listing reads one file, so the listing's own lines hold
/// no file IO and can skip a file that cannot be read.
trait PrimitiveFiles {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>>;
}

struct DiskFiles;

impl PrimitiveFiles for DiskFiles {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        // Kept as its own statement: the IO census tracks this read by its
        // text, and folding it into the return would count as a new IO line.
        let bytes = fs::read(path)?;
        Ok(bytes)
    }
}

/// Name of the first primitive inside a `.snxfpt` / `.snxsim` envelope.
///
/// #924 — like #690 for symbols, a `.snxfpt` that fails to parse (e.g. a
/// `nan`/`inf` value) affects only itself: the inner `Err` carries the
/// parse error so the caller can skip and warn. `.snxsim` stays strict —
/// a parse failure is an outer `Err`, as before.
///
/// `file_name` is diagnostic only — it names the offending file in the
/// error text, which is what the user sees when a container is corrupt.
/// A well-formed envelope carrying *zero* primitives is corrupt, not
/// empty, and must fail loudly rather than vanish from the listing.
///
/// HI-8: [`PrimitiveKind::Symbol`] cannot arrive here. Symbol
/// containers are `<slug>.snxsym`, so the uuid-stem parse in
/// `list_primitive_summaries` would skip them anyway, and
/// `list_symbols` walks them through `scan_symbol_files` instead. The
/// match is spelled out per variant with no `_` arm, so a kind added
/// to [`PrimitiveKind`] later is a compile error here rather than a
/// listing that silently comes back empty.
fn primitive_name_in_envelope(
    kind: PrimitiveKind,
    bytes: &[u8],
    file_name: &str,
) -> Result<Result<String, String>, LibraryError> {
    match kind {
        PrimitiveKind::Footprint => {
            let file = match crate::primitive::FootprintFile::from_bytes(bytes) {
                Ok(f) => f,
                Err(e) => return Ok(Err(e.to_string())),
            };
            let fp = file
                .footprints
                .into_iter()
                .next()
                .ok_or_else(|| LibraryError::Backend(format!("empty .snxfpt {file_name}")))?;
            Ok(Ok(fp.name))
        }
        PrimitiveKind::Sim => {
            let file = SimFile::from_bytes(bytes)
                .map_err(|e| LibraryError::Backend(format!("list primitive {file_name}: {e}")))?;
            let model = file
                .models
                .into_iter()
                .next()
                .ok_or_else(|| LibraryError::Backend(format!("empty .snxsim {file_name}")))?;
            Ok(Ok(model.name))
        }
        PrimitiveKind::Symbol => {
            debug_assert!(
                false,
                "list_primitive_summaries(Symbol) must route through scan_symbol_files; \
                 a .snxsym is a multi-symbol container, not one uuid-named primitive"
            );
            Err(LibraryError::Backend(format!(
                "list primitive {file_name}: symbols are listed via scan_symbol_files"
            )))
        }
    }
}
