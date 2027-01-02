//! #4126: an extension adds a part (symbol file, footprint file, binding
//! row) to a project library as one library write. Each refusal names its
//! reason and leaves the library unchanged on disk; the answer names the
//! files and the new row, and carries the original requester.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::Task;
use signex_i18n_ids::{Translatable, UserText};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    CommitOutcome, ComponentRow, Footprint, FootprintFile, InternalPn, LibraryAdapter,
    LibraryError, Manifest, PrimitiveRef, ReadOnlyAdapter, RowId, Symbol, SymbolFile,
};
use uuid::Uuid;

use super::part::PartWrite;
use super::{
    LibraryPartAdded, NewPart, NewPartRequest, PartCommit, WriteRefused, add_library_part,
};
use crate::app::{Message, Signex};
use crate::extension::{
    EditRequest, Extension, ExtensionHost, ExtensionId, ExtensionMsg, LeaseRefused,
    PermissionClass, Requester,
};
use crate::library::component_preview::test_row;
use crate::library::state::{LibraryDisplaySettings, LibraryState, OpenLibrary};
use crate::library::test_adapters::FailingListingAdapter;
use crate::task_driver::TaskDriver;
use crate::test_adapter::library::as_person;

const TABLE: &str = "R";

/// The replies the parts extension got, with the requester each carried.
type Replies = Arc<Mutex<Vec<(LibraryPartAdded, Requester)>>>;

/// The documents the parts extension's lease hook refuses.
type Held = Arc<Mutex<Vec<PathBuf>>>;

struct Parts {
    replies: Replies,
    held: Held,
}

impl Extension for Parts {
    fn name(&self) -> &str {
        "parts"
    }

    fn document_lease(&self, request: &EditRequest<'_>) -> Result<(), LeaseRefused> {
        let held = self.held.lock().expect("the held documents");
        if held.iter().any(|path| path == request.document) {
            let reason = UserText::new("held by another editor");
            return Err(LeaseRefused::new(Translatable::verbatim(reason)));
        }
        Ok(())
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(reply) = message.payload::<LibraryPartAdded>() {
            let mut replies = self.replies.lock().expect("the replies");
            replies.push((reply.clone(), message.requester()));
        }
        Task::none()
    }
}

fn parts_id() -> ExtensionId {
    ExtensionId::new("parts").expect("a valid name")
}

struct Fixture {
    app: Signex,
    file: PathBuf,
    replies: Replies,
    held: Held,
    _dir: tempfile::TempDir,
}

/// A booted app with the parts extension and one open git library, `Lib`,
/// whose table `R` holds the row `R-1`; `read_only` mounts it read-only.
fn fixture(read_only: bool) -> Fixture {
    fixture_with(read_only, true)
}

/// [`fixture`], its library kept in git or not.
fn fixture_with(read_only: bool, git: bool) -> Fixture {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("a folder");
    let file = dir.path().join("Lib").join("Lib.snxlib");
    let library_id = Uuid::now_v7();
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id,
        library: LibrarySection {
            name: "Lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: git,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(&file, manifest, options).expect("init");
    let mut seed = test_row();
    seed.row_id = Uuid::now_v7();
    seed.internal_pn = InternalPn::new("R-1");
    seed.symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());
    adapter
        .insert_row(TABLE, seed, "seed")
        .expect("the seed row");
    let cached = adapter.read_table(TABLE).expect("the table");
    let (app, _boot) = Signex::new();
    let replies = Replies::default();
    let held = Held::default();
    let parts: Box<dyn Extension> = Box::new(Parts {
        replies: Arc::clone(&replies),
        held: Arc::clone(&held),
    });
    let host = ExtensionHost::install(vec![parts]).expect("the extension installs");
    let mut app = app.with_extensions(host);
    app.library.open_libraries.clear();
    let mounted: Box<dyn LibraryAdapter> = if read_only {
        Box::new(ReadOnlyAdapter::new(Box::new(adapter)))
    } else {
        Box::new(adapter)
    };
    app.library.mount_stub(&file, mounted).expect("mount");
    app.library.open_libraries.push(OpenLibrary {
        root: file.clone(),
        display_name: "Lib".into(),
        library_id,
        tables: std::collections::HashMap::from([(TABLE.to_string(), cached)]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        provenance: Default::default(),
    });
    Fixture {
        app,
        file,
        replies,
        held,
        _dir: dir,
    }
}

impl Fixture {
    /// The library's folder.
    fn root(&self) -> &Path {
        self.file.parent().expect("a folder")
    }

    /// A request for the part `pn` with a fresh symbol and footprint.
    fn request(&self, pn: &str) -> NewPartRequest {
        NewPartRequest {
            library: self.file.clone(),
            table: TABLE.into(),
            part_number: pn.into(),
            class: String::new(),
            description: format!("{pn} from an extension"),
            symbol: SymbolFile::from_symbol(Symbol::empty(format!("{pn} symbol"))),
            footprint: FootprintFile::from_footprint(Footprint::empty(format!("{pn} footprint"))),
        }
    }

    /// Ask for `request` as `requester`'s request and run everything that
    /// follows; the reply and the requester it carried.
    fn add(
        &mut self,
        requester: Requester,
        request: NewPartRequest,
    ) -> (Result<NewPart, WriteRefused>, Requester) {
        let Message::Extension(ask) = add_library_part(&parts_id(), request) else {
            panic!("the ask is an extension message");
        };
        let ask = Message::Extension(ask.with_requester(requester));
        TaskDriver::new()
            .send(&mut self.app, ask)
            .expect("the write settles");
        let replies = self.replies.lock().expect("the replies");
        let (reply, requester) = replies.last().expect("a reply").clone();
        (reply.result, requester)
    }

    /// The library as stored, read by a fresh adapter.
    fn stored(&self) -> LocalGitAdapter {
        LocalGitAdapter::open(&self.file).expect("the library opens")
    }
}

/// Every file and folder of the library but `.git` and the write lock, with
/// the bytes of each file.
fn disk(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a readable folder") {
            let path = entry.expect("an entry").path();
            let rel = path.strip_prefix(root).expect("inside").to_path_buf();
            if rel.starts_with(".git") || signex_library::is_write_lock_file(&path) {
                continue;
            }
            if path.is_dir() {
                found.insert(rel, None);
                stack.push(path);
            } else {
                found.insert(rel, Some(std::fs::read(&path).expect("a readable file")));
            }
        }
    }
    found
}

/// The refusal's text, which names the library file.
fn refusal(fx: &Fixture, result: Result<NewPart, WriteRefused>) -> String {
    let text = result.expect_err("refused").to_string();
    assert!(text.contains(&fx.file.display().to_string()), "{text}");
    text
}

#[test]
fn a_part_lands_in_one_write_and_the_answer_names_its_files_and_row() {
    let mut fx = fixture(false);
    let request = fx.request("U-1");
    let sym = request.symbol.symbols[0].uuid;
    let fp = request.footprint.footprints[0].uuid;
    let (result, requester) = fx.add(Requester::Person, request);

    let part = result.expect("the part lands");
    assert_eq!(requester, Requester::Person);
    assert_eq!(
        (part.table.as_str(), part.part_number.as_str()),
        (TABLE, "U-1")
    );
    assert!(part.symbol_file.is_file(), "{:?}", part.symbol_file);
    assert!(part.footprint_file.is_file(), "{:?}", part.footprint_file);
    assert!(part.symbol_file.starts_with(fx.root()));
    let stored = fx.stored();
    let (table, row) = stored
        .read_row_by_pn(&InternalPn::new("U-1"))
        .expect("the row is stored");
    assert_eq!((table.as_str(), row.row_id), (TABLE, part.row.as_uuid()));
    assert_eq!(row.symbol_ref.uuid, sym);
    assert_eq!(row.footprint_ref.map(|r| r.uuid), Some(fp));
    assert_eq!(row.description, "U-1 from an extension");
    assert_eq!(stored.get_symbol(sym).expect("the symbol").uuid, sym);
    assert_eq!(stored.get_footprint(fp).expect("the footprint").uuid, fp);
}

/// #4193: a normal add answers that its commit was made.
#[test]
fn a_part_that_landed_and_was_committed_says_so() {
    let mut fx = fixture(false);
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    assert_eq!(
        result.expect("the part lands").commit,
        PartCommit::Committed
    );
}

/// A branch-ref lock a crashed git left behind in `root`: every commit
/// fails until it goes.
fn fail_commits(root: &Path) -> PathBuf {
    let git = root.join(".git");
    let head = std::fs::read_to_string(git.join("HEAD")).expect("HEAD");
    let branch = head
        .trim()
        .strip_prefix("ref: ")
        .expect("a branch")
        .to_owned();
    let lock = git.join(format!("{branch}.lock"));
    let file = std::fs::File::create(&lock).expect("the lock");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    file.set_modified(old).expect("an old lock");
    lock
}

/// #4193: an add whose commit fails after the `.snxlib` is written has
/// landed: the reply is a `NewPart` that says it is not committed and why,
/// and its files are listed as uncommitted changes.
#[test]
fn a_part_whose_commit_failed_lands_and_says_it_is_not_committed() {
    let mut fx = fixture(false);
    let lock = fail_commits(fx.root());
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    std::fs::remove_file(lock).expect("the lock goes");

    let part = result.expect("the part lands");
    let PartCommit::NotCommitted { reason } = &part.commit else {
        panic!("said committed: {:?}", part.commit);
    };
    assert!(!reason.is_empty());
    assert!(part.symbol_file.is_file() && part.footprint_file.is_file());
    let pending = fx
        .stored()
        .uncommitted_changes()
        .expect("uncommitted changes");
    let rel = |path: &Path| {
        let rel = path.strip_prefix(fx.root()).expect("inside");
        rel.to_string_lossy().replace('\\', "/")
    };
    for path in [&fx.file, &part.symbol_file, &part.footprint_file] {
        assert!(pending.paths.contains(&rel(path)), "{path:?}: {pending:?}");
    }
}

/// #4193: a library kept in no repository answers its own case, not a
/// failed commit.
#[test]
fn a_part_in_a_library_without_version_history_says_so() {
    let mut fx = fixture_with(false, false);
    assert!(!fx.root().join(".git").exists());
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    let part = result.expect("the part lands");
    assert_eq!(part.commit, PartCommit::NoVersionHistory);
}

#[test]
fn an_existing_part_number_is_refused_and_the_library_is_unchanged() {
    let mut fx = fixture(false);
    let before = disk(fx.root());
    let request = fx.request("R-1");
    let (result, _) = fx.add(Requester::Person, request);
    let text = refusal(&fx, result);
    assert!(text.contains("R-1 is already in table R"), "{text}");
    assert_eq!(disk(fx.root()), before);
    // The same part under a number nobody holds lands.
    let request = fx.request("R-2");
    let (result, _) = fx.add(Requester::Person, request);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn the_stock_library_is_refused_and_the_library_is_unchanged() {
    let mut fx = fixture(false);
    fx.app.library.stock_library = Some(fx.file.clone());
    let before = disk(fx.root());
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    let text = refusal(&fx, result);
    assert!(text.contains("stock library"), "{text}");
    assert_eq!(disk(fx.root()), before);
    // The same library, not the stock one, takes the part.
    fx.app.library.stock_library = None;
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn a_read_only_library_is_refused_and_the_library_is_unchanged() {
    let mut fx = fixture(true);
    let before = disk(fx.root());
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    let text = refusal(&fx, result);
    assert!(text.contains("read-only"), "{text}");
    assert_eq!(disk(fx.root()), before);
}

/// The lease hook is asked about the library before anything is written.
#[test]
fn a_library_a_lease_hook_holds_is_refused_and_unchanged() {
    let mut fx = fixture(false);
    let before = disk(fx.root());
    fx.held.lock().expect("held").push(fx.file.clone());
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    let text = result.expect_err("refused").to_string();
    assert!(text.contains("Lib.snxlib"), "{text}");
    assert!(text.contains("held by another editor"), "{text}");
    assert_eq!(disk(fx.root()), before);
    // Once it is free the same part lands.
    fx.held.lock().expect("held").clear();
    let request = fx.request("U-1");
    let (result, _) = fx.add(Requester::Person, request);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn a_client_let_in_for_edits_is_refused_a_part_and_one_let_in_for_writes_keeps_it() {
    let mut fx = fixture(false);
    let before = disk(fx.root());
    let edits = Requester::CommandClient {
        admitted: PermissionClass::Edit,
    };
    let request = fx.request("U-1");
    let (result, requester) = fx.add(edits, request);
    assert_eq!(requester, edits);
    assert_eq!(
        result,
        Err(WriteRefused::NotPermitted {
            needed: PermissionClass::DiskWrite,
            admitted: PermissionClass::Edit,
        })
    );
    assert_eq!(disk(fx.root()), before);
    let writes = Requester::CommandClient {
        admitted: PermissionClass::DiskWrite,
    };
    let request = fx.request("U-1");
    let (result, requester) = fx.add(writes, request);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(requester, writes);
}

/// A library that takes every part and cannot read a row back: its
/// `read_row` is the trait's refusing default.
struct LandsThenUnreadable {
    inner: FailingListingAdapter,
    landed: Arc<Mutex<usize>>,
}

impl LibraryAdapter for LandsThenUnreadable {
    fn manifest(&self) -> &Manifest {
        self.inner.manifest()
    }

    fn insert_part(
        &self,
        _table: &str,
        _row: ComponentRow,
        _symbol: &SymbolFile,
        _footprint: &FootprintFile,
        _msg: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        *self.landed.lock().expect("the count") += 1;
        Ok(CommitOutcome::Committed)
    }
}

#[test]
fn a_part_that_landed_is_not_refused_when_its_revision_cannot_be_read() {
    let landed = Arc::new(Mutex::new(0));
    let library_id = Uuid::now_v7();
    let adapter = LandsThenUnreadable {
        inner: FailingListingAdapter::new(library_id),
        landed: Arc::clone(&landed),
    };
    let mut state = LibraryState::default();
    state
        .mount_stub(
            &std::env::temp_dir().join("lands.snxlib"),
            Box::new(adapter),
        )
        .expect("mount");
    let library = as_person(|person| state.mounts.access_to_write(library_id, person, None))
        .expect("the library is open");
    let row = test_row();
    let write = PartWrite {
        table: TABLE.into(),
        row_id: RowId::from_uuid(row.row_id),
        row,
        symbol: SymbolFile::from_symbol(Symbol::empty("U-1 symbol")),
        footprint: FootprintFile::from_footprint(Footprint::empty("U-1 footprint")),
        message: "new part U-1".into(),
        commit: Default::default(),
    };
    let written = write.write(&library);
    assert_eq!(*landed.lock().expect("the count"), 1);
    assert!(matches!(written, Ok(None)), "{written:?}");
}
