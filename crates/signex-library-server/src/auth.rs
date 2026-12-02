//! Who is calling: bearer token to user identity.
//!
//! Three sources, combined:
//!
//! * a token file (`SIGNEX_API_TOKENS_FILE`, TOML) with one entry per user
//!   holding the user id, a display name and the SHA-256 of the user's token.
//!   The server stores hashes only;
//! * the legacy single `SIGNEX_API_TOKEN`, which maps to one identity named
//!   `shared`;
//! * neither set: no authentication (loopback development), identity
//!   `anonymous`.
//!
//! [`require_auth`] resolves the presented token to an [`AuthUser`] and stores
//! it as a request extension. Handlers read that extension; nothing the
//! client sends (header or body) names a user.

use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header::AUTHORIZATION};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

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

type TokenHash = [u8; 32];

#[derive(Clone)]
struct Entry {
    user: AuthUser,
    hash: TokenHash,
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

    /// Add the legacy shared token (identity `shared`). An empty token is
    /// ignored.
    pub fn with_shared_token(self, token: &str) -> Self {
        if token.is_empty() {
            return self;
        }
        self.with_entry(Entry {
            user: AuthUser::built_in(SHARED_USER_ID),
            hash: hash_token(token),
        })
    }

    /// Add one user whose token hashes to `token_sha256` (64 hex digits).
    pub fn with_user(
        self,
        user_id: &str,
        display_name: &str,
        token_sha256: &str,
    ) -> anyhow::Result<Self> {
        validate_user(user_id, display_name)?;
        let hash = parse_hash(token_sha256)?;
        Ok(self.with_entry(Entry {
            user: AuthUser {
                user_id: user_id.to_string(),
                display_name: display_name.to_string(),
            },
            hash,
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
        let mut cfg = Self::open();
        if let Some(path) = &file {
            for user in read_token_file(Path::new(path))?.users {
                cfg = cfg.with_user(&user.user_id, &user.display_name, &user.token_sha256)?;
            }
            anyhow::ensure!(
                !cfg.entries.is_empty() || legacy.is_some(),
                "{API_TOKENS_FILE_ENV} ({path}) lists no user; run `add-user` or unset it"
            );
        }
        if let Some(token) = &legacy {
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
        if self.open {
            return Some(AuthUser::built_in(ANONYMOUS_USER_ID));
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
        found.map(|e| e.user.clone())
    }
}

/// Middleware for every protected route: 401 (empty body) without a valid
/// token, otherwise the caller's [`AuthUser`] as a request extension.
pub(crate) async fn require_auth(
    State(auth): State<AuthConfig>,
    mut req: Request,
    next: Next,
) -> Response {
    match auth.authenticate(req.headers().get(AUTHORIZATION)) {
        Some(user) => {
            req.extensions_mut().insert(user);
            next.run(req).await
        }
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

// ── Token file ─────────────────────────────────────────────────────────────

#[derive(Debug, Default, Serialize, Deserialize)]
struct TokenFile {
    #[serde(default)]
    users: Vec<TokenFileUser>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TokenFileUser {
    user_id: String,
    display_name: String,
    token_sha256: String,
}

fn read_token_file(path: &Path) -> anyhow::Result<TokenFile> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading token file {}", path.display()))?;
    let file: TokenFile =
        toml::from_str(&text).with_context(|| format!("parsing token file {}", path.display()))?;
    check_unique(&file)?;
    Ok(file)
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
    validate_user(user_id, display_name)?;
    let mut file = if path.exists() {
        read_token_file(path)?
    } else {
        TokenFile::default()
    };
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

fn write_private_atomic(path: &Path, text: &str) -> anyhow::Result<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = std::path::PathBuf::from(tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts
        .open(&tmp)
        .with_context(|| format!("writing {}", tmp.display()))?;
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))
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
        std::fs::write(&path, dup_id).unwrap();
        assert!(read_token_file(&path).is_err());
        let dup_token = format!(
            "[[users]]\nuser_id = \"a\"\ndisplay_name = \"A\"\ntoken_sha256 = \"{h}\"\n\
             [[users]]\nuser_id = \"b\"\ndisplay_name = \"B\"\ntoken_sha256 = \"{h}\"\n"
        );
        std::fs::write(&path, dup_token).unwrap();
        assert!(read_token_file(&path).is_err());
    }
}
