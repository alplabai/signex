//! In-memory stand-ins for the library slice's ports, for the tests of what
//! drives them. Each keeps its port's contract (`conformance`) and no more:
//! a request it has no memory for is refused by name.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use signex_io::{EffectScope, Reply, StoreKey};
use uuid::Uuid;

use super::{
    ConversionEnd, ConverterFailure, ConverterLine, ConverterRun, CredentialChange, CredentialName,
    CredentialOutcome, CredentialVault, DistributorAnswer, DistributorOutcome, DistributorRequest,
    DistributorService, ForeignConverter, LibraryAnswer, LibraryChange, LibraryOutcome,
    LibraryQuestion, LibraryReply, LibraryRequest, LibraryStore, LibraryWritten, MountAccess,
    MountedLibrary, RowAt, RowsToRefresh,
};
use crate::adapter::{CommitOutcome, LibraryError};
use crate::component::ComponentRow;
use crate::distributor::{
    DistributorAdapter, DistributorError, DistributorPart, DistributorSource, PriceBreak,
    PricingSnapshot,
};
use crate::library_file::LibraryProvenance;
use crate::manifest::Manifest;
use crate::pricing::StoreOutcome;
use crate::pricing_refresh::PricingRefreshReport;

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

fn reaches(scope: &EffectScope, key: &StoreKey, writes: bool) -> bool {
    let confine = scope.confine();
    let roots = if writes {
        confine.write()
    } else {
        confine.read()
    };
    roots.iter().any(|root| key.starts_with(root))
}

/// A `LibraryStore` that keeps rows and files of versionless libraries.
#[derive(Default)]
pub struct MemoryLibraries {
    kept: Mutex<HashMap<StoreKey, Kept>>,
}

struct Kept {
    manifest: Manifest,
    tables: BTreeMap<String, Vec<ComponentRow>>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    revisions: u64,
    open: Option<MountAccess>,
}

impl MemoryLibraries {
    /// Keep an empty library at `library`, not open yet.
    #[must_use]
    pub fn with_library(self, library: StoreKey, manifest: Manifest) -> Self {
        let kept = Kept {
            manifest,
            tables: BTreeMap::new(),
            files: BTreeMap::new(),
            revisions: 0,
            open: None,
        };
        lock(&self.kept).insert(library, kept);
        self
    }

    fn answer(&self, scope: &EffectScope, request: LibraryRequest) -> LibraryOutcome {
        let writes = request.writes();
        if !(request.keys().iter()).all(|key| reaches(scope, key, writes)) {
            return Err(LibraryError::Unauthorized("outside the scope".into()));
        }
        let mut kept = lock(&self.kept);
        match request {
            LibraryRequest::Mount { library, access } => {
                let kept = kept.get_mut(&library).ok_or_else(|| missing("library"))?;
                if kept.open.is_some_and(|open| open != access) {
                    return Err(LibraryError::Conflict("open another way".into()));
                }
                kept.open = Some(access);
                Ok(LibraryAnswer::Mounted(Box::new(MountedLibrary {
                    manifest: kept.manifest.clone(),
                    folder: None,
                    provenance: LibraryProvenance::default(),
                    read_only: access != MountAccess::ReadWrite,
                    on_server: false,
                })))
            }
            LibraryRequest::Release { library } => {
                open(&mut kept, &library)?.open = None;
                Ok(LibraryAnswer::Released {
                    held_back: Vec::new(),
                })
            }
            LibraryRequest::Read { library, questions } => {
                Ok(open(&mut kept, &library)?.answers(&questions))
            }
            LibraryRequest::ReadOnce { library, questions } => {
                let kept = kept.get(&library).ok_or_else(|| missing("library"))?;
                Ok(kept.answers(&questions))
            }
            LibraryRequest::Write {
                library, change, ..
            } => {
                let library = writable(&mut kept, &library)?;
                Ok(LibraryAnswer::Written {
                    written: library.change(change)?,
                    held_back: Vec::new(),
                })
            }
            LibraryRequest::Relocate { from, to } => {
                writable(&mut kept, &from)?;
                if kept.contains_key(&to) {
                    return Err(LibraryError::Conflict("already mounted".into()));
                }
                let moved = kept.remove(&from).ok_or_else(|| missing("library"))?;
                kept.insert(to, moved);
                Ok(LibraryAnswer::Relocated)
            }
            LibraryRequest::Lock { .. } => Err(LibraryError::Backend("no row locks".into())),
        }
    }
}

fn missing(what: &str) -> LibraryError {
    LibraryError::NotFound(what.to_owned())
}

fn open<'k>(
    kept: &'k mut HashMap<StoreKey, Kept>,
    library: &StoreKey,
) -> Result<&'k mut Kept, LibraryError> {
    let found = kept.get_mut(library).filter(|kept| kept.open.is_some());
    found.ok_or_else(|| missing("no library is open there"))
}

fn writable<'k>(
    kept: &'k mut HashMap<StoreKey, Kept>,
    library: &StoreKey,
) -> Result<&'k mut Kept, LibraryError> {
    let kept = open(kept, library)?;
    if kept.open == Some(MountAccess::ReadWrite) {
        return Ok(kept);
    }
    Err(LibraryError::ReadOnly {
        library: kept.manifest.library.name.clone(),
    })
}

impl Kept {
    fn answers(&self, questions: &[LibraryQuestion]) -> LibraryAnswer {
        LibraryAnswer::Read(questions.iter().map(|asked| self.ask(asked)).collect())
    }

    fn ask(&self, asked: &LibraryQuestion) -> Result<LibraryReply, LibraryError> {
        let table = |name: &String| self.tables.get(name).ok_or_else(|| missing(name));
        Ok(match asked {
            LibraryQuestion::Tables => LibraryReply::Tables(self.tables.keys().cloned().collect()),
            LibraryQuestion::Table(name) => LibraryReply::Table(table(name)?.clone()),
            LibraryQuestion::Row(at) => {
                let row = table(&at.table)?.iter().find(|row| is_at(row, at));
                LibraryReply::Row(Box::new(row.cloned().ok_or_else(|| missing("row"))?))
            }
            LibraryQuestion::Rows => {
                let tables = self.tables.iter();
                let rows = tables.flat_map(|(name, rows)| {
                    rows.iter().map(move |row| (name.clone(), row.clone()))
                });
                LibraryReply::Rows(rows.collect())
            }
            LibraryQuestion::Uncommitted => LibraryReply::Uncommitted(None),
            LibraryQuestion::HeldBack => LibraryReply::HeldBack(Vec::new()),
            other => return Err(missing(&format!("the fake keeps no answer to {other:?}"))),
        })
    }

    fn change(&mut self, change: LibraryChange) -> Result<LibraryWritten, LibraryError> {
        self.revisions += 1;
        let revision = Some(self.revisions);
        match change {
            LibraryChange::CreateTable(name) => {
                self.tables.insert(name, Vec::new());
            }
            LibraryChange::InsertRow { table, mut row } => {
                row.server_revision = revision;
                self.tables.entry(table).or_default().push(*row);
            }
            LibraryChange::UpdateRow { table, mut row, .. } => {
                let at = RowAt {
                    table,
                    row: row.row_id.into(),
                };
                let stored = self.stored(&at, row.server_revision)?;
                row.server_revision = revision;
                *stored = *row;
                return Ok(LibraryWritten::Row(revision));
            }
            LibraryChange::DeleteRow { at, base } => {
                self.stored(&at, base)?;
                let rows = self.tables.entry(at.table.clone()).or_default();
                rows.retain(|row| !is_at(row, &at));
            }
            LibraryChange::ReplaceFile { path, read, bytes } => {
                let mut parts = path.components();
                if !parts.all(|part| matches!(part, Component::Normal(_))) {
                    return Err(LibraryError::Backend("not a file of the library".into()));
                }
                let current = self.files.get(&path).cloned();
                if current != read {
                    return Ok(LibraryWritten::FileChanged { current });
                }
                self.files.insert(path, bytes);
            }
            LibraryChange::StorePictures(pictures) => {
                for (file, bytes) in &pictures {
                    let there = self.files.get(Path::new(file));
                    if there.is_some_and(|there| there[..] != bytes[..]) {
                        return Err(LibraryError::Conflict(format!("{file} is another picture")));
                    }
                }
                let stored = pictures
                    .into_iter()
                    .map(|(file, bytes)| (PathBuf::from(file), bytes.to_vec()));
                self.files.extend(stored);
                return Ok(LibraryWritten::Committed(CommitOutcome::NothingToCommit));
            }
            LibraryChange::CommitFile(_) | LibraryChange::CommitPending => {
                return Ok(LibraryWritten::Committed(CommitOutcome::NothingToCommit));
            }
            other => {
                return Err(LibraryError::Backend(format!(
                    "the fake does not make {other:?}"
                )));
            }
        }
        Ok(LibraryWritten::Done)
    }

    /// The stored row `at`, when it is still at revision `base`.
    fn stored(&mut self, at: &RowAt, base: Option<u64>) -> Result<&mut ComponentRow, LibraryError> {
        let rows = self.tables.get_mut(&at.table);
        let row = rows.and_then(|rows| rows.iter_mut().find(|row| is_at(row, at)));
        let row = row.ok_or_else(|| missing("row"))?;
        match (base, row.server_revision) {
            (Some(base), Some(current_revision)) if base != current_revision => {
                Err(LibraryError::RowChanged { current_revision })
            }
            _ => Ok(row),
        }
    }
}

fn is_at(row: &ComponentRow, at: &RowAt) -> bool {
    row.row_id == at.row.as_uuid()
}

impl LibraryStore for MemoryLibraries {
    fn run(&self, scope: &EffectScope, request: LibraryRequest, reply: Reply<LibraryOutcome>) {
        reply.send(self.answer(scope, request));
    }
}

/// A `CredentialVault` a test can look into.
#[derive(Default)]
pub struct MemoryVault {
    kept: Mutex<HashMap<CredentialName, String>>,
}

impl MemoryVault {
    pub fn kept(&self, name: &CredentialName) -> Option<String> {
        lock(&self.kept).get(name).cloned()
    }
}

impl CredentialVault for MemoryVault {
    fn change(
        &self,
        _scope: &EffectScope,
        change: CredentialChange,
        reply: Reply<CredentialOutcome>,
    ) {
        match change {
            CredentialChange::Keep { name, secret } => {
                lock(&self.kept).insert(name, secret.expose().to_owned());
            }
            CredentialChange::Forget(name) => {
                lock(&self.kept).remove(&name);
            }
        }
        reply.send(Ok(()));
    }
}

/// A `DistributorService` that has a price for every one of `rows`, takes
/// the one `key` and signs in `account`.
pub struct MemoryDistributors {
    pub rows: BTreeSet<Uuid>,
    pub key: String,
    pub account: String,
    stored: Mutex<usize>,
}

impl MemoryDistributors {
    pub fn new(rows: BTreeSet<Uuid>, key: &str, account: &str) -> Self {
        Self {
            rows,
            key: key.to_owned(),
            account: account.to_owned(),
            stored: Mutex::default(),
        }
    }

    /// How many prices the refreshes stored.
    pub fn stored(&self) -> usize {
        *lock(&self.stored)
    }

    fn answer(&self, scope: &EffectScope, request: DistributorRequest) -> DistributorOutcome {
        match request {
            DistributorRequest::Refresh {
                library,
                rows,
                cancel,
                ..
            } => {
                if !reaches(scope, &library, true) {
                    return Err("outside the scope".into());
                }
                let considered = match &rows {
                    RowsToRefresh::All => self.rows.len(),
                    RowsToRefresh::Only(ids) => self.rows.intersection(ids).count(),
                };
                let cancelled = cancel.load(Ordering::SeqCst);
                let stored = if cancelled { 0 } else { considered };
                *lock(&self.stored) += stored;
                Ok(DistributorAnswer::Refreshed {
                    report: Box::new(PricingRefreshReport {
                        rows_considered: considered,
                        cancelled,
                        store: StoreOutcome {
                            stored,
                            dropped: Vec::new(),
                        },
                        ..PricingRefreshReport::default()
                    }),
                    held_back: Vec::new(),
                })
            }
            DistributorRequest::TestKey { key, .. } if key.expose() == self.key => {
                Ok(DistributorAnswer::KeyWorks)
            }
            DistributorRequest::TestKey { .. } => Err("the key was refused".into()),
            DistributorRequest::SignIn { cancel, .. } if cancel.load(Ordering::SeqCst) => {
                Ok(DistributorAnswer::Cancelled)
            }
            DistributorRequest::SignIn { .. } => Ok(DistributorAnswer::SignedIn {
                account: self.account.clone(),
            }),
        }
    }
}

impl DistributorService for MemoryDistributors {
    fn run(
        &self,
        scope: &EffectScope,
        request: DistributorRequest,
        reply: Reply<DistributorOutcome>,
    ) {
        reply.send(self.answer(scope, request));
    }
}

/// A Mouser client that has one price for every part and asks nobody.
pub struct OnePrice;

impl DistributorAdapter for OnePrice {
    fn name(&self) -> &'static str {
        "Mouser"
    }

    fn source(&self) -> DistributorSource {
        DistributorSource::Mouser
    }

    fn lookup_by_url(&self, _: &url::Url) -> Result<Option<DistributorPart>, DistributorError> {
        Ok(None)
    }

    fn lookup_by_mpn(&self, _: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        Ok(Vec::new())
    }

    fn supports_pricing(&self) -> bool {
        true
    }

    fn refresh_pricing(&self, _: &DistributorPart) -> Result<PricingSnapshot, DistributorError> {
        let price = PriceBreak {
            qty: 1,
            unit_price: 0.25,
        };
        Ok(PricingSnapshot {
            captured_at: super::conformance::test_time(),
            currency: "EUR".into(),
            stock: Some(7),
            part_number: None,
            lifecycle: None,
            by_distributor: BTreeMap::from([(self.name().to_owned(), vec![price])]),
        })
    }
}

/// A `ForeignConverter` that starts nothing: every run writes `lines` and
/// ends with `end`.
pub struct ScriptedConverter {
    pub lines: Vec<String>,
    pub end: ConversionEnd,
}

impl ForeignConverter for ScriptedConverter {
    fn convert(
        &self,
        scope: &EffectScope,
        run: ConverterRun,
        reply: Reply<Result<ConversionEnd, ConverterFailure>>,
    ) {
        if !reaches(scope, &run.output, true) {
            return reply.send(Err(ConverterFailure::OutsideScope));
        }
        if run.cancel.load(Ordering::SeqCst) {
            return reply.send(Err(ConverterFailure::Cancelled));
        }
        for line in &self.lines {
            // A caller that stopped listening still gets the answer.
            let line = ConverterLine::Text(line.clone());
            if run.lines.send(line).is_err() {
                break;
            }
        }
        reply.send(Ok(self.end.clone()));
    }
}
