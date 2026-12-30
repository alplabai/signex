//! Libraries that live on a library server (`mode = database`), as the app
//! mounts them.
//!
//! The open runs on the blocking pool (`mount::prepare_mount`), reads the
//! token from the OS keychain only for a server origin the user confirmed, and
//! mounts the adapter shared so [`DatabaseMounts`] keeps the typed handle a
//! row-lock session needs. A server that does not answer, a keychain entry
//! that is missing or an unconfirmed origin fails the mount with a reason; a
//! Database file never opens as a local copy.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use signex_library::adapters::database::{
    DatabaseAdapter, KeychainReadError, KeychainReader, keychain_account,
};
use signex_library::adapters::open::open_for_read;
use signex_library::distributors::keyring::read_library_token;
use signex_library::manifest::LibraryMode;
use signex_library::{LibraryAdapter, LibraryError, LibraryFile, LibrarySet, SnxlibManifest};
use uuid::Uuid;

/// What a Database open needs from the host: where tokens come from and which
/// server origins the user confirmed.
pub(crate) struct DatabaseOpenEnv<'a> {
    pub keychain: KeychainReader<'a>,
    /// Whether the origin (`scheme://host[:port]`) is confirmed. Asked before
    /// any request, so an unconfirmed origin never sees a token.
    pub trusted: &'a dyn Fn(&str) -> bool,
    /// `Some(origins)` in a headless run (the CLI), which trusts exactly the
    /// origins named on its command line (`--trust-origin`), never one read
    /// from a file. Only such a run may use an `${env:...}` token, and then
    /// only for a trusted origin; a library with no auth needs no trust.
    pub headless_trusted: Option<&'a [String]>,
}

/// The mounted Database libraries by `library_id`, and which server origins
/// the user was already asked about this session.
#[derive(Default)]
pub struct DatabaseMounts {
    typed: HashMap<Uuid, Arc<DatabaseAdapter>>,
    asked: BTreeSet<String>,
    /// The edit locks of the rows open from these libraries.
    pub locks: crate::library::edit_locks::EditLocks,
}

impl DatabaseMounts {
    /// Keep the typed handle of a Database adapter just mounted on the set.
    pub(crate) fn record(&mut self, library_id: Uuid, adapter: Arc<DatabaseAdapter>) {
        self.typed.insert(library_id, adapter);
    }

    /// The Database adapter mounted for `library_id`, if the library is one
    /// and still the mounted one. A handle left behind by a closed library,
    /// or by one replaced under the same id, is not returned.
    pub fn adapter_of(&self, set: &LibrarySet, library_id: Uuid) -> Option<&Arc<DatabaseAdapter>> {
        let typed = self.typed.get(&library_id)?;
        let mounted = set.get_shared(library_id)?;
        std::ptr::addr_eq(Arc::as_ptr(typed), Arc::as_ptr(&mounted)).then_some(typed)
    }

    /// Whether `library_id` is mounted from a library server.
    pub fn is_database(&self, set: &LibrarySet, library_id: Uuid) -> bool {
        self.adapter_of(set, library_id).is_some()
    }

    /// Whether the user should be asked to confirm `origin` now: the first
    /// time it is seen this session and while it stays unconfirmed. A second
    /// library on the same server, or a retry, does not ask again.
    pub fn should_ask_to_confirm(&mut self, origin: &str) -> bool {
        self.asked.insert(origin.to_owned())
    }

    /// The user answered the confirmation for `origin`. Persisting it is
    /// [`persist_confirmed_origin`]; a library that opens afterwards reads it
    /// from there.
    pub fn origin_answered(&mut self, origin: &str) {
        self.asked.remove(origin);
    }
}

/// The server origin of a library URL, spelled as the keychain account binds
/// it (one decision, shared with `keychain_account`).
pub fn origin_of(url: &str) -> Result<String, LibraryError> {
    let account = keychain_account(url, "x")?;
    Ok(account
        .strip_suffix(" x")
        .unwrap_or(account.as_str())
        .to_owned())
}

const UNCONFIRMED_HEAD: &str = "library server ";
const UNCONFIRMED_TAIL: &str = " is not confirmed";

pub(crate) fn unconfirmed_origin_error(origin: &str, path: &Path) -> LibraryError {
    LibraryError::Backend(format!(
        "{UNCONFIRMED_HEAD}{origin}{UNCONFIRMED_TAIL}: {} was not opened and no token was sent; \
         confirm this server before opening a library on it",
        path.display()
    ))
}

/// The origin a mount error says is unconfirmed, for the confirmation prompt.
pub fn unconfirmed_origin_of(error: &LibraryError) -> Option<String> {
    let LibraryError::Backend(text) = error else {
        return None;
    };
    let rest = text.strip_prefix(UNCONFIRMED_HEAD)?;
    let end = rest.find(UNCONFIRMED_TAIL)?;
    Some(rest[..end].to_owned())
}

/// The manifest of the Database library at `path`, or `None` for anything
/// else: a local library, a missing file or an unreadable one. The local open
/// reports those itself, and it refuses a Database file, so a file this cannot
/// read never opens as a local copy either. Blocking file read.
pub(crate) fn database_manifest_at(path: &Path) -> Option<SnxlibManifest> {
    let text = std::fs::read_to_string(path).ok()?;
    let file = LibraryFile::parse(&text).ok()?;
    matches!(file.manifest.mode, LibraryMode::Database { .. }).then_some(file.manifest)
}

/// Refuse a Database library where it would open on the update thread: its
/// server is only asked from the blocking pool.
pub(crate) fn refuse_server_library(path: &Path) -> Result<(), LibraryError> {
    if database_manifest_at(path).is_none() {
        return Ok(());
    }
    Err(LibraryError::Backend(format!(
        "{} belongs to a library server (mode = database) and cannot be opened as a \
         local library; open it through the library server",
        path.display()
    )))
}

/// Refuse before any keychain read or request: a file may take its token only
/// from a keychain entry (bound to the server's origin), or from nowhere. An
/// `${env:...}` reference could hand a confirmed-but-unrelated server whatever
/// secret that variable holds. The variable is never read here, and its name
/// stays out of the message.
fn ensure_openable(
    manifest: &SnxlibManifest,
    path: &Path,
    env: &DatabaseOpenEnv<'_>,
) -> Result<(), LibraryError> {
    let LibraryMode::Database { url, auth } = &manifest.mode else {
        return Ok(());
    };
    if auth.contains("${") {
        if env.headless_trusted.is_none() {
            return Err(LibraryError::Backend(format!(
                "{} takes its library token from an environment variable; Signex opens a \
                 library server from a file only with a keychain entry (@signex-keychain:NAME)",
                path.display()
            )));
        }
        // The file does not choose which variable a headless run reads.
        if !is_library_token_reference(auth) {
            return Err(LibraryError::Backend(format!(
                "{} takes its library token from an environment variable this run does not \
                 read; a headless run reads only {HEADLESS_TOKEN_VAR} and \
                 {HEADLESS_TOKEN_VAR}_<name>",
                path.display()
            )));
        }
    }
    let origin = origin_of(url)?;
    // Whatever the auth: a request is made to the file's server, so a file
    // from a download cannot aim a run at an address of its own choosing.
    if (env.trusted)(&origin) {
        return Ok(());
    }
    Err(match env.headless_trusted {
        Some(trusted) => untrusted_origin_error(&origin, trusted, path),
        None => unconfirmed_origin_error(&origin, path),
    })
}

/// The one variable name (and the prefix of the others) a headless run reads
/// a library token from.
const HEADLESS_TOKEN_VAR: &str = "SIGNEX_LIBRARY_TOKEN";

/// Whether `auth` is exactly `${env:NAME}` with `NAME` one a headless run may
/// read. Compares the name only; nothing is read from the environment.
fn is_library_token_reference(auth: &str) -> bool {
    let Some(name) = auth
        .strip_prefix("${env:")
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    name == HEADLESS_TOKEN_VAR
        || name
            .strip_prefix(HEADLESS_TOKEN_VAR)
            .is_some_and(|rest| rest.starts_with('_') && rest.len() > 1)
}

/// Set once by a headless run that trusts origins named on its command line
/// (`headless::trust_library_origins`); the window never sets it.
static HEADLESS_ORIGIN_TRUST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Turn headless origin trust on for this process.
pub(crate) fn enable_headless_origin_trust() {
    HEADLESS_ORIGIN_TRUST.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// A headless run's refusal: names the library's origin and the origins the
/// run trusts, never a token or the variable a token would come from.
fn untrusted_origin_error(origin: &str, trusted: &[String], path: &Path) -> LibraryError {
    let trusted = if trusted.is_empty() {
        "none".to_owned()
    } else {
        trusted.join(", ")
    };
    LibraryError::Backend(format!(
        "{} names the library server {origin}, which this run does not trust (trusted: \
         {trusted}); it was not opened and no token was sent; pass --trust-origin {origin}",
        path.display()
    ))
}

/// Open the Database library `manifest` names, off the UI thread: the origin
/// must be confirmed, the token comes from the keychain reader, and the server
/// must answer. Blocking network IO.
pub(crate) fn open_database(
    path: &Path,
    manifest: SnxlibManifest,
    env: &DatabaseOpenEnv<'_>,
) -> Result<Arc<DatabaseAdapter>, LibraryError> {
    ensure_openable(&manifest, path, env)?;
    let adapter = DatabaseAdapter::from_snxlib_with_keychain(manifest, env.keychain)?;
    adapter.list_tables().map_err(|e| {
        LibraryError::Backend(format!(
            "library server for {} did not answer: {e}",
            path.display()
        ))
    })?;
    Ok(Arc::new(adapter))
}

/// A fresh read adapter for the library at `path` when it is a Database
/// library, `None` when it is not. The one place the app calls
/// `open_for_read`; the origin check comes first.
pub(crate) fn reopen_database_for_read(
    path: &Path,
    env: &DatabaseOpenEnv<'_>,
) -> Option<Result<Arc<dyn LibraryAdapter>, LibraryError>> {
    let manifest = database_manifest_at(path)?;
    Some(
        ensure_openable(&manifest, path, env)
            .and_then(|()| open_for_read(path, env.keychain, env.trusted)),
    )
}

/// Run `body` with the production environment: the OS keychain and the origins
/// saved in the user's settings. Reads the settings file, so call it on the
/// blocking pool.
pub(crate) fn with_production_env<T>(body: impl FnOnce(&DatabaseOpenEnv<'_>) -> T) -> T {
    let confirmed = crate::fonts::read_confirmed_library_origins();
    // A headless run's config root is a throwaway one the CLI filled from its
    // `--trust-origin` flags alone (`headless::trust_library_origins`), which
    // also sets the flag read here; a config root override alone is not it.
    let headless = HEADLESS_ORIGIN_TRUST
        .load(std::sync::atomic::Ordering::SeqCst)
        .then(|| confirmed.clone());
    let trusted = move |origin: &str| confirmed.iter().any(|known| known == origin);
    let keychain =
        |account: &str| -> Result<String, KeychainReadError> { read_library_token(account) };
    body(&DatabaseOpenEnv {
        keychain: &keychain,
        trusted: &trusted,
        headless_trusted: headless.as_deref(),
    })
}

/// Save `origin` as confirmed in the user's settings, off the UI thread.
/// Returns whether it was saved.
pub async fn persist_confirmed_origin(origin: String) -> bool {
    crate::io_ports::worker::run_job(move || crate::fonts::confirm_library_origin(&origin))
        .await
        .unwrap_or(false)
}
