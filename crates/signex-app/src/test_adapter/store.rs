//! The one recording document store of the tests: every document write goes
//! through the store port as in the app, and lands in the test's own
//! [`DocumentWrites`]. It compares each write with what it expects to find,
//! and binds any folder, one that is not there included, so a test can save
//! documents it only holds in memory.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use signex_io::{
    BindEpoch, BindOutcome, ChangeOutcome, DocumentStore, DocumentWrite, EffectScope, Failure,
    ListOutcome, Made, OperationOutcome, ReadOutcome, RemoveEntry, Reply, RetargetEntry,
    StoreCapabilities, StoreKey, StoreRoots, VersionToken, WriteOutcome,
};

use crate::app::{ProjectId, Signex, TabKind};
use crate::configure::native::{headless_ports, native_ports};
use crate::persist::ContentHash;
use crate::task_driver::TaskDriver;

/// Where the document writes of a test land.
pub trait DocumentWrites: Send + Sync {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
}

/// Write the file at `path`, for a test's writes that shall reach the disk.
pub fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    signex_types::atomic_io::atomic_write_existing_dir(path, bytes)
}

/// Install the ports with `writes` behind the document store, and bind what
/// `app` has open. A document opened later is bound as in the app.
pub fn record_saves(app: &mut Signex, writes: Arc<dyn DocumentWrites>) {
    let ports = native_ports()
        .wrap_document_store(|native| Box::new(RecordingStore::new(writes, native)))
        .wrap_store_roots(|native| {
            Box::new(AnyRoots {
                native,
                last: Arc::default(),
            })
        });
    app.configure_ports(ports)
        .expect("the set has every required port");
    bind_open_documents(app);
}

/// Let an app whose documents a test put together in memory save as the real
/// app does: the native ports, the folders of what is open bound, and the
/// sheets, boards and project files on the disk now taken for what was read.
pub fn saves_to_disk(app: &mut Signex) {
    if app.effect_ports.is_none() {
        app.configure_ports(native_ports())
            .expect("the native set has every required port");
    }
    bind_open_documents(app);
    let docs = &mut app.document_state;
    let boards =
        (docs.tabs.iter()).filter(|tab| matches!(tab.kind, TabKind::Pcb | TabKind::Schematic));
    let read: Vec<PathBuf> = (docs.projects.iter().map(|project| &project.path))
        .chain(docs.engines.keys())
        .chain(boards.map(|tab| &tab.path))
        .filter(|path| docs.document_saves.baseline(path).is_none())
        .cloned()
        .collect();
    for path in read {
        if let Ok(bytes) = std::fs::read(&path) {
            let hash = ContentHash::of(&bytes);
            docs.document_saves.set_baseline_from_read(path, hash);
        }
    }
}

/// Install the native ports with `bin` as the place deleted files go. Call it
/// before anything is bound.
#[cfg(test)]
pub(crate) fn deletes_into(app: &mut Signex, bin: crate::io_ports::FakeBin) {
    let bin = crate::io_ports::RecycleBin::Fake(bin);
    app.configure_ports(crate::configure::native::native_ports_binning_into(bin))
        .expect("the native set has every required port");
}

/// Bind the folders of the open projects, and of the open documents that lie
/// in none, as their opens do in an app that has the ports.
pub fn bind_open_documents(app: &mut Signex) {
    let docs = &app.document_state;
    let projects: Vec<(ProjectId, PathBuf)> = (docs.projects.iter())
        .filter(|project| docs.admission.project_root(project.id).is_none())
        .filter_map(|project| Some((project.id, project.path.parent()?.to_path_buf())))
        .collect();
    let loose: Vec<PathBuf> = (docs.tabs.iter().map(|tab| &tab.path))
        .chain(docs.engines.keys())
        .filter(|path| docs.project_owning(path).is_none())
        .cloned()
        .collect();
    let mut driver = TaskDriver::new();
    for (id, folder) in projects {
        let bind = app.bind_project_root(id, &folder);
        driver.settle(app, bind).expect("the bind settles");
    }
    for path in loose {
        app.document_state.want_loose_document(&path);
    }
    let binds = app.sync_loose_folder_binds();
    driver.settle(app, binds).expect("the binds settle");
}

/// Let a headless app save under `run_folder` as `signex-cli` does: the
/// headless ports, and the run's folder bound before anything opens.
pub fn saves_in_run_folder(app: &mut Signex, run_folder: &Path) {
    app.configure_ports(headless_ports())
        .expect("the native set has every required port");
    app.bind_run_roots(run_folder, &[])
        .expect("the run's folder is bound");
}

/// What a key holds after a write its [`DocumentWrites`] did not put on the
/// disk: the bytes, and what the disk held then.
struct Kept {
    bytes: Vec<u8>,
    on_disk: Option<Vec<u8>>,
}

struct RecordingStore {
    writes: Arc<dyn DocumentWrites>,
    kept: Mutex<HashMap<PathBuf, Kept>>,
    /// Runs the path operations, on what is on the disk.
    native: Box<dyn DocumentStore>,
}

impl RecordingStore {
    fn new(writes: Arc<dyn DocumentWrites>, native: Box<dyn DocumentStore>) -> Self {
        Self {
            writes,
            kept: Mutex::default(),
            native,
        }
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<PathBuf, Kept>> {
        (self.kept.lock()).unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The bytes at `path`: the last write, unless the test changed the file
    /// since.
    fn bytes_at(&self, path: &Path) -> Result<Option<Vec<u8>>, Failure> {
        let on_disk = read_disk(path)?;
        let kept = self.kept();
        let kept = kept.get(path).filter(|kept| kept.on_disk == on_disk);
        Ok(kept.map(|kept| kept.bytes.clone()).or(on_disk))
    }

    fn land(&self, write: &DocumentWrite) -> Result<WriteOutcome, Failure> {
        let path = path_of(&write.key);
        let observed = self.bytes_at(&path)?.map(|bytes| version_of(&bytes));
        if !write.expect.admits(observed.as_ref()) {
            return Ok(WriteOutcome::ExpectationFailed { observed });
        }
        (self.writes.write(&path, &write.bytes)).map_err(|error| Failure::Io(error.to_string()))?;
        let kept = Kept {
            bytes: write.bytes.clone(),
            on_disk: read_disk(&path)?,
        };
        self.kept().insert(path, kept);
        Ok(WriteOutcome::Written {
            version: version_of(&write.bytes),
        })
    }
}

impl DocumentStore for RecordingStore {
    fn capabilities(&self) -> StoreCapabilities {
        StoreCapabilities::default().with_version_tokens(true)
    }

    fn write(&self, _scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>) {
        reply.send(self.land(&write).unwrap_or_else(WriteOutcome::Failed));
    }

    fn read(&self, _scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>) {
        let bytes = self.bytes_at(&path_of(&key));
        reply.send(bytes.and_then(|bytes| bytes.ok_or(Failure::NotFound)));
    }

    fn list(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ListOutcome>) {
        self.native.list(scope, folder, reply);
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ChangeOutcome>) {
        self.native.make_folder(scope, folder, reply);
    }

    fn take_back(&self, scope: &EffectScope, made: Made, reply: Reply<ChangeOutcome>) {
        self.native.take_back(scope, made, reply);
    }

    fn retarget_entry(
        &self,
        scope: &EffectScope,
        retarget: RetargetEntry,
        reply: Reply<OperationOutcome>,
    ) {
        self.native.retarget_entry(scope, retarget, reply);
    }

    fn remove_entry(
        &self,
        scope: &EffectScope,
        removal: RemoveEntry,
        reply: Reply<OperationOutcome>,
    ) {
        self.native.remove_entry(scope, removal, reply);
    }
}

fn read_disk(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Failure::Io(error.to_string())),
    }
}

/// The native store's token: the hash of the bytes.
fn version_of(bytes: &[u8]) -> VersionToken {
    VersionToken::new(ContentHash::of(bytes).to_raw())
}

/// The path `key` was made from.
fn path_of(key: &StoreKey) -> PathBuf {
    let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
    let mut path = PathBuf::from(text(key.root_bytes()));
    path.extend(key.names().map(text));
    path
}

/// Binds any root: natively where the native store can, so the other native
/// ports reach it, else by name alone.
struct AnyRoots {
    native: Box<dyn StoreRoots>,
    /// The highest epoch answered so far.
    last: Arc<AtomicU64>,
}

impl AnyRoots {
    /// `reply`, with a refusal turned into a bind at an epoch of its own.
    fn bound_anyway(&self, reply: Reply<BindOutcome>) -> Reply<BindOutcome> {
        let last = Arc::clone(&self.last);
        reply.map(move |outcome| {
            if let BindOutcome::Bound { epoch } = outcome {
                last.fetch_max(epoch.get(), Ordering::Relaxed);
                return outcome;
            }
            BindOutcome::Bound {
                epoch: BindEpoch::new(last.fetch_add(1, Ordering::Relaxed) + 1),
            }
        })
    }
}

impl StoreRoots for AnyRoots {
    fn bind(&self, scope: &EffectScope, root: StoreKey, reply: Reply<BindOutcome>) {
        self.native.bind(scope, root, self.bound_anyway(reply));
    }

    fn release(&self, scope: &EffectScope, root: StoreKey, reply: Reply<bool>) {
        self.native.release(scope, root, reply.map(|_| true));
    }

    fn rebind(&self, scope: &EffectScope, from: StoreKey, to: StoreKey, reply: Reply<BindOutcome>) {
        (self.native).rebind(scope, from, to, self.bound_anyway(reply));
    }
}
