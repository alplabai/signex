//! `LibraryState` / `OpenLibrary` methods (open/close/refresh/reload).

use super::*;
use crate::app::CaseFold;

/// Move one primitive listing onto its cache, keeping the previous
/// contents when the adapter failed.
///
/// A listing failure is transient — a lock held by another process, a
/// library server 500, an unreadable `symbols/` directory — but the
/// cache it feeds is the *only* thing the picker renders. Substituting
/// an empty vec turns "the listing failed" into "this library has no
/// symbols", so the user re-creates a primitive that is already on
/// disk. The stale cache is the better answer: it is what the picker
/// showed a moment ago, and the next successful refresh replaces it.
///
/// The failure itself reaches the Messages panel at `warn` — the same
/// treatment `refresh_components` gives a failed `read_table`.
pub(super) fn apply_primitive_listing(
    cache: &mut Vec<PrimitiveSummary>,
    listing: Result<Vec<PrimitiveSummary>, LibraryError>,
    library: &str,
    kind: &str,
) -> bool {
    match listing {
        Ok(entries) => {
            *cache = entries;
            true
        }
        Err(error) => {
            tracing::warn!(
                target: "signex::library",
                library = %library,
                listing = kind,
                error = %error,
                "primitive listing failed; previous cache kept"
            );
            false
        }
    }
}

/// True when every listing succeeded and the symbol listing is not
/// missing unreadable containers: only then can absence be reported.
pub(super) fn listings_complete(ok: [bool; 3], symbols_partial: bool) -> bool {
    ok.iter().all(|listed| *listed) && !symbols_partial
}

impl Default for LibraryState {
    fn default() -> Self {
        let mut settings = DistributorSettings::default();
        // Rehydrate the preferred-order list from
        // `<config_dir>/signex/distributors.toml`.
        settings.preferred_order = super::super::settings::persistence::load_preferred_order();
        Self {
            datasheet_opener: crate::library::placed_part::opener::open,
            drift: Default::default(),
            pending_symbol_delete: None,
            symbol_delete_serial: 0,
            symbol_choice_requests: Default::default(),
            set: LibrarySet::new(),
            open_libraries: Vec::new(),
            uncommitted: Default::default(),
            editors: HashMap::new(),
            where_used: WhereUsedIndex::new(),
            picker: None,
            settings,
            panel_search: String::new(),
            panel_expanded: Default::default(),
            panel_selected: None,
            panel_last_click: Default::default(),
            library_panel: Default::default(),
            close_library_confirm: None,
            batch_row_failures: HashMap::new(),
            batch_rows_in_flight: HashMap::new(),
            template_registry: Arc::new(TemplateRegistry::new_with_builtins()),
            library_browsers: HashMap::new(),
            shown_browser: None,
            primitive_picker: None,
            document_options: None,
            recovery: None,
            missing: Default::default(),
            broken: Default::default(),
            create_options: None,
            library_updates: None,
            queued_library_updates: Vec::new(),
            skipped_updates_for: std::collections::HashSet::new(),
            skipped_versions: Default::default(),
            installed_libraries: Vec::new(),
            global_libraries: Vec::new(),
            stock_library: None,
            run_scope: Default::default(),
            stock_library_root: None,
            stock_expected: false,
            stock_editable: false,
            stock_copies_refused: Vec::new(),
            id_clash_notices: Vec::new(),
            components_panel: ComponentsPanelState::default(),
            properties_footprints: Default::default(),
            pending_mounts: HashMap::new(),
            database: Default::default(),
            requires_unchecked: Vec::new(),
            external_poll_in_flight: false,
            external_poll_stat_running: Default::default(),
            external_poll_stall_reported: false,
            external_poll_failure_reported: false,
            pricing_refresh: None,
            bom_refresh: None,
            writes: Default::default(),
            owed_cascades: Default::default(),
            closing: Default::default(),
            history_missing: Default::default(),
            unmounted: Vec::new(),
            reopened: Vec::new(),
            clock: chrono::Utc::now(),
            refresh_generations: HashMap::new(),
            refresh_generation_counter: 0,
            preview_generations: HashMap::new(),
            editor_reload_generations: HashMap::new(),
            alternate_generations: HashMap::new(),
            tab_resolve_generations: HashMap::new(),
            row_summary_job: Default::default(),
            refresh_in_flight: HashMap::new(),
            pending_follow_ups: HashMap::new(),
            data_version: 0,
            new_library_defaults: NewLibraryDefaults::default(),
            stock_copy: None,
            stock_copy_target: None,
            stock_copies_in_flight: Default::default(),
            import: Default::default(),
            import_dialog: None,
            import_menu: None,
            symbol_props: HashMap::new(),
            mirror_cards: HashMap::new(),
            footprint_origins: HashMap::new(),
        }
    }
}

/// Human label for an editor row in a confirm modal: its part number and
/// table, falling back to the raw address when the row is already closed.
/// `drafts` is the core map of open rows (`DocumentState::row_drafts`).
pub fn editor_label(drafts: &RowDrafts, address: &EditorAddress) -> String {
    match drafts.get(address) {
        Some(draft) => format!("{} ({})", draft.row.internal_pn.as_str(), address.table),
        None => format!("{} ({})", address.row_id, address.table),
    }
}

impl LibraryState {
    /// Labels of the rows of Save All `batch` still writing, comma separated.
    pub fn batch_rows_in_flight_labels(&self, drafts: &RowDrafts, batch: u64) -> String {
        let mut labels: Vec<String> = self
            .batch_rows_in_flight
            .values()
            .filter(|(b, _)| *b == batch)
            .map(|(_, address)| editor_label(drafts, address))
            .collect();
        labels.sort();
        labels.join(", ")
    }

    /// A row of Save All `batch` still has its PDF store or write running.
    pub fn batch_has_rows_in_flight(&self, batch: u64) -> bool {
        self.batch_rows_in_flight.values().any(|(b, _)| *b == batch)
    }

    /// Look up an open library by its on-disk root path.
    pub fn library_at(&self, path: &Path) -> Option<&OpenLibrary> {
        self.open_libraries.iter().find(|lib| lib.root == path)
    }

    /// The name of the footprint `r` names, from the listing of the open
    /// library it lives in. `None` when that library is not open or does not
    /// list it.
    pub fn footprint_name(&self, r: &signex_library::PrimitiveRef) -> Option<String> {
        let lib = self
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == r.library_id)?;
        lib.cached_footprints
            .iter()
            .find(|s| s.uuid == r.uuid)
            .map(|s| s.name.clone())
            .filter(|name| !name.is_empty())
    }

    /// On-disk file of the primitive `r` names, looked up in the open
    /// library `r.library_id`: the file its listing found it in (a symbol
    /// file is named by its author, #1841), else `<dir>/<uuid>.<ext>`.
    /// `None` when that library is not open.
    pub fn primitive_file(
        &self,
        r: &signex_library::PrimitiveRef,
        dir: &str,
        ext: &str,
    ) -> Option<PathBuf> {
        let lib = self
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == r.library_id)?;
        let listed = [
            &lib.cached_symbols,
            &lib.cached_footprints,
            &lib.cached_sims,
        ]
        .into_iter()
        .flatten()
        .find(|s| s.uuid == r.uuid)
        .and_then(|s| s.file.clone());
        listed.or_else(|| Some(lib.root_dir()?.join(dir).join(format!("{}.{ext}", r.uuid))))
    }

    /// The one primitive the file `file` of the open library `library_id`
    /// holds, by the listing the library gave (#1841): a symbol file is
    /// named by its author and may hold several symbols. A file the listing
    /// does not know yet but that is named `<uuid>.<ext>` is that uuid.
    /// `Err` is the line the picker shows.
    pub fn primitive_uuid_in_file(
        &self,
        library_id: uuid::Uuid,
        file: &Path,
    ) -> Result<uuid::Uuid, String> {
        let lib = self
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == library_id)
            .ok_or_else(|| "Library failed to mount.".to_string())?;
        // The picked file is made comparable once: a listed path is the
        // library folder plus a relative part, so that part is compared.
        let root = lib.root_dir();
        let wanted = root.and_then(|root| {
            let canon_root = root.canonicalize().ok()?;
            let canon_file = file.canonicalize().ok()?;
            canon_file
                .strip_prefix(canon_root)
                .ok()
                .map(Path::to_path_buf)
        });
        let held: Vec<&signex_library::PrimitiveSummary> = [
            &lib.cached_symbols,
            &lib.cached_footprints,
            &lib.cached_sims,
        ]
        .into_iter()
        .flatten()
        .filter(|s| {
            s.file.as_deref().is_some_and(|f| {
                f == file
                    || wanted.as_deref().is_some_and(|wanted| {
                        root.and_then(|root| f.strip_prefix(root).ok()) == Some(wanted)
                    })
            })
        })
        .collect();
        match held.as_slice() {
            [one] => Ok(one.uuid),
            [] => file
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse::<uuid::Uuid>().ok())
                .ok_or_else(|| {
                    format!(
                        "`{}` holds no primitive this library lists; pick a file in \
                         `<lib>.snxlib/symbols/`, `footprints/` or `sims/`.",
                        file.display()
                    )
                }),
            many => Err(format!(
                "`{}` holds {} primitives; choose one from the list.",
                file.display(),
                many.len()
            )),
        }
    }

    /// The parameter template of `class` in the open library at `path`.
    pub fn row_template(
        &self,
        path: &Path,
        class: &str,
    ) -> Option<&signex_library::ParameterTemplate> {
        if class.trim().is_empty() {
            return None;
        }
        let library_id = self.library_at(path)?.library_id;
        self.template_registry.resolve(library_id, class)
    }

    pub fn library_at_mut(&mut self, path: &Path) -> Option<&mut OpenLibrary> {
        self.open_libraries.iter_mut().find(|lib| lib.root == path)
    }

    /// Find the open library whose `root_dir` is an ancestor of `child_path`
    /// (so `<root_dir>/symbols/foo.snxsym` resolves to its library; used for
    /// per-library canvas display settings). The deepest matching folder
    /// wins, so a library nested in another's folder owns its own files.
    /// `fold` is the path's identity rule (`Signex::identity_fold_for`): the
    /// one case rule shared with the close prompts and the save routing.
    pub fn containing_library_with(
        &self,
        child_path: &Path,
        fold: CaseFold,
    ) -> Option<&OpenLibrary> {
        let index = self.containing_index(child_path, fold)?;
        self.open_libraries.get(index)
    }

    pub fn containing_library_mut_with(
        &mut self,
        child_path: &Path,
        fold: CaseFold,
    ) -> Option<&mut OpenLibrary> {
        let index = self.containing_index(child_path, fold)?;
        self.open_libraries.get_mut(index)
    }

    /// The open library that actually HOLDS `file` as a primitive of `kind`:
    /// its owner by [`Self::containing_library_with`], and `file` sits
    /// directly in the owner's folder for that kind (`symbols/`,
    /// `footprints/` or `sims/`, what the adapter scans). A file elsewhere
    /// under the library's folder, in another kind's folder, or in a nested
    /// library that is not open, is held by none.
    pub fn library_holding_with(
        &self,
        file: &Path,
        kind: signex_library::PrimitiveKind,
        fold: CaseFold,
    ) -> Option<&OpenLibrary> {
        use signex_library::PrimitiveKind;
        let dir = match kind {
            PrimitiveKind::Symbol => "symbols",
            PrimitiveKind::Footprint => "footprints",
            PrimitiveKind::Sim => "sims",
            _ => return None,
        };
        let lib = self.containing_library_with(file, fold)?;
        let key = |p: &Path| crate::app::path_key_with(p, fold);
        (key(file.parent()?) == key(&lib.root_dir()?.join(dir))).then_some(lib)
    }

    /// True when some open library holds `file` in its folder, even when
    /// several share it and none can be named its owner.
    pub fn is_in_mounted_library(&self, file: &Path, fold: CaseFold) -> bool {
        !self.deepest_libraries(file, fold).is_empty()
    }

    /// True when several open libraries share the deepest folder holding
    /// `file`, so none of them can be named its owner.
    pub fn libraries_share_folder_of(&self, file: &Path, fold: CaseFold) -> bool {
        self.deepest_libraries(file, fold).len() > 1
    }

    /// The open library a draft at `path` is written, committed and cascaded
    /// through: the deepest one holding it (a nested library owns its own
    /// files), so the outer library of a nested pair is never picked. When
    /// several libraries share the deepest folder, the one whose `.snxlib`
    /// file name sorts first by raw bytes: the order `enclosing_library_file`
    /// (the write lock's pick) uses, so both name one library. A nested library
    /// that is not open is invisible here; the worker settles it from disk and
    /// reports the library it wrote through (`SaveLibrary::locate`, #1972).
    pub fn write_target_library(&self, path: &Path, fold: CaseFold) -> Option<&OpenLibrary> {
        self.deepest_libraries(path, fold)
            .into_iter()
            .min_by(|a, b| a.root.file_name().cmp(&b.root.file_name()))
    }

    fn deepest_libraries(&self, file: &Path, fold: CaseFold) -> Vec<&OpenLibrary> {
        crate::app::deepest_owners(
            file,
            self.open_libraries
                .iter()
                .filter_map(|lib| Some((lib, lib.root_dir()?))),
            fold,
        )
    }

    fn containing_index(&self, child_path: &Path, fold: CaseFold) -> Option<usize> {
        crate::app::deepest_owner(
            child_path,
            self.open_libraries
                .iter()
                .enumerate()
                .filter_map(|(i, lib)| Some((i, lib.root_dir()?))),
            fold,
        )
    }

    /// Open the `*.snxlib/` at `root`, mounting the adapter under its
    /// `library_id` on `set` and registering the display entry in
    /// `open_libraries`. Idempotent.
    ///
    /// Also primes the per-library `tables` cache by running
    /// `list_tables` + `read_table` for every table the adapter
    /// exposes. Read errors warn through `tracing` and the affected
    /// entries are left empty — one bad table doesn't sink the open
    /// flow.
    ///
    /// `drafts` is the core map of open rows (`DocumentState::row_drafts`):
    /// a library this one replaces on a shared id is closed only when none
    /// of its rows holds unsaved work, and its rows close with it.
    pub fn open_library_with_drafts(
        &mut self,
        root: PathBuf,
        drafts: &mut RowDrafts,
    ) -> Result<(), LibraryError> {
        self.open_library_marked(root, false, &[], drafts)
    }

    /// [`Self::open_library_with_drafts`] knowing which paths the open
    /// projects list, so a shared `library_id` is settled by source (#1908).
    pub fn open_library_among_with_drafts(
        &mut self,
        root: PathBuf,
        project_paths: &[PathBuf],
        drafts: &mut RowDrafts,
    ) -> Result<(), LibraryError> {
        self.open_library_marked(root, false, project_paths, drafts)
    }

    /// [`Self::open_library_with_drafts`] for a test with no open rows in a
    /// core map: production always hands the map over.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn open_library(&mut self, root: PathBuf) -> Result<(), LibraryError> {
        self.open_library_with_drafts(root, &mut RowDrafts::new())
    }

    /// [`Self::open_library_among_with_drafts`] for a test with no open
    /// rows in a core map.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn open_library_among(
        &mut self,
        root: PathBuf,
        project_paths: &[PathBuf],
    ) -> Result<(), LibraryError> {
        self.open_library_among_with_drafts(root, project_paths, &mut RowDrafts::new())
    }

    /// Mount the library at `root` read-only — the stock library that
    /// ships with Signex. Every write through the mounted adapter fails
    /// with `LibraryError::ReadOnly` whatever the install directory's
    /// permissions are. Idempotent like [`Self::open_library_with_drafts`].
    /// For a test with no open rows in a core map.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn open_library_read_only(&mut self, root: PathBuf) -> Result<(), LibraryError> {
        self.open_library_marked(root, true, &[], &mut RowDrafts::new())
    }

    /// True when the library mounted at `root` is read-only.
    pub fn is_read_only(&self, root: &Path) -> bool {
        self.set.is_read_only_path(root)
    }

    /// True when the library at `root` is mounted read-only because its
    /// Git history is missing (Skip for now, mockup row 138).
    pub fn is_history_missing(&self, root: &Path) -> bool {
        self.history_missing.contains(root) && self.is_read_only(root)
    }

    /// True when `path` is one of the files a library mounted read-only
    /// because its Git history is missing lists: a symbol, footprint or
    /// sim file in its primitive folders.
    pub fn is_history_missing_target(&self, path: &Path) -> bool {
        let path = resolved_path(path);
        self.open_libraries
            .iter()
            .any(|lib| self.is_history_missing(&lib.root) && lib_contains(lib, &path))
    }

    /// Display name of a library mounted read-only because its Git history
    /// is missing that `path` touches either way: `path` is a file the
    /// library lists, or its `.snxlib` or one of its primitive folders is
    /// `path` or lies under the folder `path`. Deleting or moving `path`
    /// would then write into that library. Other files in the library's
    /// folder, such as project sheets beside a `.snxlib` in the project
    /// root, are not the library's (Caner, 2026-11-27).
    pub fn history_missing_library_touching(&self, path: &Path) -> Option<String> {
        let path = resolved_path(path);
        self.open_libraries
            .iter()
            .find(|lib| {
                self.is_history_missing(&lib.root)
                    && (resolved_path(&lib.root).starts_with(&path)
                        || primitive_dirs(lib).any(|dir| dir.starts_with(&path))
                        || lib_contains(lib, &path))
            })
            .map(|lib| lib.display_name.clone())
    }

    /// Display name of the read-only library whose directory contains
    /// `path`, or `None` when `path` is outside every read-only mount.
    pub fn read_only_library_name_containing(&self, path: &Path) -> Option<String> {
        // Compared on resolved paths: a symlinked, differently cased or
        // `..` spelling of a file inside the mount must not slip past.
        let path = resolved_path(path);
        self.open_libraries
            .iter()
            .find(|lib| {
                self.is_read_only(&lib.root)
                    && lib
                        .root_dir()
                        .is_some_and(|dir| path.starts_with(resolved_path(dir)))
            })
            .map(|lib| lib.display_name.clone())
    }

    /// True when `path` is, or lies inside, a read-only mount, or is
    /// exactly (resolved equality, no prefix match) the stock library
    /// file recorded in `stock_library_root` even when it failed to
    /// mount. Recovery flows that write (git re-init, binding
    /// repair) must never run against such a path.
    pub fn is_read_only_target(&self, path: &Path) -> bool {
        if self.read_only_library_name_containing(path).is_some() || self.is_read_only(path) {
            return true;
        }
        self.stock_library_root
            .as_deref()
            .is_some_and(|root| resolved_path(root) == resolved_path(path))
    }

    /// A shared handle on the adapter mounted for the library at `root`,
    /// for a read that leaves the UI thread.
    pub(crate) fn shared_adapter_at(&self, root: &Path) -> Option<Arc<dyn LibraryAdapter>> {
        let id = self.library_at(root)?.library_id;
        self.set.get_shared(id)
    }

    /// Shared handles on every mounted adapter, by library id.
    pub(crate) fn shared_adapters(&self) -> Vec<(Uuid, Arc<dyn LibraryAdapter>)> {
        self.open_libraries
            .iter()
            .filter_map(|lib| Some((lib.library_id, self.set.get_shared(lib.library_id)?)))
            .collect()
    }

    /// Whether `path` is the bundled stock library's file.
    pub(crate) fn is_stock_root(&self, path: &Path) -> bool {
        self.stock_library_root
            .as_deref()
            .is_some_and(|root| resolved_path(root) == resolved_path(path))
    }

    /// Whether `path` is the stock library and it is locked: mounted
    /// read-only, with opens of its primitives sent to Copy to Library.
    /// False only in the maintainer mode of #1892 (`stock_editable`).
    pub(crate) fn is_locked_stock_root(&self, path: &Path) -> bool {
        !self.stock_editable && self.is_stock_root(path)
    }

    fn open_library_marked(
        &mut self,
        root: PathBuf,
        read_only: bool,
        project_paths: &[PathBuf],
        drafts: &mut RowDrafts,
    ) -> Result<(), LibraryError> {
        if self.library_at(&root).is_some() {
            self.note_reopened(&root);
            return Ok(());
        }
        let adapter = LocalGitAdapter::open(&root)?;
        // `manifest()` is on the LibraryAdapter trait; bring it into scope
        // via the trait import here so we don't widen the public surface.
        use signex_library::LibraryAdapter as _;
        let manifest = adapter.manifest();
        let display_name = manifest.library.name.clone();
        let library_id = manifest.library.library_id;
        let provenance = adapter.provenance();
        self.refuse_stock_copy(&root, library_id)?;
        self.resolve_id_clash(&root, library_id, project_paths, drafts)?;
        // `LibrarySet::mount` refuses this path if it is already mounted.
        let read_only = read_only || self.is_locked_stock_root(&root);
        if read_only {
            self.set.mount_read_only(Box::new(adapter))?;
        } else {
            self.set.mount(Box::new(adapter))?;
        }
        // Opened with its history: no longer read-only for want of it.
        self.history_missing.remove(&root);
        let mut entry = OpenLibrary {
            root,
            display_name,
            library_id,
            tables: HashMap::new(),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            pricing: Default::default(),
            alternate_supply: Default::default(),
            own_edit_stamp: None,
            display: LibraryDisplaySettings::seeded(&self.new_library_defaults),
            provenance,
        };
        if let Some(adapter) = self.set.get(library_id)
            && let Err(e) = entry.reload_tables(adapter)
        {
            tracing::warn!(
                target: "signex::library",
                library_id = %library_id,
                error = %e,
                "open_library: reload_tables failed; library opens with empty cache"
            );
        }
        if self.is_stock_root(&entry.root) {
            self.stock_library = Some(entry.root.clone());
        }
        // Opened in `update`: a headless run leaves it unjudged (outside).
        self.forget_run_root(&entry.root);
        self.open_libraries.push(entry);
        self.touch_data();
        self.sweep_dangling_refs();
        Ok(())
    }

    /// Stop the Refresh All Pricing walk, if any, wherever it is. The walk
    /// checks the flag between rows and again before it saves, so nothing is
    /// written after this returns. Used on app quit.
    pub fn cancel_pricing_refresh(&self) {
        self.cancel_bom_refresh();
        if let Some(run) = &self.pricing_refresh {
            run.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Stop the walk if it is for one of `libraries` (a library
    /// unmounting).
    pub fn cancel_pricing_refresh_of(&self, libraries: &[PathBuf]) {
        self.cancel_bom_refresh_of(libraries);
        if let Some(run) = &self.pricing_refresh
            && libraries.contains(&run.library_path)
        {
            run.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Each open library with the stamp its caches were filled under — the
    /// input of the external-edit poll. A library server's library has no
    /// file that changes under it, so it is not watched; Refresh reads it.
    pub fn watched_libraries(&self) -> Vec<super::super::external_poll::WatchedLibrary> {
        self.open_libraries
            .iter()
            .filter(|lib| !self.database.is_database(&self.set, lib.library_id))
            .map(|lib| (lib.root.clone(), lib.observed_stamp))
            .collect()
    }

    /// Re-read only the class registry of the library at `root`, after a
    /// class mutation. Leaves `observed_stamp` alone on purpose: the file
    /// changed, the table caches were not refreshed with it, and the next
    /// external-edit poll must still notice that. It records the stamp the
    /// write left in `own_edit_stamp`, so that refresh is not reported as an
    /// external edit (#827).
    pub fn refresh_classes(&mut self, root: &Path) {
        let Some(classes) = self
            .library_at(root)
            .and_then(|lib| self.set.get(lib.library_id))
            .map(|adapter| adapter.library_classes())
        else {
            return;
        };
        if let Some(lib) = self.library_at_mut(root) {
            lib.cached_classes = classes;
            lib.own_edit_stamp = signex_library::DiskStamp::of(root).ok();
        }
    }

    /// Aggregate every open library's cached components — used by the
    /// picker modal to flatten across libraries.
    pub fn all_components(&self) -> Vec<(PathBuf, ComponentSummary)> {
        let mut out = Vec::new();
        for lib in &self.open_libraries {
            for c in &lib.cached_components {
                out.push((lib.root.clone(), c.clone()));
            }
        }
        out
    }

    /// The table of the open library at `root` that holds `row_id`.
    pub fn table_of_row(&self, root: &Path, row_id: Uuid) -> Option<String> {
        let lib = self.library_at(root)?;
        lib.tables
            .iter()
            .find(|(_, rows)| rows.iter().any(|r| r.row_id == row_id))
            .map(|(name, _)| name.clone())
    }

    /// Replace the Where-Used entries for one `(project, sheet)` with
    /// `refs` — `(row_id, instance_id)` tuples. The index keys by
    /// `RowId` directly; revisions and per-instance version pins are
    /// not part of the DBLib model.
    pub fn ingest_sheet(&mut self, project: &Path, sheet: &Path, refs: &[(Uuid, String)]) {
        let trimmed: Vec<(RowId, String)> = refs
            .iter()
            .map(|(uuid, inst)| (RowId::from_uuid(*uuid), inst.clone()))
            .collect();
        self.where_used.ingest_sheet(project, sheet, &trimmed);
    }

    /// Look up the use-sites for a row.
    pub fn where_used_for(&self, row_id: RowId) -> Vec<UseSite> {
        self.where_used.where_used(row_id)
    }

    /// Editor addresses currently pointing at `root` that have unsaved work,
    /// a half-typed parameter value included (#2132). `drafts` is the core
    /// map of open rows (`DocumentState::row_drafts`).
    pub fn dirty_editors_for_library(&self, drafts: &RowDrafts, root: &Path) -> Vec<EditorAddress> {
        dirty_rows(drafts, &self.editors, |key| key.library_path == root)
    }

    /// Dirty editors whose library path `in_library` accepts; for a caller
    /// that compares paths by its own case policy.
    pub fn dirty_editors_matching(
        &self,
        drafts: &RowDrafts,
        in_library: impl Fn(&Path) -> bool,
    ) -> Vec<EditorAddress> {
        dirty_rows(drafts, &self.editors, |key| in_library(&key.library_path))
    }

    /// Every dirty editor address across all open libraries — the rows
    /// an app-quit prompt has to account for.
    pub fn dirty_editors(&self, drafts: &RowDrafts) -> Vec<EditorAddress> {
        dirty_rows(drafts, &self.editors, |_| true)
    }

    /// Classify how a mounted library got there — drives the
    /// Components Panel section bucketing (Stage 9). Project
    /// libraries take precedence over Installed/Global so a global
    /// library that's also referenced by the active project
    /// surfaces under the "Project" header.
    pub fn mount_source_for(
        &self,
        path: &Path,
        project_paths: &[PathBuf],
    ) -> ComponentsMountSource {
        if self.is_stock_root(path) {
            return ComponentsMountSource::Stock;
        }
        self.non_stock_mount_source(path, project_paths)
    }

    /// [`Self::mount_source_for`] of the mounted library at `root`, for
    /// `view`: the stock library is the mount `update` recorded in
    /// `stock_library`, so no path is resolved on disk.
    pub fn open_mount_source(&self, root: &Path) -> ComponentsMountSource {
        if self.is_stock_mount(root) {
            return ComponentsMountSource::Stock;
        }
        self.non_stock_mount_source(root, &[])
    }

    fn non_stock_mount_source(
        &self,
        path: &Path,
        project_paths: &[PathBuf],
    ) -> ComponentsMountSource {
        if project_paths.iter().any(|p| p == path) {
            return ComponentsMountSource::Project;
        }
        if self.installed_libraries.iter().any(|p| p == path) {
            return ComponentsMountSource::Installed;
        }
        if self.global_libraries.iter().any(|e| e.path == path) {
            return ComponentsMountSource::Global;
        }
        // Default: treat unknown mounts (e.g. a library opened via
        // File ▸ Library ▸ Open Library… before Stage 9) as
        // Installed so they still surface in the panel.
        ComponentsMountSource::Installed
    }
}

/// One open `*.snxlib/` directory — display cache only. The owning
/// `LibraryAdapter` lives on [`LibraryState::set`] keyed by
/// `library_id`.
///
/// Components are rows in per-category TSV tables, not standalone
/// files. The display cache is keyed by table name; each entry holds
/// the full row payload so the panel can render a grid view per
/// category without re-reading disk between view ticks. Every row
/// write triggers a full table reload (v0.9 keeps it simple — hot
/// per-row patches are a polish item).
pub struct OpenLibrary {
    /// Absolute path to the `.snxlib` *file* itself. Per
    /// `v0.9-snxlib-as-file-plan.md` §1, a library is a directory
    /// holding a `.snxlib` file plus sibling `symbols/` /
    /// `footprints/` / `sims/` subdirs; this field points at the
    /// `.snxlib` file. The git working tree (and `symbols/` parent)
    /// is reachable via [`OpenLibrary::root_dir`].
    ///
    /// Field name kept as `root` to minimise ripple through ~14
    /// callers; Stage 12+ can rename to `path` once the v0.9 sweep
    /// settles.
    pub root: PathBuf,
    pub display_name: String,
    pub library_id: Uuid,
    /// Cached table contents — keyed by table filename stem. Populated
    /// on `open_library` by scanning every TSV via `list_tables` +
    /// `read_table`. The Library panel renders a category node per
    /// entry and an inline row grid per category.
    pub tables: HashMap<String, Vec<ComponentRow>>,
    /// Last-loaded summary list — used by `picker.rs` (and any
    /// caller that wants a flat per-library view); kept in lock-step
    /// with `tables` by `reload_tables`.
    pub cached_components: Vec<ComponentSummary>,
    /// Cached primitive listings — populated by `reload_tables` /
    /// `reload_primitives` so the per-tick `primitive_picker.rs`
    /// view doesn't have to re-walk the filesystem on every keystroke.
    /// One per primitive kind. Refreshed when a standalone primitive
    /// editor saves (best-effort).
    pub cached_symbols: Vec<PrimitiveSummary>,
    pub cached_footprints: Vec<PrimitiveSummary>,
    pub cached_sims: Vec<PrimitiveSummary>,
    /// The class registry as `view` shows it. `view` must not call
    /// `LibraryAdapter::library_classes` (it `stat`s the file and may
    /// re-parse it); `update` refreshes this on mount, after a class
    /// mutation and when the external-edit poll sees the file change.
    pub cached_classes: Vec<signex_library::ClassEntry>,
    /// Stamp of the `.snxlib` taken just before the caches above were
    /// last filled. The external-edit poll compares the file against it
    /// and refreshes the caches when they differ. `None` = unknown, which
    /// the poll treats as "refresh on the next tick".
    pub observed_stamp: Option<signex_library::DiskStamp>,
    /// Stamp of the file right after the app's own class write, which
    /// [`LibraryState::refresh_classes`] leaves un-re-stamped on purpose. A
    /// poll that finds exactly this stamp refreshes without reporting an
    /// external change; any other stamp is a real external edit (#827).
    pub own_edit_stamp: Option<signex_library::DiskStamp>,
    /// Per-library canvas display settings — Altium "Document
    /// Options" parity. Shared across every `.snxsym` /
    /// `.snxfpt` tab opened from this `.snxlib` (so a user
    /// switching between symbols in the same library keeps the
    /// same grid / unit / background colour). In-memory only as
    /// of v0.9; v0.9.x can persist to `library.toml`.
    pub display: LibraryDisplaySettings,
    /// Rows whose symbol / footprint / sim binding resolves to nothing,
    /// from the last [`LibraryState::sweep_dangling_refs`].
    pub dangling: crate::library::dangling::DanglingSweep,
    /// Cached distributor prices by `row_id`, as the last
    /// [`LibraryState::refresh_components`] read them. `view` reads this;
    /// it never asks the adapter.
    pub pricing: HashMap<Uuid, signex_library::RowPricing>,
    /// What a distributor refresh fetched for each row's alternates, by
    /// `row_id`, read with `pricing` (#3046). `view` reads this.
    pub alternate_supply: HashMap<Uuid, signex_library::RowAlternateSupply>,
    /// The manifest's licence, source, converter and required libraries
    /// (#3112), read on mount.
    pub provenance: signex_library::LibraryProvenance,
}

/// Per-library canvas + UI defaults shared across every primitive
/// editor tab opened from the same `.snxlib`. See [`OpenLibrary::display`].
#[derive(Debug, Clone, Copy)]
pub struct LibraryDisplaySettings {
    /// Coordinate display unit (mm / mil / inch) shown in the
    /// per-tab status footer.
    pub unit: Unit,
    /// Visible grid spacing in mm. Cycled through
    /// `crate::canvas::grid::GRID_SIZES_MM`.
    pub grid_size_mm: f32,
    /// Whether the visible dot grid renders.
    pub grid_visible: bool,
    /// Sheet background colour preset — Altium "Sheet Color"
    /// (Black / White / Dark Gray / Light Gray / Cream).
    pub sheet_color: SheetColor,
    /// How a click selects/drags a pin — pin body only (Altium
    /// parity) or pin body plus its name/number labels (which then
    /// glow with the selected pin). Seeded from the
    /// `symbol_pin_selection` preference when a library is opened.
    pub pin_selection: crate::render_config::PinSelectionMode,
}

impl LibraryDisplaySettings {
    /// Altium SchLib defaults: cream sheet + visible grid, with the grid
    /// size and pin selection taken from `defaults` (the model's copy of the
    /// preferences, never a fresh disk read).
    pub fn seeded(defaults: &NewLibraryDefaults) -> Self {
        Self {
            unit: Unit::Mm,
            grid_size_mm: defaults.grid_size_mm,
            grid_visible: true,
            sheet_color: SheetColor::Cream,
            pin_selection: defaults.pin_selection,
        }
    }
}

impl Default for LibraryDisplaySettings {
    /// Same look as [`Self::seeded`] with the shipped defaults. A placeholder
    /// for fixtures and the off-thread mount prepare; the app seeds the real
    /// values from `LibraryState` when the library is mounted.
    fn default() -> Self {
        Self::seeded(&NewLibraryDefaults::default())
    }
}

impl OpenLibrary {
    /// Directory holding the `.snxlib` file — the per-library git
    /// working tree and parent of `symbols/` / `footprints/` /
    /// `sims/`. Returns `None` only when `root` is rooted (no
    /// parent), which shouldn't happen for legitimate libraries
    /// since `.snxlib` always lives inside its parent dir.
    ///
    /// Use this whenever you need to compare paths against the
    /// library's working tree (e.g. "is this `.snxsym` inside this
    /// library?") or join sibling paths
    /// (`root_dir().join("symbols")`).
    pub fn root_dir(&self) -> Option<&Path> {
        self.root.parent()
    }

    /// Re-read every TSV via the supplied adapter. Replaces both
    /// `tables` and `cached_components` atomically — readers see one
    /// consistent snapshot regardless of which view they query.
    ///
    /// `LibraryError::Backend` from the adapter (e.g. an adapter that
    /// hasn't implemented `list_tables` yet) is propagated to the
    /// caller; partial table loads on per-table read errors are
    /// tolerated and merely warn through `tracing`.
    pub fn reload_tables(&mut self, adapter: &dyn LibraryAdapter) -> Result<(), LibraryError> {
        // Stamp before reading: a write racing the read then costs one
        // extra refresh on the next poll, never a missed one.
        let stamp = signex_library::DiskStamp::of(&self.root).ok();
        let names = match adapter.list_tables() {
            Ok(names) => names,
            Err(e) => {
                self.dangling.tables_not_listed = true;
                return Err(e);
            }
        };
        self.dangling.tables_not_listed = false;
        let super::table_scan::TableScan {
            tables,
            summaries,
            pricing,
            alternate_supply,
            unreadable,
        } = super::table_scan::scan_tables(
            adapter,
            names,
            summarize_row,
            |name, e| {
                tracing::warn!(
                    target: "signex::library",
                    table = %name,
                    error = %e,
                    "reload_tables: cached prices could not be read; none are shown"
                )
            },
            |name, e| {
                tracing::warn!(
                    target: "signex::library",
                    table = %name,
                    error = %e,
                    "read_table failed; entry left empty"
                )
            },
        );
        self.tables = tables;
        self.dangling.unreadable_tables = unreadable;
        self.pricing = pricing;
        self.alternate_supply = alternate_supply;
        self.cached_components = summaries;
        self.cached_classes = adapter.library_classes();
        self.observed_stamp = stamp;
        self.own_edit_stamp = None;
        self.reload_primitives(adapter);
        Ok(())
    }

    /// Refresh the cached `(symbols, footprints, sims)` summary
    /// lists. Called by `reload_tables` (full open/refresh path) and
    /// by `save_primitive_tab_at` after a standalone editor write so
    /// the picker modal sees the new primitive without re-scanning
    /// the filesystem on every view tick.
    ///
    /// An adapter error keeps the previous cache and emits a tracing
    /// warn — the picker keeps showing the entries it showed a moment
    /// ago until the next successful refresh. Assigning an empty vec
    /// here (what this did before) reported a transient listing
    /// failure as an empty library.
    pub fn reload_primitives(&mut self, adapter: &dyn LibraryAdapter) {
        let symbols = adapter.list_symbols();
        let symbols_partial = adapter.symbol_listing_is_partial();
        let footprints = adapter.list_footprints();
        let sims = adapter.list_sims();
        let name = &self.display_name;
        let ok = [
            apply_primitive_listing(&mut self.cached_symbols, symbols, name, "symbols"),
            apply_primitive_listing(&mut self.cached_footprints, footprints, name, "footprints"),
            apply_primitive_listing(&mut self.cached_sims, sims, name, "sims"),
        ];
        self.dangling.listings_complete = listings_complete(ok, symbols_partial);
    }

    /// Total number of rows across every cached table.
    pub fn total_rows(&self) -> usize {
        self.tables.values().map(|v| v.len()).sum()
    }

    /// The Library panel's expanded tree: each table (by name, empty ones
    /// included) with its rows in stored order. Read from the cached
    /// tables; no IO (#1895).
    pub fn panel_tables(&self) -> Vec<(&str, &[ComponentRow])> {
        let mut tables: Vec<(&str, &[ComponentRow])> = self
            .tables
            .iter()
            .map(|(name, rows)| (name.as_str(), rows.as_slice()))
            .collect();
        tables.sort_by(|a, b| a.0.cmp(b.0));
        tables
    }
}

impl std::fmt::Debug for OpenLibrary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenLibrary")
            .field("root", &self.root)
            .field("display_name", &self.display_name)
            .field("library_id", &self.library_id)
            .field("tables_len", &self.tables.len())
            .field("total_rows", &self.total_rows())
            .finish()
    }
}

/// True when the already resolved `path` lies inside one of `lib`'s
/// primitive folders, among the files the library lists.
fn lib_contains(lib: &OpenLibrary, path: &Path) -> bool {
    primitive_dirs(lib).any(|dir| path.starts_with(dir))
}

/// `lib`'s resolved symbol, footprint and sim folders.
fn primitive_dirs(lib: &OpenLibrary) -> impl Iterator<Item = PathBuf> + '_ {
    use signex_library::writer::{FOOTPRINTS_DIR, SIMS_DIR, SYMBOLS_DIR};
    lib.root_dir().into_iter().flat_map(|dir| {
        [SYMBOLS_DIR, FOOTPRINTS_DIR, SIMS_DIR]
            .into_iter()
            .map(move |sub| resolved_path(&dir.join(sub)))
    })
}

/// `path` with symlinks, `..` and case differences resolved. A path
/// that does not exist yet (a save target) resolves through its deepest
/// existing ancestor, with the remaining components appended after
/// folding `.` and `..` lexically.
pub(crate) fn resolved_path(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let mut base = path.to_path_buf();
    loop {
        if let Ok(real) = base.canonicalize() {
            let mut out = real;
            for part in missing.iter().rev() {
                if part == ".." {
                    out.pop();
                } else if part != "." {
                    out.push(part);
                }
            }
            return out;
        }
        match (base.file_name(), base.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name.to_os_string());
                base = parent.to_path_buf();
            }
            _ => {
                if base.file_name().is_none() && base.ends_with("..") {
                    missing.push("..".into());
                    base = base.parent().map(Path::to_path_buf).unwrap_or_default();
                    continue;
                }
                return path.to_path_buf();
            }
        }
    }
}

/// Picker/panel summary for one table row.
pub(super) fn summarize_row(row: &ComponentRow) -> ComponentSummary {
    ComponentSummary {
        row_id: row.row_id,
        internal_pn: row.internal_pn.clone(),
        mpn: row.primary_mpn.mpn.clone(),
        state: row.state,
        description: row.description.clone(),
    }
}
