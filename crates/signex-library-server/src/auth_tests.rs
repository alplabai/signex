//! #3064 items 3 and 7: the caller's identity comes from its token, a token
//! limited to some libraries is refused on the others, and the comparison is
//! the constant-time one.

use std::path::Path;

use axum::body::Body;
use axum::http::{HeaderValue, Request, StatusCode};
use tower::ServiceExt;
use uuid::Uuid;

use super::{AuthConfig, SHARED_USER_ID, read_token_file, token_sha256_hex};

const LIB_A: Uuid = Uuid::from_u128(0xa);
const LIB_B: Uuid = Uuid::from_u128(0xb);

fn bearer(token: &str) -> HeaderValue {
    HeaderValue::from_str(&format!("Bearer {token}")).expect("a header")
}

fn clients() -> AuthConfig {
    AuthConfig::deny_all()
        .with_user("ada", "ada", &token_sha256_hex("token-ada"))
        .expect("ada")
        .with_limited_user(
            "bob",
            "bob",
            &token_sha256_hex("token-bob"),
            Some(vec![LIB_A]),
        )
        .expect("bob")
}

#[test]
fn the_identity_is_the_tokens_user_whatever_the_request_says() {
    let clients = clients();
    let (_, ada) = clients.identify(Some(&bearer("token-ada"))).expect("ada");
    assert_eq!(&*ada.user, "ada");
    let (_, bob) = clients.identify(Some(&bearer("token-bob"))).expect("bob");
    assert_eq!(&*bob.user, "bob");
    assert!(clients.identify(Some(&bearer("token-eve"))).is_none());
    assert!(clients.identify(Some(&bearer("token-ad"))).is_none());
    assert!(clients.identify(None).is_none());
}

#[test]
fn a_token_limited_to_some_libraries_may_use_only_those() {
    let clients = clients();
    let (_, ada) = clients.identify(Some(&bearer("token-ada"))).expect("ada");
    assert!(ada.may_use(LIB_A) && ada.may_use(LIB_B), "every library");
    let (_, bob) = clients.identify(Some(&bearer("token-bob"))).expect("bob");
    assert!(bob.may_use(LIB_A));
    assert!(!bob.may_use(LIB_B));
}

#[test]
fn a_repeated_user_or_token_or_an_empty_one_is_refused() {
    let (x, y) = (token_sha256_hex("x"), token_sha256_hex("y"));
    let user = |id: &str, hash: &str| {
        format!(
            "[[users]]\nuser_id = \"{id}\"\ndisplay_name = \"{id}\"\ntoken_sha256 = \"{hash}\"\n"
        )
    };
    let twice = |a: String, b: String| {
        let (_dir, path) = token_file(&format!("{a}{b}"), 0o600);
        read_token_file(&path).map(|_| ())
    };
    assert!(twice(user("a", &x), user("a", &y)).is_err());
    assert!(twice(user("a", &x), user("b", &x)).is_err());
    assert!(AuthConfig::deny_all().with_user("", "A", &x).is_err());
    assert!(AuthConfig::deny_all().with_user("a", "A", "").is_err());
}

#[test]
fn the_token_file_is_a_list_of_clients_and_nothing_else() {
    let text = format!(
        "[[users]]\nuser_id = \"ada\"\ndisplay_name = \"Ada\"\ntoken_sha256 = \"{}\"\n\
         [[users]]\nuser_id = \"bob\"\ndisplay_name = \"Bob\"\ntoken_sha256 = \"{}\"\n\
         libraries = [\"{LIB_A}\"]\n",
        token_sha256_hex("t1"),
        token_sha256_hex("t2")
    );
    let (_dir, path) = token_file(&text, 0o600);
    assert_eq!(read_token_file(&path).expect("parses").users.len(), 2);
    let clients = from_file(&path).expect("valid");
    let (_, bob) = clients.identify(Some(&bearer("t2"))).expect("bob");
    assert!(!bob.may_use(LIB_B));
    // A field the server does not know (a client-chosen holder) is refused.
    let holder = format!("{}holder = \"x\"\n", one_client());
    let (_dir, path) = token_file(&holder, 0o600);
    assert!(read_token_file(&path).is_err());
    let (_dir, path) = token_file("users = {}\n", 0o600);
    assert!(read_token_file(&path).is_err());
}

#[test]
fn the_debug_form_never_prints_a_token() {
    let (user, identity) = clients().identify(Some(&bearer("token-ada"))).expect("ada");
    let printed = format!("{user:?} {identity:?}");
    assert!(!printed.contains("token-ada"), "{printed}");
}

#[test]
fn the_shared_token_is_the_shared_user() {
    assert_eq!(SHARED_USER_ID, "shared");
}

async fn status(clients: AuthConfig, token: &str, library: Uuid) -> StatusCode {
    let state = crate::AppState::new_sqlite_memory().await.expect("state");
    state.migrate().await.expect("migrate");
    let router = crate::router_with_auth(state, clients);
    let request = Request::get(format!("/tables?library_id={library}"))
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .expect("a request");
    router.oneshot(request).await.expect("served").status()
}

#[tokio::test]
async fn the_router_answers_401_without_a_token_and_403_on_a_library_not_allowed() {
    assert_eq!(status(clients(), "token-bob", LIB_A).await, StatusCode::OK);
    assert_eq!(
        status(clients(), "token-bob", LIB_B).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(status(clients(), "token-ada", LIB_B).await, StatusCode::OK);
    assert_eq!(
        status(clients(), "nobody", LIB_A).await,
        StatusCode::UNAUTHORIZED
    );
}

/// The server's start with the token file at `path` and no shared token.
fn from_file(path: &Path) -> anyhow::Result<AuthConfig> {
    AuthConfig::from_sources(None, Some(path))
}

/// Why the server refuses to start with the token file at `path`.
fn refusal(path: &Path) -> anyhow::Error {
    from_file(path).err().expect("the start is refused")
}

/// Write `text` to a token file with `mode` (unix), in its own folder.
fn token_file(text: &str, mode: u32) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("tokens.toml");
    std::fs::write(&path, text).expect("write the token file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let private = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&path, private).expect("set the mode");
    }
    // The mode is unix-only; elsewhere the file keeps its default.
    #[cfg(not(unix))]
    // ast-grep-ignore: no-binding-silencer
    let _ = mode;
    (dir, path)
}

fn one_client() -> String {
    format!(
        "[[users]]\nuser_id = \"ada\"\ndisplay_name = \"Ada\"\ntoken_sha256 = \"{}\"\n",
        token_sha256_hex("t1")
    )
}

#[test]
fn a_private_token_file_starts_the_server() {
    let (_dir, path) = token_file(&one_client(), 0o600);
    let clients = from_file(&path).expect("starts");
    assert!(clients.identify(Some(&bearer("t1"))).is_some());
}

/// A field the server does not know refuses the start, not only the parse.
#[test]
fn an_unknown_field_in_the_token_file_refuses_the_start() {
    let text = format!("{}holder = \"x\"\n", one_client());
    let (_dir, path) = token_file(&text, 0o600);
    let refused = format!("{:#}", refusal(&path));
    assert!(refused.contains("holder"), "{refused}");
}

/// A value of the wrong type refuses the start, and the error names its
/// place.
#[test]
fn a_wrong_typed_token_hash_is_refused_and_its_place_named() {
    let text = "[[users]]\nuser_id = \"a\"\ndisplay_name = \"A\"\ntoken_sha256 = 918273645\n";
    let (_dir, path) = token_file(text, 0o600);
    let said = format!("{:#}", refusal(&path));
    assert!(said.contains("line 4"), "{said}");
}

/// A raw token pasted into the file by mistake, quoted in a field of the
/// wrong type or unquoted, never shows in the start-up error.
#[test]
fn a_raw_token_in_the_token_file_never_shows_in_the_error() {
    const RAW: &str = "sk-raw-token-918273645";
    for value in [format!("\"{RAW}\""), RAW.to_string()] {
        let text = format!("{}libraries = {value}\n", one_client());
        let (_dir, path) = token_file(&text, 0o600);
        let said = format!("{:#}", refusal(&path));
        assert!(!said.contains(RAW), "{value}: {said}");
        assert!(said.contains("line 5"), "{value}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_token_file_others_may_read_refuses_the_start() {
    for mode in [0o640, 0o604, 0o644, 0o620, 0o602] {
        let (_dir, path) = token_file(&one_client(), mode);
        let refused = refusal(&path);
        assert!(
            refused.to_string().contains("chmod 600"),
            "{mode:o}: {refused}"
        );
    }
    let (_dir, path) = token_file(&one_client(), 0o400);
    assert!(from_file(&path).is_ok(), "read-only to its owner");
}
