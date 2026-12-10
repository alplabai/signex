//! Who is calling: bearer token to user identity.
//!
//! Three sources, combined:
//!
//! * a token file (`SIGNEX_API_TOKENS_FILE`, TOML) with one entry per user
//!   holding the user id, a display name, the SHA-256 of the user's token
//!   and, optionally, the library ids the token may use (#3064; absent means
//!   every library). The server stores hashes only;
//! * the legacy single `SIGNEX_API_TOKEN`, which maps to one identity named
//!   `shared`, for every library;
//! * neither set: no authentication (loopback development), identity
//!   `anonymous`.
//!
//! [`require_auth`] resolves the presented token to an [`AuthUser`] and the
//! [`ClientIdentity`] that carries its library scope, and stores both as
//! request extensions. Handlers read them; nothing the client sends (header
//! or body) names a user. A request whose `library_id` (query or body) its
//! token may not use answers 403 ([`authorize`]), and such a token must name
//! a library to list primitives ([`authorize_listing`]).

use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use axum::Extension;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header::AUTHORIZATION};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::routes::error::ApiError;

/// Env var holding the legacy single bearer token (identity `shared`).
pub const API_TOKEN_ENV: &str = "SIGNEX_API_TOKEN";

/// Env var naming the per-user token file.
pub const API_TOKENS_FILE_ENV: &str = "SIGNEX_API_TOKENS_FILE";

/// Identity of every holder of the legacy single token.
pub const SHARED_USER_ID: &str = "shared";

/// Identity when the server runs with no authentication at all.
pub const ANONYMOUS_USER_ID: &str = "anonymous";

/// A user id the token file may not use: these name the two built-in
/// identities.
const RESERVED_USER_IDS: [&str; 2] = [SHARED_USER_ID, ANONYMOUS_USER_ID];

/// The authenticated caller, as a request extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthUser {
    pub user_id: String,
    pub display_name: String,
}

impl AuthUser {
    fn built_in(id: &str) -> Self {
        Self {
            user_id: id.to_string(),
            display_name: id.to_string(),
        }
    }
}

/// The caller's library scope, as the server derived it from the token
/// (#3064). A request extension beside [`AuthUser`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
    pub user: Arc<str>,
    libraries: Option<Arc<[Uuid]>>,
}

impl ClientIdentity {
    /// May this caller use the library `library`?
    pub fn may_use(&self, library: Uuid) -> bool {
        self.libraries
            .as_deref()
            .is_none_or(|allowed| allowed.contains(&library))
    }

    fn of(user: &AuthUser, libraries: Option<&Arc<[Uuid]>>) -> Self {
        Self {
            user: Arc::from(user.user_id.as_str()),
            libraries: libraries.cloned(),
        }
    }
}

type TokenHash = [u8; 32];

#[derive(Clone)]
struct Entry {
    user: AuthUser,
    hash: TokenHash,
    /// The libraries this token may use; `None` is every library.
    libraries: Option<Arc<[Uuid]>>,
}

/// How requests are authenticated. Cheap to clone.
#[derive(Clone)]
pub struct AuthConfig {
    open: bool,
    entries: Arc<Vec<Entry>>,
}

impl AuthConfig {
    /// No authentication: every request is `anonymous`.
    pub fn open() -> Self {
        Self {
            open: true,
            entries: Arc::new(Vec::new()),
        }
    }

    /// Authentication on, nobody can pass. Used when the configuration could
    /// not be read, so a broken file never falls back to open access.
    pub fn deny_all() -> Self {
        Self {
            open: false,
            entries: Arc::new(Vec::new()),
        }
    }

    /// Add the legacy shared token (identity `shared`, every library). An
    /// empty token is ignored.
    pub fn with_shared_token(self, token: &str) -> Self {
        if token.is_empty() {
            return self;
        }
        self.with_entry(Entry {
            user: AuthUser::built_in(SHARED_USER_ID),
            hash: hash_token(token),
            libraries: None,
        })
    }

    /// Add one user whose token hashes to `token_sha256` (64 hex digits),
    /// for every library.
    pub fn with_user(
        self,
        user_id: &str,
        display_name: &str,
        token_sha256: &str,
    ) -> anyhow::Result<Self> {
        self.with_limited_user(user_id, display_name, token_sha256, None)
    }

    /// [`Self::with_user`] whose token may use only `libraries` (#3064);
    /// `None` is every library.
    pub fn with_limited_user(
        self,
        user_id: &str,
        display_name: &str,
        token_sha256: &str,
        libraries: Option<Vec<Uuid>>,
    ) -> anyhow::Result<Self> {
        validate_user(user_id, display_name)?;
        let hash = parse_hash(token_sha256)?;
        Ok(self.with_entry(Entry {
            user: AuthUser {
                user_id: user_id.to_string(),
                display_name: display_name.to_string(),
            },
            hash,
            libraries: libraries.map(Arc::from),
        }))
    }

    fn with_entry(mut self, entry: Entry) -> Self {
        self.open = false;
        Arc::make_mut(&mut self.entries).push(entry);
        self
    }

    /// Read `SIGNEX_API_TOKENS_FILE` and `SIGNEX_API_TOKEN`. Neither set:
    /// open. A file that cannot be read, or that holds no user while no
    /// legacy token is set, is an error: the caller must not start open.
    pub fn from_env() -> anyhow::Result<Self> {
        let file = std::env::var(API_TOKENS_FILE_ENV)
            .ok()
            .filter(|s| !s.is_empty());
        let legacy = std::env::var(API_TOKEN_ENV).ok().filter(|s| !s.is_empty());
        Self::from_sources(legacy.as_deref(), file.as_deref().map(Path::new))
    }

    /// [`Self::from_env`] from the legacy token and the token file's path.
    pub fn from_sources(legacy: Option<&str>, file: Option<&Path>) -> anyhow::Result<Self> {
        let legacy = legacy.filter(|s| !s.is_empty());
        let mut cfg = Self::open();
        if let Some(path) = file {
            for user in read_token_file(path)?.users {
                cfg = cfg.with_limited_user(
                    &user.user_id,
                    &user.display_name,
                    &user.token_sha256,
                    user.libraries,
                )?;
            }
            anyhow::ensure!(
                !cfg.entries.is_empty() || legacy.is_some(),
                "{API_TOKENS_FILE_ENV} ({}) lists no user; run `add-user` or unset it",
                path.display()
            );
        }
        if let Some(token) = legacy {
            cfg = cfg.with_shared_token(token);
        }
        Ok(cfg)
    }

    /// True when requests are not authenticated at all.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// True when the legacy token is the only credential.
    pub fn is_shared_only(&self) -> bool {
        !self.open
            && self
                .entries
                .iter()
                .all(|e| e.user.user_id == SHARED_USER_ID)
    }

    /// Resolve an `Authorization: Bearer <token>` header. Every stored hash is
    /// compared, in constant time, so the answer does not depend on which
    /// user matched or whether any did.
    pub fn authenticate(&self, header: Option<&HeaderValue>) -> Option<AuthUser> {
        self.identify(header).map(|(user, _)| user)
    }

    /// [`Self::authenticate`] with the caller's library scope (#3064).
    pub fn identify(&self, header: Option<&HeaderValue>) -> Option<(AuthUser, ClientIdentity)> {
        if self.open {
            let user = AuthUser::built_in(ANONYMOUS_USER_ID);
            let identity = ClientIdentity::of(&user, None);
            return Some((user, identity));
        }
        let presented = header?.as_bytes().strip_prefix(b"Bearer ")?;
        if presented.is_empty() {
            return None;
        }
        let mut digest = [0u8; 32];
        digest.copy_from_slice(&Sha256::digest(presented));
        let mut found: Option<&Entry> = None;
        for entry in self.entries.iter() {
            if bool::from(entry.hash.ct_eq(&digest)) {
                found = Some(entry);
            }
        }
        found.map(|e| {
            (
                e.user.clone(),
                ClientIdentity::of(&e.user, e.libraries.as_ref()),
            )
        })
    }
}

/// Middleware for every protected route: 401 (empty body) without a valid
/// token, otherwise the caller's [`AuthUser`] and [`ClientIdentity`] as
/// request extensions. The library check is the handlers' ([`authorize`]):
/// only they hold the decoded `library_id`.
pub(crate) async fn require_auth(
    State(auth): State<AuthConfig>,
    mut req: Request,
    next: Next,
) -> Response {
    match auth.identify(req.headers().get(AUTHORIZATION)) {
        Some((user, identity)) => {
            if req.method() != axum::http::Method::GET {
                tracing::info!(user = %user.user_id, method = %req.method(), path = %req.uri().path());
            }
            req.extensions_mut().insert(user);
            req.extensions_mut().insert(identity);
            next.run(req).await
        }
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// The caller a handler serves: its library scope. Always present behind
/// [`require_auth`]; `None` only on a router built without it, where every
/// library is open.
pub(crate) type Caller = Option<Extension<ClientIdentity>>;

/// Refuse (403) a request on `library` from a caller whose token may not use
/// it. Handlers pass the `library_id` their `Query` or `Json` extractor
/// decoded, so the check sees exactly the value the route then uses.
pub(crate) fn authorize(caller: &Caller, library: Uuid) -> Result<(), ApiError> {
    match caller {
        Some(Extension(identity)) if !identity.may_use(library) => {
            tracing::warn!(user = %identity.user, %library, "refused: library not allowed");
            Err(ApiError::forbidden(format!(
                "this token may not use library {library}"
            )))
        }
        _ => Ok(()),
    }
}

/// [`authorize`] for a list that may span libraries: with no `library` named
/// the list covers every library, so a library-limited token must name one.
pub(crate) fn authorize_listing(caller: &Caller, library: Option<Uuid>) -> Result<(), ApiError> {
    match (caller, library) {
        (_, Some(library)) => authorize(caller, library),
        (Some(Extension(identity)), None) if identity.libraries.is_some() => {
            tracing::warn!(user = %identity.user, "refused: list across every library");
            Err(ApiError::forbidden(
                "this token is limited to some libraries: name one with library_id",
            ))
        }
        _ => Ok(()),
    }
}

// ── Token file ─────────────────────────────────────────────────────────────

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenFile {
    #[serde(default)]
    users: Vec<TokenFileUser>,
}

/// One user of the token file. An unknown field (a client-chosen holder) is
/// refused (#3064).
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenFileUser {
    user_id: String,
    display_name: String,
    token_sha256: String,
    /// The library ids this token may use; absent means every library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    libraries: Option<Vec<Uuid>>,
}

fn read_token_file(path: &Path) -> anyhow::Result<TokenFile> {
    let text = read_private(path)?;
    let file: TokenFile = toml::from_str(&text).map_err(|e| {
        let why = parse_error_without_values(&text, &e);
        anyhow::anyhow!("parsing token file {}: {why}", path.display())
    })?;
    check_unique(&file)?;
    Ok(file)
}

/// A token-file parse error that never echoes the file: `toml`'s own text
/// quotes the source line, and a string it names could be a raw token pasted
/// in by mistake. The place and the message stay, quoted strings elided.
fn parse_error_without_values(text: &str, error: &toml::de::Error) -> String {
    let place = error.span().map_or_else(String::new, |span| {
        let before = text.get(..span.start).unwrap_or(text);
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
        format!("line {line}, column {column}: ")
    });
    let mut message = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for c in error.message().chars() {
        match (quoted, escaped, c) {
            (true, false, '\\') => escaped = true,
            (true, true, _) => escaped = false,
            (_, _, '"') => {
                quoted = !quoted;
                if quoted {
                    message.push_str("\"…\"");
                }
            }
            (true, ..) => {}
            (false, ..) => message.push(c),
        }
    }
    format!("{place}{}", message.trim_end())
}

/// The token file's text. On unix a file its group or other users may read
/// or write is refused (#3064): it names every user and what each may use.
/// Other systems have no such mode to check: the operator keeps the file
/// private (README).
fn read_private(path: &Path) -> anyhow::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .with_context(|| format!("reading token file {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The mode of the file opened, so a swap after the check is not read.
        let mode = file
            .metadata()
            .with_context(|| format!("reading token file {}", path.display()))?
            .permissions()
            .mode()
            & 0o777;
        anyhow::ensure!(
            mode & 0o077 == 0,
            "{API_TOKENS_FILE_ENV}: {}: its group or other users may read or write it \
             (mode {mode:o}); make it private to the server's user (chmod 600)",
            path.display()
        );
    }
    let mut text = String::new();
    file.read_to_string(&mut text)
        .with_context(|| format!("reading token file {}", path.display()))?;
    Ok(text)
}

fn check_unique(file: &TokenFile) -> anyhow::Result<()> {
    for (i, user) in file.users.iter().enumerate() {
        validate_user(&user.user_id, &user.display_name)?;
        let hash =
            parse_hash(&user.token_sha256).with_context(|| format!("user `{}`", user.user_id))?;
        for other in &file.users[..i] {
            anyhow::ensure!(
                other.user_id != user.user_id,
                "user `{}` is listed twice",
                user.user_id
            );
            let same = parse_hash(&other.token_sha256).is_ok_and(|h| h == hash);
            anyhow::ensure!(
                !same,
                "users `{}` and `{}` share one token",
                other.user_id,
                user.user_id
            );
        }
    }
    Ok(())
}

fn validate_user(user_id: &str, display_name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(!user_id.trim().is_empty(), "a user id is empty");
    anyhow::ensure!(
        !RESERVED_USER_IDS.contains(&user_id),
        "`{user_id}` names a built-in identity; choose another user id"
    );
    anyhow::ensure!(
        !display_name.trim().is_empty(),
        "user `{user_id}` has an empty display name"
    );
    Ok(())
}

/// Create `user_id` in the token file at `path` (created if missing) and
/// return the new token. The token is not stored, only its hash. The file is
/// replaced atomically and is readable by its owner only.
pub fn add_user(path: &Path, user_id: &str, display_name: &str) -> anyhow::Result<String> {
    add_user_after_read(path, user_id, display_name, || {})
}

/// [`add_user`], calling `after_read` between reading the token file and
/// replacing it: the window a concurrent run must not write into.
fn add_user_after_read(
    path: &Path,
    user_id: &str,
    display_name: &str,
    after_read: impl FnOnce(),
) -> anyhow::Result<String> {
    validate_user(user_id, display_name)?;
    // Held to the rename: two runs at once would each add to the file they
    // read, and the later rename would drop the other's user.
    let _writer = lock_token_file(path)?;
    let mut file = if path.exists() {
        read_token_file(path)?
    } else {
        TokenFile::default()
    };
    after_read();
    anyhow::ensure!(
        file.users.iter().all(|u| u.user_id != user_id),
        "user `{user_id}` already exists in {}",
        path.display()
    );
    let token = generate_token()?;
    file.users.push(TokenFileUser {
        user_id: user_id.to_string(),
        display_name: display_name.to_string(),
        token_sha256: hex(&hash_token(&token)),
        libraries: None,
    });
    let text = toml::to_string(&file).context("encoding token file")?;
    write_private_atomic(path, &text)?;
    Ok(token)
}

/// A fresh token: 256 bits from the OS random source, `snx_` + 64 hex digits.
fn generate_token() -> anyhow::Result<String> {
    let raw = crate::random::random_bytes::<32>().context("no OS randomness for a token")?;
    Ok(format!("snx_{}", hex(&raw)))
}

/// `path` with `suffix` appended to its file name.
fn sibling(path: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    std::path::PathBuf::from(name)
}

/// Lock `<path>.lock` for writing the token file; released when the
/// returned handle drops.
fn lock_token_file(path: &Path) -> anyhow::Result<std::fs::File> {
    let lock_path = sibling(path, ".lock");
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .with_context(|| format!("opening {}", lock_path.display()))?;
    lock.lock()
        .with_context(|| format!("locking {}", lock_path.display()))?;
    Ok(lock)
}

/// Replace `path` with `text`, readable by its owner only: a fresh temp
/// file (never one left behind, whose mode would carry over), synced,
/// renamed over `path`, and the folder synced so the rename survives a crash.
fn write_private_atomic(path: &Path, text: &str) -> anyhow::Result<()> {
    let suffix = crate::random::random_bytes::<8>().context("no OS randomness for a temp name")?;
    let tmp = sibling(path, &format!(".{}.new", hex(&suffix)));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts
        .open(&tmp)
        .with_context(|| format!("writing {}", tmp.display()))?;
    let written = fill_private(&mut out, text)
        .and_then(|()| {
            drop(out);
            std::fs::rename(&tmp, path).map_err(anyhow::Error::from)
        })
        .with_context(|| format!("replacing {}", path.display()));
    if written.is_err()
        && let Err(e) = std::fs::remove_file(&tmp)
    {
        tracing::warn!(error = %e, file = %tmp.display(), "temp token file left behind");
    }
    written?;
    sync_parent(path)
}

/// Write `text` to a fresh file, private to its owner, and sync it.
fn fill_private(out: &mut std::fs::File, text: &str) -> anyhow::Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    {
        // The creation mode is masked by the umask; this sets it exactly.
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    Ok(())
}

/// Sync the folder holding `path`, so a rename into it is durable. Unix
/// only: other systems give no folder handle to sync.
fn sync_parent(path: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::File::open(parent)
            .and_then(|dir| dir.sync_all())
            .with_context(|| format!("syncing {}", parent.display()))?;
    }
    // `path` is read only by the unix branch.
    #[cfg(not(unix))]
    // ast-grep-ignore: no-binding-silencer
    let _ = path;
    Ok(())
}

// ── Hashing ────────────────────────────────────────────────────────────────

fn hash_token(token: &str) -> TokenHash {
    let mut out = [0u8; 32];
    out.copy_from_slice(&Sha256::digest(token.as_bytes()));
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hash a token file stores for `token`.
pub fn token_sha256_hex(token: &str) -> String {
    hex(&hash_token(token))
}

fn parse_hash(hex_text: &str) -> anyhow::Result<TokenHash> {
    let digits = hex_text.trim();
    anyhow::ensure!(
        digits.len() == 64 && digits.bytes().all(|b| b.is_ascii_hexdigit()),
        "token_sha256 must be 64 hex digits"
    );
    let mut out = [0u8; 32];
    for (slot, pair) in out.iter_mut().zip(digits.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair)?;
        *slot = u8::from_str_radix(pair, 16)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bearer(token: &str) -> HeaderValue {
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap()
    }

    /// Write `text` as a token file private to its owner (unix).
    fn write_private(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    #[test]
    fn shared_token_matches_only_the_exact_token() {
        let cfg = AuthConfig::deny_all().with_shared_token("s3cret");
        let user = cfg.authenticate(Some(&bearer("s3cret"))).unwrap();
        assert_eq!(user.user_id, SHARED_USER_ID);
        assert!(cfg.authenticate(Some(&bearer("s3cre"))).is_none());
        assert!(cfg.authenticate(Some(&bearer("s3cret2"))).is_none());
        assert!(cfg.authenticate(Some(&bearer(""))).is_none());
        let bare = HeaderValue::from_static("s3cret");
        assert!(cfg.authenticate(Some(&bare)).is_none());
        let basic = HeaderValue::from_static("Basic s3cret");
        assert!(cfg.authenticate(Some(&basic)).is_none());
        assert!(cfg.authenticate(None).is_none());
    }

    #[test]
    fn each_user_token_resolves_to_its_own_identity() {
        let cfg = AuthConfig::deny_all()
            .with_user("alice", "Alice A.", &token_sha256_hex("ta"))
            .unwrap()
            .with_user("bob", "Bob B.", &token_sha256_hex("tb"))
            .unwrap();
        let alice = cfg.authenticate(Some(&bearer("ta"))).unwrap();
        assert_eq!(
            (alice.user_id.as_str(), alice.display_name.as_str()),
            ("alice", "Alice A.")
        );
        assert_eq!(
            cfg.authenticate(Some(&bearer("tb"))).unwrap().user_id,
            "bob"
        );
        assert!(cfg.authenticate(Some(&bearer("tc"))).is_none());
        assert!(!cfg.is_open() && !cfg.is_shared_only());
    }

    /// #3064: a token limited to some libraries may use only those; an
    /// unlimited one, the shared token and an open server use every library.
    #[test]
    fn a_limited_token_may_use_only_its_libraries() {
        let (lib_a, lib_b) = (Uuid::from_u128(0xa), Uuid::from_u128(0xb));
        let cfg = AuthConfig::deny_all()
            .with_user("ada", "Ada", &token_sha256_hex("ta"))
            .unwrap()
            .with_limited_user("bob", "Bob", &token_sha256_hex("tb"), Some(vec![lib_a]))
            .unwrap()
            .with_shared_token("ts");
        let (_, ada) = cfg.identify(Some(&bearer("ta"))).unwrap();
        assert!(ada.may_use(lib_a) && ada.may_use(lib_b));
        let (bob_user, bob) = cfg.identify(Some(&bearer("tb"))).unwrap();
        assert_eq!(bob_user.user_id, "bob");
        assert_eq!(&*bob.user, "bob");
        assert!(bob.may_use(lib_a) && !bob.may_use(lib_b));
        let (_, shared) = cfg.identify(Some(&bearer("ts"))).unwrap();
        assert!(shared.may_use(lib_b));
        let (_, anonymous) = AuthConfig::open().identify(None).unwrap();
        assert!(anonymous.may_use(lib_b));
    }

    #[test]
    fn open_mode_is_anonymous_and_deny_all_refuses() {
        let user = AuthConfig::open().authenticate(None).unwrap();
        assert_eq!(user.user_id, ANONYMOUS_USER_ID);
        assert!(
            AuthConfig::deny_all()
                .authenticate(Some(&bearer("x")))
                .is_none()
        );
    }

    #[test]
    fn built_in_ids_and_bad_hashes_are_refused() {
        let h = token_sha256_hex("t");
        assert!(AuthConfig::deny_all().with_user("shared", "S", &h).is_err());
        assert!(
            AuthConfig::deny_all()
                .with_user("anonymous", "A", &h)
                .is_err()
        );
        assert!(AuthConfig::deny_all().with_user("u", " ", &h).is_err());
        assert!(AuthConfig::deny_all().with_user("u", "U", "abc").is_err());
        assert!(
            AuthConfig::deny_all()
                .with_user("u", "U", &"zz".repeat(32))
                .is_err()
        );
    }

    #[test]
    fn add_user_stores_only_the_hash_and_the_token_works() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        let token = add_user(&path, "alice", "Alice A.").unwrap();
        let second = add_user(&path, "bob", "Bob B.").unwrap();
        assert_ne!(token, second);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(&token) && !text.contains(&second), "{text}");
        assert!(text.contains(&token_sha256_hex(&token)));
        let file = read_token_file(&path).unwrap();
        assert_eq!(file.users.len(), 2);
        let alice = &file.users[0];
        let cfg = AuthConfig::deny_all()
            .with_user(&alice.user_id, &alice.display_name, &alice.token_sha256)
            .unwrap();
        assert_eq!(
            cfg.authenticate(Some(&bearer(&token))).unwrap().user_id,
            "alice"
        );
        assert!(add_user(&path, "alice", "Again").is_err());
        assert!(add_user(&path, "shared", "S").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_token_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        add_user(&path, "alice", "Alice A.").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "mode {mode:o}");
    }

    /// A temp file a crashed run left behind, readable by others, does not
    /// pass its mode on: the next start would refuse the token file.
    #[cfg(unix)]
    #[test]
    fn a_leftover_temp_file_does_not_pass_its_mode_on() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        let leftover = dir.path().join("tokens.toml.new");
        std::fs::write(&leftover, "stale").unwrap();
        std::fs::set_permissions(&leftover, std::fs::Permissions::from_mode(0o644)).unwrap();
        add_user(&path, "alice", "Alice A.").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "mode {mode:o}");
        assert!(read_token_file(&path).is_ok());
    }

    /// Two `add-user` runs at once both land: while the first sits between
    /// reading the token file and replacing it, the writer lock is held, so
    /// the second waits instead of writing from a copy without its user.
    #[test]
    fn a_second_add_user_waits_for_the_first_to_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        add_user(&path, "alice", "Alice A.").unwrap();
        std::thread::scope(|s| {
            let path = &path;
            let (read_tx, read_rx) = std::sync::mpsc::channel();
            // Dropped on a failed assertion, which releases the first run.
            let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
            let first = s.spawn(move || {
                add_user_after_read(path, "bob", "Bob B.", move || {
                    read_tx.send(()).unwrap();
                    let _ = go_rx.recv();
                })
            });
            read_rx.recv().unwrap();
            let lock = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(sibling(path, ".lock"))
                .unwrap();
            assert!(
                matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
                "the writer lock is free between the first run's read and write"
            );
            let second = s.spawn(move || add_user(path, "carol", "Carol C."));
            go_tx.send(()).unwrap();
            first.join().unwrap().unwrap();
            second.join().unwrap().unwrap();
        });
        let mut got: Vec<String> = read_token_file(&path)
            .unwrap()
            .users
            .into_iter()
            .map(|u| u.user_id)
            .collect();
        got.sort();
        assert_eq!(got, ["alice", "bob", "carol"]);
    }

    /// #3064: a token file its group or other users may read or write
    /// refuses the start; one private to its owner (even read-only) is read.
    #[cfg(unix)]
    #[test]
    fn a_token_file_others_may_read_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        add_user(&path, "alice", "Alice A.").unwrap();
        for mode in [0o640, 0o604, 0o644, 0o620, 0o602] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            let refused = read_token_file(&path).unwrap_err();
            assert!(
                refused.to_string().contains("chmod 600"),
                "{mode:o}: {refused}"
            );
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
        assert!(read_token_file(&path).is_ok(), "read-only to its owner");
    }

    /// #3064: `libraries` limits a user's token; an unknown field (a
    /// client-chosen holder) is refused.
    #[test]
    fn the_token_file_reads_libraries_and_refuses_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        let lib_a = Uuid::from_u128(0xa);
        let h = token_sha256_hex("t");
        write_private(
            &path,
            &format!(
                "[[users]]\nuser_id = \"bob\"\ndisplay_name = \"Bob\"\ntoken_sha256 = \"{h}\"\n\
                 libraries = [\"{lib_a}\"]\n"
            ),
        );
        let file = read_token_file(&path).unwrap();
        assert_eq!(file.users[0].libraries, Some(vec![lib_a]));
        write_private(
            &path,
            &format!(
                "[[users]]\nuser_id = \"a\"\ndisplay_name = \"A\"\ntoken_sha256 = \"{h}\"\n\
                 holder = \"x\"\n"
            ),
        );
        let refused = format!("{:#}", read_token_file(&path).unwrap_err());
        assert!(refused.contains("holder"), "{refused}");
    }

    #[test]
    fn a_token_file_with_a_duplicate_user_or_token_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.toml");
        let h = token_sha256_hex("t");
        let dup_id = format!(
            "[[users]]\nuser_id = \"a\"\ndisplay_name = \"A\"\ntoken_sha256 = \"{h}\"\n\
             [[users]]\nuser_id = \"a\"\ndisplay_name = \"A2\"\ntoken_sha256 = \"{}\"\n",
            token_sha256_hex("u")
        );
        write_private(&path, &dup_id);
        let refused = format!("{:#}", read_token_file(&path).unwrap_err());
        assert!(refused.contains("listed twice"), "{refused}");
        let dup_token = format!(
            "[[users]]\nuser_id = \"a\"\ndisplay_name = \"A\"\ntoken_sha256 = \"{h}\"\n\
             [[users]]\nuser_id = \"b\"\ndisplay_name = \"B\"\ntoken_sha256 = \"{h}\"\n"
        );
        write_private(&path, &dup_token);
        let refused = format!("{:#}", read_token_file(&path).unwrap_err());
        assert!(refused.contains("share one token"), "{refused}");
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod client_tests;

#[cfg(test)]
#[path = "auth_route_tests.rs"]
mod route_tests;
