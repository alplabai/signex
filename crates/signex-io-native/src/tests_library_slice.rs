//! The library slice's native ports: each keeps its port's contract, and the
//! library store keeps the row locks of a library server
//! (docs/architecture/library-writes.md).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use signex_io::StoreKey;
use signex_library::adapters::database::DatabaseAdapter;
use signex_library::adapters::local_git::LibraryInitOptions;
use signex_library::ports::conformance::{
    ask, change, credential_vault_keeps_its_contract, distributor_service_keeps_its_contract,
    library_store_keeps_its_contract, manifest, mount, read, row, scope_of,
};
use signex_library::ports::fakes::OnePrice;
use signex_library::ports::{
    CredentialName, LibraryAnswer, LibraryChange, LibraryQuestion, LibraryReply, LibraryRequest,
    LibraryWritten, LockAnswer, LockAsk, MountAccess, RowAt, Secret,
};
use signex_library::{
    ClientResult, ComponentRow, DistributorSource, FORMAT_TOKEN, LibraryAdapter, LibraryError,
    LibraryMode, LibrarySection, LocalGitAdapter, SnxlibManifest, UsersConfig, WorkflowConfig,
};

use crate::tests::key_in;
use crate::{
    DistributorHost, Keychain, LibraryOpener, NativeDistributors, NativeLibraryStore, NativeVault,
    OpenedLibrary,
};

/// Opens local libraries, or hands out the one server library it holds.
#[derive(Default)]
struct Opener {
    server: Option<Arc<DatabaseAdapter>>,
}

impl LibraryOpener for Opener {
    fn open(&self, path: &Path, access: MountAccess) -> Result<OpenedLibrary, LibraryError> {
        if let Some(server) = &self.server {
            return Ok(OpenedLibrary::Server(Arc::clone(server)));
        }
        let local = match access {
            MountAccess::ReadOnlyWithoutHistory => LocalGitAdapter::open_to_read(path)?,
            MountAccess::ReadWrite | MountAccess::ReadOnly => LocalGitAdapter::open(path)?,
        };
        Ok(OpenedLibrary::Local(Box::new(local)))
    }
}

fn native() -> NativeLibraryStore {
    NativeLibraryStore::new(Box::new(Opener::default()))
}

/// An empty library made in `dir`, its file and its key.
fn library_in(dir: &Path) -> (PathBuf, StoreKey) {
    signex_library::git_identity::test_identity::install();
    let file = dir.join("L").join("L.snxlib");
    let header = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: manifest(LibraryMode::default()).library.library_id,
        library: LibrarySection {
            name: "L".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    LocalGitAdapter::init(&file, header, LibraryInitOptions::default()).expect("a library");
    (file, key_in(dir, &["L", "L.snxlib"]))
}

#[test]
fn the_library_store_keeps_the_contract() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_, library) = library_in(dir.path());

    library_store_keeps_its_contract(&native(), &library);
}

/// The file on disk is what a write leaves, not only what is read back.
#[test]
fn a_written_row_is_in_the_library_file() {
    let dir = tempfile::tempdir().expect("a folder");
    let (file, library) = library_in(dir.path());
    let store = native();
    mount(&store, &library, MountAccess::ReadWrite);

    insert(&store, &library, row("R-77"));

    let text = std::fs::read_to_string(file).expect("the library file");
    assert!(text.contains("R-77"), "{text}");
}

fn insert(store: &NativeLibraryStore, library: &StoreKey, row: ComponentRow) {
    let insert = LibraryChange::InsertRow {
        table: "R".into(),
        row: Box::new(row),
    };
    change(store, library, insert).expect("the row is added");
}

#[test]
fn a_renamed_library_is_followed_and_its_old_name_is_closed() {
    let dir = tempfile::tempdir().expect("a folder");
    let (file, library) = library_in(dir.path());
    let store = native();
    mount(&store, &library, MountAccess::ReadWrite);
    insert(&store, &library, row("R-1"));
    let renamed = file.with_file_name("M.snxlib");
    std::fs::rename(&file, &renamed).expect("renamed");
    let to = key_in(dir.path(), &["L", "M.snxlib"]);
    let follow = LibraryRequest::Relocate {
        from: library.clone(),
        to: to.clone(),
    };

    let scope = scope_of(&key_in(dir.path(), &["L"]));
    let followed = ask(&store, &scope, follow);

    assert!(matches!(followed, Ok(LibraryAnswer::Relocated)));
    insert(&store, &to, row("R-2"));
    let rows = read(&store, &to, vec![LibraryQuestion::Rows]).pop();
    assert!(matches!(rows, Some(Ok(LibraryReply::Rows(rows))) if rows.len() == 2));
    assert!(!file.exists(), "no write went to the old name");
    let old = change(&store, &library, LibraryChange::CommitPending);
    assert!(matches!(old, Err(LibraryError::NotFound(_))), "{old:?}");
}

#[test]
fn a_library_opened_read_only_is_not_moved() {
    let dir = tempfile::tempdir().expect("a folder");
    let (_, library) = library_in(dir.path());
    let store = native();
    mount(&store, &library, MountAccess::ReadOnly);
    let follow = LibraryRequest::Relocate {
        from: library,
        to: key_in(dir.path(), &["L", "M.snxlib"]),
    };

    let refused = ask(&store, &scope_of(&key_in(dir.path(), &["L"])), follow);

    assert!(matches!(refused, Err(LibraryError::ReadOnly { .. })));
}

/// A keychain in memory: no test touches the person's own.
#[derive(Default, Clone)]
struct TestKeychain(Arc<Mutex<HashMap<CredentialName, String>>>);

impl Keychain for TestKeychain {
    fn keep(&self, name: &CredentialName, secret: &str) -> Result<(), String> {
        let mut kept = self.0.lock().expect("lock");
        kept.insert(name.clone(), secret.to_owned());
        Ok(())
    }

    fn forget(&self, name: &CredentialName) -> Result<(), String> {
        self.0.lock().expect("lock").remove(name);
        Ok(())
    }
}

#[test]
fn the_vault_keeps_the_contract() {
    let keychain = TestKeychain::default();
    let vault = NativeVault::new(Box::new(keychain.clone()));

    credential_vault_keeps_its_contract(&vault, &|name| {
        keychain.0.lock().expect("lock").get(name).cloned()
    });
}

/// A host with one distributor that prices everything.
struct Host;

impl DistributorHost for Host {
    fn open(&self, path: &Path) -> Result<LocalGitAdapter, LibraryError> {
        LocalGitAdapter::open(path)
    }

    fn client(&self, _: &str, _: &[DistributorSource]) -> ClientResult {
        Ok(Arc::new(OnePrice))
    }

    fn test_key(&self, _: DistributorSource, key: &Secret) -> Result<(), String> {
        let works = key.expose() == "good";
        works.then_some(()).ok_or_else(|| "refused".to_owned())
    }

    fn sign_in(
        &self,
        _: DistributorSource,
        cancel: Arc<AtomicBool>,
    ) -> Result<Option<String>, String> {
        let cancelled = cancel.load(Ordering::SeqCst);
        Ok((!cancelled).then(|| "DigiKey".to_owned()))
    }
}

#[test]
fn the_distributors_keep_the_contract() {
    let dir = tempfile::tempdir().expect("a folder");
    let (file, library) = library_in(dir.path());
    let store = native();
    mount(&store, &library, MountAccess::ReadWrite);
    insert(&store, &library, row("R-1"));
    let stored = || {
        let written = LocalGitAdapter::open(&file).expect("the library opens");
        written.table_pricing("R").expect("the prices read").len()
    };

    let service = NativeDistributors::new(Box::new(Host));

    distributor_service_keeps_its_contract(&service, &library, "good", &stored);
}

mod row_locks {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};

    use super::*;

    /// What the server answers one request, by its method and by what it is
    /// for, `lock` or `row`.
    type Answers = fn(&str, &str) -> (u16, String);
    type Log = Arc<Mutex<Vec<String>>>;

    const GRANT: &str = r#"{"lock_id":"secret-id","holder":{"display_name":"Me"},
        "expires_at":"2100-01-01T00:00:00Z","ttl_secs":60}"#;
    const ADA_HAS_IT: &str = r#"{"code":"row_locked","holder":{"display_name":"Ada"}}"#;

    /// A library server on a loopback port that locks as `answers` says. The
    /// log holds each request, with `locked` when it named the lock held.
    fn serve(answers: Answers) -> (NativeLibraryStore, StoreKey, Log) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("an address"));
        let log = Log::default();
        let requests = Arc::clone(&log);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.expect("a connection"), answers, &requests);
            }
        });
        let mode = LibraryMode::Database {
            url,
            auth: String::new(),
        };
        let server = DatabaseAdapter::new(manifest(mode)).expect("a client");
        let opener = Opener {
            server: Some(Arc::new(server)),
        };
        let store = NativeLibraryStore::new(Box::new(opener));
        let library = key_in(&std::env::temp_dir(), &["L.snxlib"]);
        assert!(mount(&store, &library, MountAccess::ReadWrite).on_server);
        (store, library, log)
    }

    fn answer(stream: TcpStream, answers: Answers, log: &Log) {
        let mut reader = BufReader::new(stream);
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("a header");
            let line = line.trim_end().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            head.push(line);
        }
        let header = |name: &str| head.iter().find_map(|line| line.strip_prefix(name));
        let length = header("content-length: ").map_or(0, |n| n.parse().expect("a length"));
        reader
            .read_exact(&mut vec![0; length])
            .expect("the whole body");
        let mut words = head[0].split_whitespace();
        let method = words.next().expect("a method");
        let path = words.next().expect("a path").split('?').next();
        let what = if path.is_some_and(|path| path.ends_with("/lock")) {
            "lock"
        } else {
            "row"
        };
        let locked = header("x-signex-lock: ").map_or("", |_| " locked");
        let entry = format!("{method} {what}{locked}");
        log.lock().expect("lock").push(entry);
        let (status, body) = answers(method, what);
        write!(
            reader.get_mut(),
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
             content-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("answered");
    }

    fn seen(log: &Log) -> Vec<String> {
        std::mem::take(&mut *log.lock().expect("lock"))
    }

    fn at() -> RowAt {
        RowAt {
            table: "R".into(),
            row: row("R-1").row_id.into(),
        }
    }

    fn delete(at: &RowAt) -> LibraryChange {
        LibraryChange::DeleteRow {
            at: at.clone(),
            base: None,
        }
    }

    fn lock(
        store: &NativeLibraryStore,
        library: &StoreKey,
        ask_for: LockAsk,
    ) -> Result<LockAnswer, LibraryError> {
        let request = LibraryRequest::Lock {
            library: library.clone(),
            ask: ask_for,
        };
        match ask(store, &scope_of(library), request)? {
            LibraryAnswer::Lock(answer) => Ok(answer),
            other => panic!("a lock answers: {other:?}"),
        }
    }

    fn grants(method: &str, what: &str) -> (u16, String) {
        match (method, what) {
            ("post", "lock") => (200, GRANT.into()),
            _ => (204, String::new()),
        }
    }

    #[test]
    fn a_row_write_locks_the_row_for_itself() {
        let (store, library, log) = serve(grants);

        let written = change(&store, &library, delete(&at()));

        assert_eq!(written.expect("deleted"), LibraryWritten::Done);
        assert_eq!(
            seen(&log),
            ["post lock", "delete row locked", "delete lock locked"]
        );
    }

    #[test]
    fn a_row_held_open_is_written_under_its_own_lock_and_kept() {
        let (store, library, log) = serve(grants);
        let at = at();
        let taken = lock(&store, &library, LockAsk::Take(at.clone()));
        assert_eq!(taken.expect("taken"), LockAnswer::Held);
        let renewed = lock(&store, &library, LockAsk::Renew(at.clone()));
        assert_eq!(renewed.expect("not due yet"), LockAnswer::Held);
        assert_eq!(seen(&log), ["post lock"]);

        change(&store, &library, delete(&at)).expect("written");
        assert_eq!(seen(&log), ["delete row locked"], "the lock is still held");

        let released = lock(&store, &library, LockAsk::Release(at));
        assert_eq!(released.expect("released"), LockAnswer::Released);
        assert_eq!(seen(&log), ["delete lock locked"]);
    }

    #[test]
    fn a_lock_given_up_with_a_write_is_not_released_twice() {
        let (store, library, log) = serve(grants);
        let at = at();
        lock(&store, &library, LockAsk::Take(at.clone())).expect("taken");
        lock(&store, &library, LockAsk::ReleaseWithNextWrite(at.clone())).expect("marked");
        change(&store, &library, delete(&at)).expect("written");
        assert_eq!(seen(&log), ["post lock", "delete row locked"]);

        let released = lock(&store, &library, LockAsk::Release(at));

        assert_eq!(released.expect("nothing left"), LockAnswer::Released);
        assert_eq!(seen(&log), Vec::<String>::new());
    }

    #[test]
    fn a_row_another_user_holds_is_not_written_and_names_the_holder() {
        let (store, library, log) = serve(|_, _| (423, ADA_HAS_IT.into()));
        let at = at();

        let taken = lock(&store, &library, LockAsk::Take(at.clone()));
        let written = change(&store, &library, delete(&at));

        let holder = "Ada".to_owned();
        assert_eq!(taken.expect("answered"), LockAnswer::HeldBy { holder });
        assert!(
            matches!(&written, Err(LibraryError::Locked { holder, .. }) if holder == "Ada"),
            "{written:?}"
        );
        assert_eq!(seen(&log), ["post lock", "post lock"], "no write was sent");
    }

    /// The server will not lock a row it has: that write is never sent
    /// without the lock.
    #[test]
    fn a_row_the_server_has_but_will_not_lock_is_not_written() {
        let (store, library, log) = serve(|method, what| match (method, what) {
            ("get", "row") => {
                let row = serde_json::to_string(&row("R-1")).expect("a row as JSON");
                (200, row)
            }
            _ => (404, "{}".into()),
        });

        let refused = change(&store, &library, delete(&at())).expect_err("refused");

        assert!(refused.to_string().contains("could not take the row lock"));
        assert_eq!(seen(&log), ["post lock", "get row"]);
    }
}
