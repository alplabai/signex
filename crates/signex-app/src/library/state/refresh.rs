//! Refreshing an open library's caches from the library.
//!
//! The read ([`LibrarySnapshot::read`]) is split from the apply
//! (`LibraryState::apply_snapshot`) so the read — `DiskStamp::of`, the
//! tables with their prices, the primitive listings — can run on the
//! blocking pool while `update` only does the cheap assignment (#1374).
//! Each request takes a generation; a result whose generation is no longer
//! the latest for its library, or whose library was closed meanwhile, is
//! dropped by [`LibraryState::finish_refresh`].

use signex_library::LibraryAdapter;
use signex_library::ports::{LibraryQuestion, LibraryReply, answers};

use super::methods::{apply_primitive_listing, listings_complete, summarize_row};
use super::table_scan::{next, scan_tables, table_questions, unasked};
use super::*;
use crate::library::access::{CommitState, LibraryAccess, LibraryAsker};
use crate::library::refresh::RefreshFollowUp;
use crate::persist::SaveClaim;
#[cfg(any(test, feature = "__internal_tests"))]
use crate::test_adapter::library::as_person;

/// Everything a refresh reads from a library, not yet applied.
pub struct LibrarySnapshot {
    stamp: Option<signex_library::DiskStamp>,
    /// `stamp` when the answers come from that file, not from an older copy
    /// kept because it could not be read.
    read_stamp: Option<signex_library::DiskStamp>,
    tables: HashMap<String, Vec<ComponentRow>>,
    summaries: Vec<ComponentSummary>,
    pricing: HashMap<Uuid, signex_library::RowPricing>,
    alternate_supply: HashMap<Uuid, signex_library::RowAlternateSupply>,
    unreadable_tables: Vec<String>,
    classes: Vec<signex_library::ClassEntry>,
    primitives: PrimitiveListings,
    /// What no commit of the open library holds yet, when it was asked.
    pub(crate) commits: Option<CommitState>,
}

/// What [`LibraryState::finish_refresh`] decided.
pub struct RefreshFinish {
    /// The library's path now, which differs from the path the read was
    /// started under when the library was relocated meanwhile.
    pub root: PathBuf,
    /// `None` when the read was superseded (or the library closed) and
    /// nothing was applied.
    pub applied: Option<Result<(), LibraryError>>,
    /// Follow-ups to run now; they follow a read that failed or was
    /// superseded only when the caches are known fresh anyway.
    pub follow_ups: Vec<RefreshFollowUp>,
}

/// What a caller needs to run a refresh off the UI thread.
pub struct RefreshStart {
    /// Identifies this request; hand it back to
    /// [`LibraryState::finish_refresh`].
    pub generation: u64,
    /// The way to the open library, so the read sees what a synchronous
    /// refresh would see.
    pub access: LibraryAccess,
}

/// The answers of one library, open in the store or for this read alone.
type Ask<'a> = dyn Fn(Vec<LibraryQuestion>) -> Result<Vec<Result<LibraryReply, LibraryError>>, LibraryError>
    + 'a;

/// How a table that did not read is told of, by the library's path, the
/// table and why.
pub(crate) struct TableWarnings {
    pricing: fn(&Path, &str, &LibraryError),
    rows: fn(&str, &LibraryError),
}

/// The words of a refresh. Prices go to the Messages panel, not only the
/// log: silently missing from the browser they look like "never refreshed".
const REFRESHING: TableWarnings = TableWarnings {
    pricing: |root, name, e| {
        crate::diagnostics::log_warning(format!(
            "Library {root:?} table {name}: cached prices could not be read ({e}); none are shown.",
            root = root.display().to_string()
        ));
    },
    rows: |name, e| {
        tracing::warn!(
            target: "signex::library",
            table = %name,
            error = %e,
            "refresh_components: read_table failed; entry left empty"
        );
    },
};

/// The words of a library that opens.
pub(crate) const OPENING: TableWarnings = TableWarnings {
    pricing: |_, name, e| {
        tracing::warn!(
            target: "signex::library",
            table = %name,
            error = %e,
            "reload_tables: cached prices could not be read; none are shown"
        );
    },
    rows: |name, e| {
        tracing::warn!(
            target: "signex::library",
            table = %name,
            error = %e,
            "read_table failed; entry left empty"
        );
    },
};

impl LibrarySnapshot {
    /// The picker summaries this read produced.
    #[cfg(test)]
    pub(super) fn summaries(&self) -> &[ComponentSummary] {
        &self.summaries
    }

    /// Read the open library at `root` through `library`, and at the end
    /// what no commit of it holds yet. Pure with respect to app state; safe
    /// on any thread.
    pub fn read(library: &LibraryAccess, root: &Path) -> Result<Self, LibraryError> {
        Self::read_open(library, root, &REFRESHING)
    }

    /// [`Self::read`] with the words of `warnings`.
    pub(crate) fn read_open(
        library: &LibraryAccess,
        root: &Path,
        warnings: &TableWarnings,
    ) -> Result<Self, LibraryError> {
        let snapshot = Self::read_with(&|asked| library.ask(asked), root, warnings)?;
        Ok(Self {
            commits: library.commit_state(),
            ..snapshot
        })
    }

    /// [`Self::read`] through an `adapter` opened for this read alone, which
    /// says nothing of the open library's commits.
    pub fn read_through(adapter: &dyn LibraryAdapter, root: &Path) -> Result<Self, LibraryError> {
        let ask = |asked: Vec<LibraryQuestion>| Ok(answers(adapter, &asked));
        Self::read_with(&ask, root, &REFRESHING)
    }

    fn read_with(
        ask: &Ask<'_>,
        root: &Path,
        warnings: &TableWarnings,
    ) -> Result<Self, LibraryError> {
        // Stamp before reading: a write racing the read then costs one
        // extra refresh on the next poll, never a missed one.
        let stamp = signex_library::DiskStamp::of(root).ok();
        let names = match next(&mut ask(vec![LibraryQuestion::Tables])?.into_iter())? {
            LibraryReply::Tables(names) => names,
            _ => return Err(unasked()),
        };
        let mut asked = table_questions(&names);
        asked.extend(PRIMITIVE_LISTINGS);
        asked.push(LibraryQuestion::Classes);
        // Last: each answer before it may have read the file again.
        asked.push(LibraryQuestion::HeldStamp);
        let mut answered = ask(asked)?.into_iter();
        let scan = scan_tables(
            names,
            &mut answered,
            summarize_row,
            |name, e| (warnings.pricing)(root, name, e),
            warnings.rows,
        );
        Ok(Self {
            stamp,
            tables: scan.tables,
            summaries: scan.summaries,
            pricing: scan.pricing,
            alternate_supply: scan.alternate_supply,
            unreadable_tables: scan.unreadable,
            primitives: PrimitiveListings::take(&mut answered),
            classes: match next(&mut answered) {
                Ok(LibraryReply::Classes(classes)) => classes,
                _ => Vec::new(),
            },
            read_stamp: match next(&mut answered) {
                Ok(LibraryReply::HeldStamp(held)) => stamp.filter(|now| held == Some(*now)),
                _ => None,
            },
            commits: None,
        })
    }
}

/// What [`PrimitiveListings::take`] takes the answers of.
const PRIMITIVE_LISTINGS: [LibraryQuestion; 3] = [
    LibraryQuestion::Symbols,
    LibraryQuestion::Footprints,
    LibraryQuestion::Sims,
];

/// The symbols, footprints and sims a library listed, or why it did not.
pub(super) struct PrimitiveListings {
    symbols: Result<Vec<PrimitiveSummary>, LibraryError>,
    symbols_partial: bool,
    footprints: Result<Vec<PrimitiveSummary>, LibraryError>,
    sims: Result<Vec<PrimitiveSummary>, LibraryError>,
}

impl PrimitiveListings {
    /// Read them alone, off `library`.
    #[cfg(test)]
    pub(super) fn read(library: &LibraryAccess) -> Result<Self, LibraryError> {
        let answered = library.ask(PRIMITIVE_LISTINGS.to_vec())?;
        Ok(Self::take(&mut answered.into_iter()))
    }

    #[cfg(any(test, feature = "__internal_tests"))]
    pub(super) fn read_through(adapter: &dyn LibraryAdapter) -> Self {
        Self::take(&mut answers(adapter, &PRIMITIVE_LISTINGS).into_iter())
    }

    fn take(answers: &mut impl Iterator<Item = Result<LibraryReply, LibraryError>>) -> Self {
        let (symbols, symbols_partial) = match next(answers) {
            Ok(LibraryReply::Symbols { found, partial }) => (Ok(found), partial),
            Ok(_) => (Err(unasked()), false),
            Err(e) => (Err(e), false),
        };
        let footprints = next(answers).and_then(|reply| match reply {
            LibraryReply::Footprints(found) => Ok(found),
            _ => Err(unasked()),
        });
        let sims = next(answers).and_then(|reply| match reply {
            LibraryReply::Sims(found) => Ok(found),
            _ => Err(unasked()),
        });
        Self {
            symbols,
            symbols_partial,
            footprints,
            sims,
        }
    }
}

impl OpenLibrary {
    /// Take what `snapshot` read of this library: tables and
    /// `cached_components` together, so readers see one consistent snapshot
    /// whichever they query. A failed listing keeps the previous cache and
    /// warns; blanking it here would render a mounted library as empty (see
    /// `apply_primitive_listing`).
    pub(crate) fn fill(&mut self, snapshot: LibrarySnapshot) {
        self.tables = snapshot.tables;
        self.dangling.unreadable_tables = snapshot.unreadable_tables;
        self.dangling.tables_not_listed = false;
        self.pricing = snapshot.pricing;
        self.alternate_supply = snapshot.alternate_supply;
        self.cached_components = snapshot.summaries;
        self.cached_classes = snapshot.classes;
        self.observed_stamp = snapshot.stamp;
        self.dangling.read_stamp = snapshot.read_stamp;
        self.own_edit_stamp = None;
        self.fill_primitives(snapshot.primitives);
    }

    /// Refresh the cached `(symbols, footprints, sims)` summary lists alone.
    pub(super) fn fill_primitives(&mut self, listed: PrimitiveListings) {
        let name = &self.display_name;
        let ok = [
            apply_primitive_listing(&mut self.cached_symbols, listed.symbols, name, "symbols"),
            apply_primitive_listing(
                &mut self.cached_footprints,
                listed.footprints,
                name,
                "footprints",
            ),
            apply_primitive_listing(&mut self.cached_sims, listed.sims, name, "sims"),
        ];
        self.dangling.listings_complete = listings_complete(ok, listed.symbols_partial);
    }

    /// Fill the caches from `adapter`, for a test of the caches alone. A
    /// table listing that fails is handed back and marks them not listed.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn reload_tables(&mut self, adapter: &dyn LibraryAdapter) -> Result<(), LibraryError> {
        let ask = |asked: Vec<LibraryQuestion>| Ok(answers(adapter, &asked));
        match LibrarySnapshot::read_with(&ask, &self.root, &OPENING) {
            Ok(snapshot) => {
                self.fill(snapshot);
                Ok(())
            }
            Err(e) => {
                self.dangling.tables_not_listed = true;
                Err(e)
            }
        }
    }

    /// [`Self::fill_primitives`] from `adapter`, for a test of the caches
    /// alone.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn reload_primitives(&mut self, adapter: &dyn LibraryAdapter) {
        self.fill_primitives(PrimitiveListings::read_through(adapter));
    }
}

impl LibraryState {
    /// Refresh the cached table contents for a library — re-reads every
    /// table of the open library, on the calling thread.
    ///
    /// For callers that need the caches current before they return. An
    /// `update` handler should use [`Self::begin_refresh`] instead.
    ///
    /// Returns `LibraryError::NotFound` when the library at `root`
    /// isn't mounted, otherwise the library's error. The
    /// cached `Vec<ComponentSummary>` is rebuilt alongside `tables`
    /// so the picker (summary tier) and the panel grid (row tier)
    /// stay coherent.
    pub(crate) fn refresh_components_as(
        &mut self,
        root: &Path,
        asker: &LibraryAsker<'_>,
    ) -> Result<(), LibraryError> {
        let access = self.access_to(root, asker)?;
        let snapshot = match LibrarySnapshot::read(&access, root) {
            Ok(snapshot) => snapshot,
            Err(e) => {
                self.mark_tables_not_listed(root);
                return Err(e);
            }
        };
        self.supersede_refreshes(root);
        self.apply_snapshot(root, snapshot);
        Ok(())
    }

    /// [`Self::refresh_components_as`] for a test with no app around it.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn refresh_components(&mut self, root: &Path) -> Result<(), LibraryError> {
        as_person(|person| self.refresh_components_as(root, person))
    }

    /// Refresh the symbol, footprint and sim listings of the library at
    /// `root` alone, on the calling thread (tests only).
    #[cfg(test)]
    pub(crate) fn refresh_primitives(&mut self, root: &Path, asker: &LibraryAsker<'_>) {
        let listed = self
            .access_to(root, asker)
            .and_then(|library| PrimitiveListings::read(&library));
        if let (Ok(listed), Some(lib)) = (listed, self.library_at_mut(root)) {
            lib.fill_primitives(listed);
        }
    }

    /// Start an off-thread refresh of the library at `root`: records a new
    /// generation and hands back the access to read through. The caller
    /// runs [`LibrarySnapshot::read`] on the blocking pool and sends the
    /// result to [`Self::finish_refresh`].
    ///
    /// `follow_up` is kept per library until a read lands (the latest one,
    /// or the last one still in flight after a synchronous refresh
    /// superseded it), so a request that a newer one supersedes still gets
    /// its follow-up run.
    pub(crate) fn begin_refresh_as(
        &mut self,
        root: &Path,
        follow_up: RefreshFollowUp,
        asker: &LibraryAsker<'_>,
    ) -> Result<RefreshStart, LibraryError> {
        let access = self.access_to(root, asker)?;
        if follow_up != RefreshFollowUp::Nothing {
            self.pending_follow_ups
                .entry(root.to_path_buf())
                .or_default()
                .push(follow_up);
        }
        let generation = self.next_refresh_generation(root);
        self.refresh_in_flight
            .insert(generation, root.to_path_buf());
        Ok(RefreshStart { generation, access })
    }

    /// [`Self::begin_refresh_as`] for a test with no app around it.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn begin_refresh(
        &mut self,
        root: &Path,
        follow_up: RefreshFollowUp,
    ) -> Result<RefreshStart, LibraryError> {
        as_person(|person| self.begin_refresh_as(root, follow_up, person))
    }

    /// An off-thread refresh of `root` has been started and has not
    /// finished. The external-edit poll leaves such a library alone: its
    /// caches are about to change, and a write the app just made would
    /// otherwise look like an outside edit.
    pub fn refresh_in_flight(&self, root: &Path) -> bool {
        self.refresh_in_flight
            .values()
            .any(|in_flight| in_flight == root)
    }

    /// Make every off-thread read of `root` that is still running stale,
    /// because the caches were just filled (or are about to be) by other
    /// means. Their follow-ups stay pending and run when the last of those
    /// reads reports in.
    pub fn supersede_refreshes(&mut self, root: &Path) {
        self.next_refresh_generation(root);
    }

    /// Account for one finished off-thread read and apply it if it is
    /// still the latest. A read that was superseded changes nothing.
    ///
    /// The returned follow-ups are the ones to run now: all pending ones
    /// when this read was the latest, or, once the last read of a library
    /// that a synchronous refresh superseded has reported in, those too
    /// (the caches are fresh by then). Otherwise they wait for the read
    /// that will land.
    pub fn finish_refresh(
        &mut self,
        root: &Path,
        generation: u64,
        snapshot: Result<LibrarySnapshot, LibraryError>,
    ) -> RefreshFinish {
        // Only the read being reported leaves the books. One the library
        // forgot (closed, maybe mounted again since) is unknown here and
        // must not touch the current mount's state; one that outlived a
        // relocation is attributed to the library's current path.
        let known = self.refresh_in_flight.remove(&generation);
        let last_in_flight = known.is_some() && !self.refresh_in_flight(&known_or(&known, root));
        let root_buf = known_or(&known, root);
        let root = root_buf.as_path();
        let mounted = self.library_at(root).is_some();
        let latest = mounted && self.refresh_generations.get(root) == Some(&generation);
        // A failed read here is a failed table listing: the same rule as a
        // failed load, so a delete does not trust the stale rows (#1845).
        if latest && snapshot.is_err() {
            self.mark_tables_not_listed(root);
        }
        let applied = latest.then(|| snapshot.map(|snapshot| self.apply_snapshot(root, snapshot)));
        let follow_ups = if mounted && (latest || last_in_flight) {
            self.pending_follow_ups.remove(root).unwrap_or_default()
        } else {
            Vec::new()
        };
        RefreshFinish {
            root: root_buf,
            applied,
            follow_ups,
        }
    }

    /// Show a row the adapter just saved, ahead of the re-read that is on its
    /// way: the cached row is replaced and carries the new base `revision`.
    /// A row or table the cache does not hold is left alone — the re-read
    /// brings it.
    pub fn patch_cached_row(
        &mut self,
        root: &Path,
        table: &str,
        mut row: ComponentRow,
        revision: Option<u64>,
    ) {
        row.server_revision = revision;
        self.replace_cached_row(root, table, row);
    }

    /// Show the row a write stored, ahead of the re-read: the cached row is
    /// replaced whole, revision included, so the copy and its revision
    /// always describe the same stored row.
    pub fn replace_cached_row(&mut self, root: &Path, table: &str, row: ComponentRow) {
        self.touch_data();
        let cached = self
            .library_at_mut(root)
            .and_then(|lib| lib.tables.get_mut(table))
            .and_then(|rows| rows.iter_mut().find(|r| r.row_id == row.row_id));
        if let Some(slot) = cached {
            *slot = row;
        }
    }

    /// The access of `asker` to the open library at `root`.
    pub(crate) fn access_to(
        &self,
        root: &Path,
        asker: &LibraryAsker<'_>,
    ) -> Result<LibraryAccess, LibraryError> {
        self.library_at(root)
            .and_then(|lib| self.mounts.access(lib.library_id, asker))
            .ok_or_else(|| LibraryError::NotFound(root.display().to_string()))
    }

    /// The access of `asker` to write the open library at `root`, admitted
    /// with `claim` where there is one. `None` when none is open there.
    pub(crate) fn access_to_write(
        &self,
        root: &Path,
        asker: &LibraryAsker<'_>,
        claim: Option<&SaveClaim>,
    ) -> Option<LibraryAccess> {
        let library_id = self.library_at(root)?.library_id;
        self.mounts.access_to_write(library_id, asker, claim)
    }

    fn next_refresh_generation(&mut self, root: &Path) -> u64 {
        self.refresh_generation_counter += 1;
        let generation = self.refresh_generation_counter;
        self.refresh_generations
            .insert(root.to_path_buf(), generation);
        generation
    }

    fn mark_tables_not_listed(&mut self, root: &Path) {
        if let Some(lib) = self.library_at_mut(root) {
            lib.dangling.tables_not_listed = true;
        }
    }

    fn apply_snapshot(&mut self, root: &Path, snapshot: LibrarySnapshot) {
        self.touch_data();
        self.clock = chrono::Utc::now();
        if let Some(lib) = self.library_at_mut(root) {
            let commits = snapshot.commits.clone();
            lib.fill(snapshot);
            let library_id = lib.library_id;
            // The re-read listing follows a save or an external edit: the
            // row thumbnails of this library are read again (#2631).
            self.components_panel.thumbs.mark_library_stale(library_id);
            if let Some(commits) = commits {
                self.mounts.note_commits(library_id, commits);
            }
        }
        self.sweep_dangling_refs();
        // The library's symbols may have changed on disk.
        self.drift.check_pending = true;
    }
}

fn known_or(known: &Option<PathBuf>, fallback: &Path) -> PathBuf {
    known.clone().unwrap_or_else(|| fallback.to_path_buf())
}
