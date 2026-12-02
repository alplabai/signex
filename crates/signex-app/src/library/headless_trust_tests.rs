//! The CLI's rule for a library on a server (#3425): a headless run sends a
//! token (keychain, `${env:...}` or plain) only to an origin named by
//! `--trust-origin`, matched exactly; an origin read from a file is never
//! trusted; a refusal comes before any request and names both origins, never
//! a token.

use signex_library::LibraryError;

use super::database_mounts::{DatabaseOpenEnv, database_manifest_at, origin_of};
use super::mount::{PreparedMount, prepare_database_mount};
use super::writes::lock_server_tests::{Policy, database_file_with_auth, serve};
use crate::headless::trusted_origin_of;

const SECRET: &str = "env-secret-value-3425";
const VAR: &str = "SIGNEX_LG9_U6_TOKEN";
const ENV_AUTH: &str = "${env:SIGNEX_LG9_U6_TOKEN}";

/// A headless open of the library at `url` with `auth`, trusting `trusted`.
fn open(url: &str, auth: &str, trusted: &[&str]) -> Result<PreparedMount, LibraryError> {
    let dir = tempfile::tempdir().unwrap();
    let (file, _) = database_file_with_auth(dir.path(), url, auth);
    let manifest = database_manifest_at(&file).expect("a Database library file");
    let list: Vec<String> = trusted
        .iter()
        .map(|origin| trusted_origin_of(origin).unwrap())
        .collect();
    let predicate = |origin: &str| list.iter().any(|known| known == origin);
    let env = DatabaseOpenEnv {
        keychain: &|_| Ok("keychain-token".into()),
        trusted: &predicate,
        headless_trusted: Some(&list),
    };
    prepare_database_mount(&file, manifest, &env)
}

fn refused(result: Result<PreparedMount, LibraryError>) -> String {
    let text = result.err().expect("refused").to_string();
    assert!(!text.contains(SECRET), "{text}");
    text
}

#[test]
fn a_file_origin_that_differs_from_trust_origin_is_refused_with_no_request() {
    let (url, log) = serve(Policy::default());
    let text = refused(open(&url, ENV_AUTH, &["http://127.0.0.1:1"]));
    assert!(text.contains(&origin_of(&url).unwrap()), "{text}");
    assert!(text.contains("http://127.0.0.1:1"), "{text}");
    assert!(log.lines().is_empty(), "no request was sent");
}

#[test]
fn a_matching_origin_takes_an_env_token() {
    let (url, log) = serve(Policy::default());
    // SAFETY: a variable only this test reads.
    unsafe { std::env::set_var(VAR, SECRET) };
    let result = open(&url, ENV_AUTH, &[&url]);
    // SAFETY: as above.
    unsafe { std::env::remove_var(VAR) };
    let prepared = result.expect("the library mounts");
    assert_eq!(prepared.entry.display_name, "Shared");
    assert!(!log.lines().is_empty(), "the server was asked");
}

#[test]
fn an_env_token_without_trust_origin_is_refused_with_no_request() {
    let (url, log) = serve(Policy::default());
    let text = refused(open(&url, ENV_AUTH, &[]));
    assert!(text.contains("trusted: none"), "{text}");
    assert!(text.contains("--trust-origin"), "{text}");
    assert!(!text.contains(VAR), "the variable is not named: {text}");
    assert!(log.lines().is_empty());
}

#[test]
fn a_keychain_entry_and_a_plain_token_need_trust_origin_too() {
    let (url, log) = serve(Policy::default());
    refused(open(&url, "@signex-keychain:team", &[]));
    refused(open(&url, "plain-token-in-file", &[]));
    assert!(log.lines().is_empty());
    assert!(open(&url, "@signex-keychain:team", &[&url]).is_ok());
}

#[test]
fn a_library_with_no_auth_needs_no_trust() {
    let (url, log) = serve(Policy::default());
    assert!(open(&url, "", &[]).is_ok());
    assert!(!log.lines().is_empty());
}

#[test]
fn a_port_mismatch_is_refused() {
    let text = refused(open(
        "https://h.example:8443/api",
        ENV_AUTH,
        &["https://h.example"],
    ));
    assert!(text.contains("https://h.example:8443"), "{text}");
    assert!(text.contains("trusted: https://h.example"), "{text}");
}

#[test]
fn trust_origin_spells_an_origin_as_the_keychain_binds_it() {
    assert_eq!(
        trusted_origin_of("https://h.example:443").unwrap(),
        "https://h.example"
    );
    assert_eq!(
        trusted_origin_of("https://h.example/").unwrap(),
        "https://h.example"
    );
    assert_eq!(
        trusted_origin_of("https://h.example:8443").unwrap(),
        "https://h.example:8443"
    );
    for bad in [
        "h.example",
        "https://h.example/api",
        "https://u@h.example",
        "https://h?x",
    ] {
        assert!(trusted_origin_of(bad).is_err(), "{bad}");
    }
}
