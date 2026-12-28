//! The blocking half of a symbol / footprint container save (#859): the
//! merge into the file on disk, the library commit and the version
//! cascade. Runs on a worker, never on the UI thread.

use super::cascade::{
    self, CascadeTarget, OtherLibrary, SaveLibrary, SavedKind, other_library, same_library_file,
};
use super::container_save::{self, ContainerWrite, SaveOptions};
use super::project_local::ProjectLocalCheck;
use crate::persist::{
    PrimitiveConflict, PrimitiveSaveOutcome, PrimitiveWritten, SaveClaim, WrittenContainer,
};
use signex_library::{FootprintFile, LibraryError, SymbolFile};
use uuid::Uuid;

/// A container as the editor held it when the save began.
pub(super) enum Snapshot {
    Symbol {
        file: SymbolFile,
        baseline: SymbolFile,
        name: String,
        owed: Vec<Uuid>,
        /// The draft opened repaired and this is the person's Save: read the
        /// file on disk leniently so the write replaces it with the repair
        /// (#3129). Every other save reads it strictly and is refused.
        write_repair: bool,
    },
    Footprint {
        file: FootprintFile,
        baseline: FootprintFile,
        name: String,
        owed: Vec<Uuid>,
    },
}

/// One blocking container write. Run it off the UI thread.
pub(super) struct PrimitiveWrite {
    pub path: std::path::PathBuf,
    pub mode: ContainerWrite,
    /// The `.snxlib` of the open library whose directory holds `path`.
    pub mounted_library: Option<std::path::PathBuf>,
    /// `path` spelled under the mounted library's folder, set when the raw
    /// prefix does not hold. Used only if it names the same directory.
    pub mounted_alias: Option<std::path::PathBuf>,
    pub now: chrono::DateTime<chrono::Utc>,
    pub snapshot: Snapshot,
    /// This write's place in the owning library's write order (#893): the
    /// worker waits for it, so the write neither overtakes nor is
    /// overtaken by the library's row writes.
    pub turn: Option<crate::library::writes::Turn>,
    /// The container file's own claim on the save ledger: its slot is held
    /// around the container write alone, never around the cascade, which
    /// takes each library's slot in turn.
    pub claim: SaveClaim,
    /// The other open libraries, each with its place in its write order or
    /// why it may not be written: a row of one of them may use a primitive of
    /// the library saved in, so the cascade moves those rows too (#2004).
    pub others: Vec<CascadeTarget>,
    /// Save As: the file the editor was re-keyed from. Models its library
    /// keeps only in `step/` are embedded before the write (#3107).
    pub origin: Option<std::path::PathBuf>,
    /// The conflict card's Overwrite: replace another writer's change to a
    /// primitive this editor changed too, still merging the rest (#3197).
    pub overwrite_their_changes: bool,
    /// A footprint or symbol of an open project: the library the write goes
    /// through must be one the project lists as project-local (#3835, #4034).
    pub project_local: Option<ProjectLocalCheck>,
}

/// What both container kinds' writes share.
struct WriteContext<'a> {
    library: &'a SaveLibrary,
    /// The `.snxlib` `library` is, reported back as where the write went.
    through: Option<std::path::PathBuf>,
    path: &'a std::path::Path,
    now: chrono::DateTime<chrono::Utc>,
    options: SaveOptions,
    /// See [`PrimitiveWrite::claim`].
    claim: &'a SaveClaim,
    /// The write's place in the owning library's order, when it holds one.
    turn: Option<&'a crate::library::writes::Turn>,
    others: Vec<OtherLibrary<'a>>,
    /// See [`PrimitiveWrite::origin`].
    origin: Option<&'a std::path::Path>,
}

impl PrimitiveWrite {
    /// The file to write and the mounted library to write it through. A
    /// draft held under another spelling of the library's folder is written
    /// at that spelling only when both parents are the same directory on
    /// disk; a case variant on a case-sensitive volume, or `..` after a
    /// symlink, is another folder, and the draft keeps its own file and the
    /// library found from it.
    fn route(&self) -> (std::path::PathBuf, Option<std::path::PathBuf>) {
        let Some(library) = self.mounted_library.clone() else {
            return (self.path.clone(), None);
        };
        let Some(alias) = &self.mounted_alias else {
            return (self.path.clone(), Some(library));
        };
        let same_dir = match (
            self.path.parent().map(std::fs::canonicalize),
            alias.parent().map(std::fs::canonicalize),
        ) {
            (Some(Ok(own)), Some(Ok(mounted))) => own == mounted,
            _ => false,
        };
        if same_dir {
            (alias.clone(), Some(library))
        } else {
            (self.path.clone(), None)
        }
    }

    pub(super) fn run(self) -> Result<PrimitiveSaveOutcome, String> {
        if let Some(turn) = &self.turn {
            turn.wait();
        }
        self.write(&|turn| {
            turn.wait();
            true
        })
    }

    /// [`Self::run`] on the UI thread: gives up when the turn does not come
    /// within `limit`, writing nothing. For the blocking save (tests only).
    #[cfg(test)]
    pub(super) fn run_within(
        self,
        limit: std::time::Duration,
    ) -> Result<PrimitiveSaveOutcome, String> {
        // One deadline for every turn this save waits on, not `limit` each.
        let deadline = std::time::Instant::now() + limit;
        let left = move || deadline.saturating_duration_since(std::time::Instant::now());
        if let Some(turn) = &self.turn
            && !turn.wait_within(left())
        {
            return Err(format!(
                "{}: the library is still busy reading; the save was not made, try again",
                self.path.display()
            ));
        }
        self.write(&|turn| turn.wait_within(left()))
    }

    /// `wait` takes an other library's place in its write order: `false` when
    /// it did not come in time.
    fn write(
        self,
        wait: &dyn Fn(&crate::library::writes::Turn) -> bool,
    ) -> Result<PrimitiveSaveOutcome, String> {
        let (path, mounted) = self.route();
        let located = SaveLibrary::locate(&path, mounted.as_deref());
        // Before the library is opened: opening may write its Git settings.
        if let Some(check) = &self.project_local {
            check.admit(
                located.as_ref().map(|(library, _)| library.as_path()),
                &path,
            )?;
        }
        // Every place in a write order this save holds. The library the
        // write goes through may not be the one the UI thread picked (a
        // nested library that is not mounted, or an alias the worker
        // rejected): its own ledger is the one the cascade records in, and
        // the one picked becomes an other library for the cascade (#1972).
        // An open library this save was refused for is never written, nor
        // opened.
        let picked = self.mounted_library.into_iter().zip(self.turn);
        let mut held: Vec<CascadeTarget> = picked
            .map(|(root, turn)| (root, Ok(turn)))
            .chain(self.others)
            .collect();
        let own = located.as_ref().and_then(|(root, _)| {
            let at = held
                .iter()
                .position(|(held_root, _)| same_library_file(held_root, root))?;
            Some(held.remove(at).1)
        });
        let own_turn = own.transpose()?;
        let library = SaveLibrary::open(located);
        let through = library.root();
        if let Some(turn) = &own_turn
            && !wait(turn)
        {
            return Err(format!(
                "{}: the library is still busy reading; the save was not made, try again",
                path.display()
            ));
        }
        let context = WriteContext {
            library: &library,
            through: through.clone(),
            path: &path,
            now: self.now,
            options: SaveOptions {
                mode: self.mode,
                bump_versions: library.bumps_versions(self.mode),
                write_repair: false,
                overwrite_their_changes: self.overwrite_their_changes,
            },
            claim: &self.claim,
            turn: own_turn.as_ref(),
            others: held
                .iter()
                .map(|target| other_library(target, wait))
                .collect(),
            origin: self.origin.as_deref(),
        };
        let written = match self.snapshot {
            Snapshot::Symbol {
                file,
                baseline,
                name,
                owed,
                write_repair,
            } => write_symbol(&context, file, &baseline, &name, &owed, write_repair),
            Snapshot::Footprint {
                file,
                baseline,
                name,
                owed,
            } => write_footprint(&context, file, &baseline, &name, &owed),
        };
        library.report_held_back();
        // The reason leads: the Messages panel cuts long lines.
        written.map_err(|e| format!("{e} (writing {})", path.display()))
    }
}

fn write_symbol(
    context: &WriteContext<'_>,
    mut file: SymbolFile,
    baseline: &SymbolFile,
    name: &str,
    owed: &[Uuid],
    write_repair: bool,
) -> Result<PrimitiveSaveOutcome, LibraryError> {
    // #4367: a Save As into another library carries the pictures its
    // symbols name, written before the symbols.
    if let Some(origin) = context.origin {
        carry_symbol_pictures(context, origin, &file)?;
    }
    let save = context.claim.hold(|| {
        container_save::save_symbol_container(
            context.library,
            context.path,
            &file,
            baseline,
            context.now,
            SaveOptions {
                write_repair,
                ..context.options
            },
            &format!("save symbol {name}"),
        )
    })?;
    let name_in = |container: &SymbolFile, uuid: Uuid| {
        container.get_symbol(uuid).map(|symbol| symbol.name.clone())
    };
    if save.conflicted {
        return Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict_of(
            &save.merge.overwritten,
            |uuid| name_in(&file, uuid),
            |uuid| name_in(baseline, uuid),
        )));
    }
    report_overwritten(
        context.path,
        &save.merge.overwritten,
        |uuid| name_in(&file, uuid),
        |uuid| name_in(baseline, uuid),
    );
    // Carry the versions the save bumped into the copy, then move the rows
    // that use them onto the new version (#832), after the library lock
    // was released.
    crate::app::symbol_history::apply_symbol_versions(&mut file, &save.versions);
    let outcome = cascade::cascade_after_container_save(
        context.library,
        context.options.mode,
        SavedKind::Symbol,
        &cascade::saved_symbols(&file, &with_owed(&save.merge.changed, owed)),
        context.turn,
        &context.others,
    );
    Ok(PrimitiveSaveOutcome::Written(Box::new(PrimitiveWritten {
        file: WrittenContainer::Symbol(file),
        versions: save.versions,
        commit_message: format!("Save symbol {name}"),
        library: context.through.clone(),
        cascaded_rows: outcome.bumped,
        cascade_owed: outcome.owed,
        cascaded_elsewhere: outcome.bumped_elsewhere,
    })))
}

/// Write the pictures `file`'s symbols name, read beside `origin`, into the
/// library the save writes `context.path` into: through its adapter, or,
/// for a library that is not open, into the folder the file reads its
/// pictures from (docs/SCHEMATIC_IMAGES.md, "Not yet covered"). Every
/// picture is checked before the first is written, so a conflict writes
/// none. Nothing when both files read their pictures from one folder.
fn carry_symbol_pictures(
    context: &WriteContext<'_>,
    origin: &std::path::Path,
    file: &SymbolFile,
) -> Result<(), LibraryError> {
    use crate::library::symbol_pictures::{
        carried_pictures, report_picture_commit, same_picture_folder,
    };
    use signex_library::LibraryAdapter as _;

    if same_picture_folder(origin, context.path) {
        return Ok(());
    }
    let from = crate::app::images::symbol_library_root(origin);
    let pictures = carried_pictures(from, &file.symbols).map_err(LibraryError::Backend)?;
    if pictures.is_empty() {
        return Ok(());
    }
    if let SaveLibrary::Mounted(adapter) | SaveLibrary::Opened(adapter) = context.library {
        let message = format!("store the pictures of {}", context.path.display());
        let outcome = adapter.store_pictures(&pictures, &message)?;
        report_picture_commit(&adapter.manifest().library.name, &outcome);
        return Ok(());
    }
    let to = crate::app::images::symbol_library_root(context.path);
    signex_library::picture_asset::write_folder_pictures(to, &pictures)?;
    Ok(())
}

fn write_footprint(
    context: &WriteContext<'_>,
    mut file: FootprintFile,
    baseline: &FootprintFile,
    name: &str,
    owed: &[Uuid],
) -> Result<PrimitiveSaveOutcome, LibraryError> {
    // #3107: a Save As carries the models the origin library keeps only in
    // `step/`; the target library's `step/` does not hold them.
    if let Some(step_dir) = context.origin.and_then(container_save::step_dir_of_file) {
        file.embed_models_from_step_dir(&step_dir);
    }
    let save = context.claim.hold(|| {
        container_save::save_footprint_container(
            context.library,
            context.path,
            &file,
            baseline,
            context.now,
            context.options,
            &format!("save footprint {name}"),
        )
    })?;
    let name_in = |container: &FootprintFile, uuid: Uuid| {
        container
            .footprints
            .iter()
            .find(|footprint| footprint.uuid == uuid)
            .map(|footprint| footprint.name.clone())
    };
    if save.conflicted {
        return Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict_of(
            &save.merge.overwritten,
            |uuid| name_in(&file, uuid),
            |uuid| name_in(baseline, uuid),
        )));
    }
    report_overwritten(
        context.path,
        &save.merge.overwritten,
        |uuid| name_in(&file, uuid),
        |uuid| name_in(baseline, uuid),
    );
    crate::app::footprint_history::apply_footprint_versions(&mut file, &save.versions);
    // The models the written file holds, those embedded from `step/` too.
    file.models.absorb(&save.models);
    let outcome = cascade::cascade_after_container_save(
        context.library,
        context.options.mode,
        SavedKind::Footprint,
        &cascade::saved_footprints(&file, &with_owed(&save.merge.changed, owed)),
        context.turn,
        &context.others,
    );
    Ok(PrimitiveSaveOutcome::Written(Box::new(PrimitiveWritten {
        file: WrittenContainer::Footprint(file),
        versions: save.versions,
        commit_message: format!("Save footprint {name}"),
        library: context.through.clone(),
        cascaded_rows: outcome.bumped,
        cascade_owed: outcome.owed,
        cascaded_elsewhere: outcome.bumped_elsewhere,
    })))
}

/// The primitives the save changed plus those a failed cascade still owes.
fn with_owed(changed: &[Uuid], owed: &[Uuid]) -> Vec<Uuid> {
    let mut all = changed.to_vec();
    for uuid in owed {
        if !all.contains(uuid) {
            all.push(*uuid);
        }
    }
    all
}

/// The primitives another writer had changed or removed that this editor
/// changed too, by name. One this editor deleted is named from the baseline.
fn conflict_of(
    overwritten: &[Uuid],
    in_file: impl Fn(Uuid) -> Option<String>,
    in_baseline: impl Fn(Uuid) -> Option<String>,
) -> PrimitiveConflict {
    let (mut changed, mut deleted) = (Vec::new(), Vec::new());
    for &uuid in overwritten {
        match in_file(uuid) {
            Some(name) => changed.push(name),
            None => deleted.extend(in_baseline(uuid)),
        }
    }
    PrimitiveConflict { changed, deleted }
}

/// Name the primitives whose on-disk copy another writer had changed and
/// this save replaced.
fn report_overwritten(
    path: &std::path::Path,
    overwritten: &[Uuid],
    in_file: impl Fn(Uuid) -> Option<String>,
    in_baseline: impl Fn(Uuid) -> Option<String>,
) {
    let conflict = conflict_of(overwritten, in_file, in_baseline);
    container_save::report_overwritten(path, &conflict.changed, &conflict.deleted);
}
