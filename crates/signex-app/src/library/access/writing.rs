//! What a [`LibraryAccess`] made for a write or for an edit lock asks the
//! store (docs/architecture/library-writes.md). The caller keeps the order:
//! each write goes under its library's turn.

use signex_library::adapter::CommitOutcome;
use signex_library::ports::{LibraryChange, LibraryWritten, LockAnswer, LockAsk};
use signex_library::{FootprintFile, SymbolFile, picture_asset::PictureFile};

use super::*;

/// Where a library is open in the store, for a job on an edit lock that may
/// outlive the library's handle.
#[derive(Clone)]
pub struct OpenAt {
    ports: LibraryPorts,
    key: StoreKey,
    name: String,
}

impl std::fmt::Debug for LibraryAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LibraryAccess").field(&self.name).finish()
    }
}

impl std::fmt::Debug for OpenAt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("OpenAt").field(&self.name).finish()
    }
}

impl OpenAt {
    pub(crate) fn key(&self) -> &StoreKey {
        &self.key
    }

    /// The access of `asker` to the edit locks of the library.
    pub(crate) fn locks(&self, asker: &LibraryAsker<'_>) -> LibraryAccess {
        self.access(asker.row_lock_stamp(&self.key))
    }

    /// An access that writes nothing and does not hold a rename back.
    fn access(&self, stamp: Stamp) -> LibraryAccess {
        LibraryAccess {
            ports: self.ports.clone(),
            stamp,
            key: self.key.clone(),
            library_id: Uuid::nil(),
            name: self.name.clone(),
            on_server: true,
            read_only: true,
            workflow: WorkflowMode::default(),
            folder: None,
            _reader: Arc::default(),
        }
    }
}

impl LibraryAsker<'_> {
    /// The stamp of the claim a write of `key` was admitted with, or a
    /// library's own where there is none. A library opened before its project
    /// may go by another spelling of its folder than its claim names.
    fn save_stamp(&self, key: &StoreKey, claim: Option<&SaveClaim>) -> Stamp {
        let own = claim.filter(|claim| claim.stamp().is_some_and(|stamp| stamp.holds(key)));
        match own {
            Some(claim) => Stamp::Claimed(claim.clone()),
            None => Stamp::own((self.admission).admit_library_save(&self.subject, key.clone())),
        }
    }

    fn row_lock_stamp(&self, key: &StoreKey) -> Stamp {
        Stamp::own((self.admission).admit_row_lock(&self.subject, key.clone()))
    }
}

impl LibraryMounts {
    /// The access of `asker` to write the open library `library_id`, admitted
    /// with `claim` where there is one.
    pub(crate) fn access_to_write(
        &self,
        library_id: Uuid,
        asker: &LibraryAsker<'_>,
        claim: Option<&SaveClaim>,
    ) -> Option<LibraryAccess> {
        self.access_under(library_id, |key| asker.save_stamp(key, claim))
    }

    /// Where the open library `library_id` is.
    pub(crate) fn open_at(&self, library_id: Uuid) -> Option<OpenAt> {
        let handle = self.get(library_id)?;
        Some(OpenAt {
            ports: handle.ports.clone(),
            key: handle.key.clone(),
            name: handle.library.manifest.library.name.clone(),
        })
    }

    /// Keep the library at `at` open in the store until [`Self::let_go`],
    /// also when it is closed here: a job on its locks is on its way.
    pub(crate) fn keep_open(&mut self, at: &OpenAt) {
        self.preparing(&at.key);
    }

    /// One [`Self::keep_open`] ends.
    pub(crate) fn let_go(&mut self, at: &OpenAt, asker: &LibraryAsker<'_>) {
        self.prepared(&at.key);
        self.release_unused(&at.access(asker.stamp(&at.key)));
    }
}

/// The writes, each the store's one change of that name. A file a commit left
/// out is said in Messages (#1729).
impl LibraryAccess {
    pub(crate) fn is_on_server(&self) -> bool {
        self.on_server
    }

    /// The library's name.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn workflow(&self) -> WorkflowMode {
        self.workflow
    }

    /// The folder that holds its files; `None` on a library server.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Make `change` under `stamp`.
    pub(super) fn write_under(
        &self,
        stamp: &Admitted,
        change: LibraryChange,
        message: &str,
    ) -> Result<LibraryWritten, LibraryError> {
        let request = LibraryRequest::Write {
            library: self.key.clone(),
            change,
            message: message.to_owned(),
        };
        match self.ports.run(stamp, request)? {
            LibraryAnswer::Written { written, held_back } => {
                log_held_back(&self.name, held_back);
                Ok(written)
            }
            _ => Err(other_answer()),
        }
    }

    /// Make `change` under this access's own stamp. The bundled stock library
    /// is open for writing in the store and read-only here.
    fn write(&self, change: LibraryChange, message: &str) -> Result<LibraryWritten, LibraryError> {
        if self.read_only {
            return Err(LibraryError::ReadOnly {
                library: self.name.clone(),
            });
        }
        self.write_under(self.stamp.admitted()?, change, message)
    }

    /// A change that answers nothing but that it was made.
    fn make(&self, change: LibraryChange, message: &str) -> Result<(), LibraryError> {
        match self.write(change, message)? {
            LibraryWritten::Done => Ok(()),
            _ => Err(other_answer()),
        }
    }

    fn commit(&self, change: LibraryChange, message: &str) -> Result<CommitOutcome, LibraryError> {
        match self.write(change, message)? {
            LibraryWritten::Committed(outcome) => Ok(outcome),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn insert_row(
        &self,
        table: &str,
        row: ComponentRow,
        message: &str,
    ) -> Result<(), LibraryError> {
        let (table, row) = (table.to_owned(), Box::new(row));
        self.make(LibraryChange::InsertRow { table, row }, message)
    }

    /// Replace a row still at the revision `row` was read at, with the files
    /// `assets` of the library's folder. Its new revision.
    pub(crate) fn update_row_with_assets(
        &self,
        table: &str,
        row: ComponentRow,
        message: &str,
        assets: &[String],
    ) -> Result<Option<u64>, LibraryError> {
        let change = LibraryChange::UpdateRow {
            table: table.to_owned(),
            row: Box::new(row),
            assets: assets.to_vec(),
        };
        match self.write(change, message)? {
            LibraryWritten::Row(revision) => Ok(revision),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn delete_row(
        &self,
        table: &str,
        row: RowId,
        base: Option<u64>,
        message: &str,
    ) -> Result<(), LibraryError> {
        let at = RowAt {
            table: table.to_owned(),
            row,
        };
        self.make(LibraryChange::DeleteRow { at, base }, message)
    }

    /// Add a new part in one write; a landed part answers what its commit
    /// did (#4193).
    pub(crate) fn insert_part(
        &self,
        table: &str,
        row: ComponentRow,
        symbol: SymbolFile,
        footprint: FootprintFile,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        let change = LibraryChange::InsertPart {
            table: table.to_owned(),
            row: Box::new(row),
            symbol: Box::new(symbol),
            footprint: Box::new(footprint),
        };
        self.commit(change, message)
    }

    pub(crate) fn create_empty_table(
        &self,
        table: &str,
        message: &str,
    ) -> Result<(), LibraryError> {
        self.make(LibraryChange::CreateTable(table.to_owned()), message)
    }

    pub(crate) fn rename_table(
        &self,
        from: &str,
        to: &str,
        message: &str,
    ) -> Result<(), LibraryError> {
        let (from, to) = (from.to_owned(), to.to_owned());
        self.make(LibraryChange::RenameTable { from, to }, message)
    }

    pub(crate) fn delete_empty_table(
        &self,
        table: &str,
        message: &str,
    ) -> Result<(), LibraryError> {
        self.make(LibraryChange::DeleteTable(table.to_owned()), message)
    }

    pub(crate) fn save_symbol(&self, symbol: Symbol, message: &str) -> Result<(), LibraryError> {
        self.make(LibraryChange::SaveSymbol(Box::new(symbol)), message)
    }

    pub(crate) fn save_sim(&self, sim: SimModel, message: &str) -> Result<(), LibraryError> {
        self.make(LibraryChange::SaveSim(Box::new(sim)), message)
    }

    pub(crate) fn store_pictures(
        &self,
        pictures: Vec<PictureFile>,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        self.commit(LibraryChange::StorePictures(pictures), message)
    }

    pub(crate) fn commit_pending(&self, message: &str) -> Result<CommitOutcome, LibraryError> {
        self.commit(LibraryChange::CommitPending, message)
    }

    /// [`Self::commit_state`] with the library it is of, for the message a
    /// job that wrote ends in.
    pub(crate) fn noted_commits(&self) -> Option<(Uuid, CommitState)> {
        Some((self.library_id, self.commit_state()?))
    }

    /// Every row with its table.
    pub(crate) fn iter_rows(&self) -> Result<Vec<(String, ComponentRow)>, LibraryError> {
        match self.one(LibraryQuestion::Rows)? {
            LibraryReply::Rows(rows) => Ok(rows),
            _ => Err(other_answer()),
        }
    }

    /// Do `ask` about a row's edit lock, or list them.
    pub(crate) fn lock(&self, ask: LockAsk) -> Result<LockAnswer, LibraryError> {
        let library = self.key.clone();
        match self.run(LibraryRequest::Lock { library, ask })? {
            LibraryAnswer::Lock(answer) => Ok(answer),
            _ => Err(other_answer()),
        }
    }

    /// Hold the row `at` for this access's write. Whether it is this write's
    /// to give back, with [`Self::end_write_of`]: an editor's lock is not.
    ///
    /// # Errors
    ///
    /// [`LibraryError::Locked`] names the other user that holds it.
    pub(crate) fn hold_for_write(&self, at: &RowAt) -> Result<bool, LibraryError> {
        match self.lock(LockAsk::TakeForWrite(at.clone()))? {
            LockAnswer::Held | LockAnswer::NotThereYet => Ok(true),
            LockAnswer::AlreadyHeld => Ok(false),
            LockAnswer::HeldBy { holder } => Err(LibraryError::Locked {
                holder,
                expires_at: None,
            }),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn end_write_of(&self, at: &RowAt) -> Result<(), LibraryError> {
        self.lock(LockAsk::ReleaseAfterWrite(at.clone())).map(drop)
    }
}
