use super::*;

#[test]
fn token_over_cleartext_non_loopback_is_refused() {
    assert!(DatabaseAdapter::with_token("http://lib.example.com", "t", "h").is_err());
    assert!(DatabaseAdapter::with_token("http://10.0.0.5:3535", "t", "h").is_err());
    assert!(DatabaseAdapter::with_token("https://lib.example.com", "t", "h").is_ok());
    assert!(DatabaseAdapter::with_token("http://127.0.0.1:3535", "t", "h").is_ok());
    assert!(DatabaseAdapter::with_token("http://localhost:3535", "t", "h").is_ok());
    assert!(DatabaseAdapter::with_token("http://[::1]:3535", "t", "h").is_ok());
    // No credential, nothing to leak.
    assert!(DatabaseAdapter::with_token("http://lib.example.com", "", "h").is_ok());
}

#[test]
fn keychain_sigil_is_rejected_with_the_sigil_error() {
    let manifest = Manifest {
        library: LibraryMeta {
            name: "remote".into(),
            library_id: Uuid::nil(),
            description: None,
        },
        mode: LibraryMode::Database {
            url: "https://lib.example.com".into(),
            auth: "@signex-keychain:x".into(),
        },
        workflow: Default::default(),
        users: Default::default(),
        tables: Vec::new(),
    };
    // #3064: the sigil is resolved through the keychain; one it cannot
    // resolve is refused, and the sigil is never sent as a token.
    let err = DatabaseAdapter::new(manifest.clone()).expect_err("sigil must be refused");
    assert!(err.to_string().contains("not resolved"), "{err}");
    let err =
        DatabaseAdapter::new_with_keychain(manifest.clone(), &|_| Err(KeychainReadError::NotFound))
            .expect_err("sigil must be refused");
    assert!(err.to_string().contains("not resolved"), "{err}");
    let adapter = DatabaseAdapter::new_with_keychain(manifest, &|account| {
        let want = keychain_account("https://lib.example.com", "x").expect("an origin");
        assert_eq!(account, want);
        Ok("from-the-keychain".into())
    })
    .expect("a stored token connects");
    assert_eq!(adapter.token.as_deref(), Some("from-the-keychain"));
}

fn manifest_with_auth(auth: &str) -> Manifest {
    Manifest {
        library: LibraryMeta {
            name: "remote".into(),
            library_id: Uuid::nil(),
            description: None,
        },
        mode: LibraryMode::Database {
            url: "https://lib.example.com".into(),
            auth: auth.into(),
        },
        workflow: Default::default(),
        users: Default::default(),
        tables: Vec::new(),
    }
}

#[test]
fn an_unset_signex_variable_is_an_error_naming_it() {
    let err = DatabaseAdapter::new(manifest_with_auth("${env:SIGNEX_TEST_UNSET_VAR_9F3A}"))
        .expect_err("an unset variable must refuse the connection");
    assert!(
        err.to_string().contains("SIGNEX_TEST_UNSET_VAR_9F3A"),
        "{err}"
    );
}

#[test]
fn a_variable_outside_the_signex_prefix_is_refused_before_it_is_read() {
    let err = DatabaseAdapter::new(manifest_with_auth("${env:HOME}"))
        .expect_err("HOME must not be readable from a manifest");
    assert!(err.to_string().contains("SIGNEX_"), "{err}");
}

/// Fake keychain: one entry of the test server, or a fixed failure.
fn fake_keychain(
    entry: &'static str,
    answer: Result<&'static str, KeychainReadError>,
) -> impl Fn(&str) -> Result<String, KeychainReadError> {
    move |asked| {
        let account = keychain_account("https://lib.example.com", entry).expect("an origin");
        assert_eq!(asked, account, "the adapter asked for the wrong account");
        answer.clone().map(str::to_string)
    }
}

/// #3064: a manifest that names a stored entry but points at another server
/// asks for another account, so the token stored for the first server is
/// never read for the second.
#[test]
fn a_keychain_token_is_bound_to_the_server_it_was_stored_for() {
    let stored = keychain_account("https://lib.example.com", "team-lib").expect("an origin");
    let store = move |asked: &str| {
        if asked == stored {
            Ok("s3cret-token".to_string())
        } else {
            Err(KeychainReadError::NotFound)
        }
    };
    let mut manifest = manifest_with_auth("@signex-keychain:team-lib");
    manifest.mode = LibraryMode::Database {
        url: "https://other.example.net".into(),
        auth: "@signex-keychain:team-lib".into(),
    };
    let err = DatabaseAdapter::new_with_keychain(manifest, &store)
        .expect_err("another server must not get the stored token");
    assert!(!err.to_string().contains("s3cret-token"), "{err}");
    assert_ne!(
        keychain_account("https://lib.example.com:8443", "team-lib").ok(),
        keychain_account("https://lib.example.com", "team-lib").ok(),
        "the port is part of the origin"
    );
}

fn connect_via(
    auth: &str,
    store: impl Fn(&str) -> Result<String, KeychainReadError>,
) -> Result<DatabaseAdapter, LibraryError> {
    DatabaseAdapter::new_with_keychain(manifest_with_auth(auth), &store)
}

#[test]
fn a_keychain_sigil_is_resolved_through_the_injected_store() {
    let store = fake_keychain("team-lib", Ok("s3cret-token"));
    let adapter = connect_via("@signex-keychain:team-lib", store).expect("a stored token resolves");
    assert_eq!(adapter.token.as_deref(), Some("s3cret-token"));
    assert!(!format!("{adapter:?}").contains("s3cret-token"));
}

#[test]
fn a_missing_keychain_entry_refuses_and_names_the_entry() {
    let store = fake_keychain("team-lib", Err(KeychainReadError::NotFound));
    let err =
        connect_via("@signex-keychain:team-lib", store).expect_err("a missing entry must refuse");
    let msg = err.to_string();
    assert!(
        msg.contains("team-lib") && msg.contains("not found"),
        "{msg}"
    );
}

#[test]
fn a_keychain_error_refuses_and_names_the_entry() {
    let store = fake_keychain("team-lib", Err(KeychainReadError::Backend("locked".into())));
    let err =
        connect_via("@signex-keychain:team-lib", store).expect_err("a store error must refuse");
    let msg = err.to_string();
    assert!(msg.contains("team-lib") && msg.contains("locked"), "{msg}");
}

#[test]
fn an_empty_keychain_entry_name_or_token_refuses() {
    let never = |_: &str| -> Result<String, KeychainReadError> {
        panic!("an empty entry name must not reach the store")
    };
    assert!(connect_via("@signex-keychain:", never).is_err());
    let store = fake_keychain("team-lib", Ok(""));
    assert!(connect_via("@signex-keychain:team-lib", store).is_err());
}

#[test]
fn redirect_downgrade_to_cleartext_is_refused() {
    let u = |s: &str| url::Url::parse(s).unwrap();
    assert!(!redirect_hop_allowed(
        &u("http://lib.example.com:8443/x"),
        true
    ));
    assert!(redirect_hop_allowed(
        &u("https://lib.example.com:8443/x"),
        true
    ));
    assert!(redirect_hop_allowed(&u("http://127.0.0.1:3535/x"), true));
}

#[test]
fn tokenless_client_may_follow_same_origin_cleartext_redirect() {
    let u = url::Url::parse("http://lib.example.com/tables/").unwrap();
    assert!(redirect_hop_allowed(&u, false));
    assert!(!redirect_hop_allowed(&u, true));
}

#[test]
fn refusal_error_does_not_leak_userinfo() {
    let err = DatabaseAdapter::with_token("http://alice:hunter2@lib.example.com:8080", "t", "h")
        .expect_err("must refuse");
    let msg = err.to_string();
    assert!(!msg.contains("hunter2") && !msg.contains("alice"), "{msg}");
    assert!(msg.contains("http://lib.example.com:8080"), "{msg}");
}

#[test]
fn keychain_sigil_reported_before_transport_error() {
    let manifest = Manifest {
        library: LibraryMeta {
            name: "remote".into(),
            library_id: Uuid::nil(),
            description: None,
        },
        mode: LibraryMode::Database {
            url: "http://lib.example.com".into(),
            auth: "@signex-keychain:x".into(),
        },
        workflow: Default::default(),
        users: Default::default(),
        tables: Vec::new(),
    };
    let err = DatabaseAdapter::new(manifest.clone()).expect_err("refused");
    assert!(err.to_string().contains("not resolved"), "{err}");
    let err =
        DatabaseAdapter::new_with_keychain(manifest.clone(), &|_| Err(KeychainReadError::NotFound))
            .expect_err("refused");
    assert!(err.to_string().contains("not resolved"), "{err}");
    // A resolved token still meets the transport rule: no cleartext send.
    let err =
        DatabaseAdapter::new_with_keychain(manifest, &|_| Ok("t".into())).expect_err("refused");
    assert!(err.to_string().contains("cleartext"), "{err}");
}

use crate::library_file::{FORMAT_TOKEN, LibrarySection};
use crate::manifest::{UsersConfig, WorkflowConfig};

/// `from_snxlib` mirrors `LocalGitAdapter::init`'s manifest API
/// shape. The DB adapter requires `LibraryMode::Database`; passing
/// the default `LocalGit` mode must fail loudly so a misconfigured
/// project doesn't silently bring up a remote-shaped adapter
/// pointed at nothing.
#[test]
fn from_snxlib_round_trips_database_mode() {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::nil(),
        library: LibrarySection {
            name: "Remote".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::Database {
            url: "https://example.com/api".into(),
            auth: "remote-token".into(),
        },
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let adapter = DatabaseAdapter::from_snxlib(manifest).unwrap();
    assert_eq!(adapter.base_url(), "https://example.com/api");
    assert_eq!(adapter.manifest().library.name, "Remote");
}

#[test]
fn from_snxlib_rejects_non_database_mode() {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::nil(),
        library: LibrarySection {
            name: "OopsLocalGit".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(), // LocalGit — wrong for DB adapter
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    match DatabaseAdapter::from_snxlib(manifest) {
        Err(LibraryError::Backend(_)) => {}
        Err(other) => panic!("expected Backend error, got {other:?}"),
        Ok(_) => panic!("non-database mode should have been rejected"),
    }
}

#[test]
fn with_token_round_trips_url() {
    let adapter =
        DatabaseAdapter::with_token("https://example.com/api/", "secret-bearer", "alice@example")
            .unwrap();
    assert_eq!(adapter.base_url(), "https://example.com/api");
}

#[test]
fn encode_segment_passes_through_unreserved() {
    assert_eq!(
        DatabaseAdapter::encode_segment("Discrete-Passives_v2.0~final"),
        "Discrete-Passives_v2.0~final"
    );
}

#[test]
fn encode_segment_escapes_path_breakers() {
    // Spaces, slashes, query separators, anchors — every byte that
    // could reshape the URL has to come back percent-encoded.
    assert_eq!(
        DatabaseAdapter::encode_segment("Discrete Passives"),
        "Discrete%20Passives"
    );
    assert_eq!(
        DatabaseAdapter::encode_segment("resistors?evil"),
        "resistors%3Fevil"
    );
    assert_eq!(DatabaseAdapter::encode_segment("a/b#c"), "a%2Fb%23c");
}

#[test]
fn encode_segment_handles_utf8() {
    // Multi-byte UTF-8 must escape every byte.
    assert_eq!(DatabaseAdapter::encode_segment("π"), "%CF%80");
}

#[test]
fn pn_uniqueness_is_trimmed_case_sensitive_and_blank_exempt() {
    use super::pn_unique::ensure_pn_free;
    let row = |pn: &str| {
        let mut r = crate::component::tests::fixture_row();
        r.internal_pn = InternalPn::new(pn);
        r
    };
    let a = row("PN-A");
    let rows = vec![("t".to_string(), a.clone())];
    assert!(ensure_pn_free(&rows, "PN-A", None).is_err());
    assert!(ensure_pn_free(&rows, " PN-A ", None).is_err());
    assert!(ensure_pn_free(&rows, "pn-a", None).is_ok());
    assert!(ensure_pn_free(&rows, "  ", None).is_ok());
    assert!(ensure_pn_free(&rows, "PN-A", Some(a.row_id)).is_ok());
}

fn snxlib_with_auth(auth: &str) -> SnxlibManifest {
    SnxlibManifest {
        format: crate::library_file::FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: crate::library_file::LibrarySection {
            name: "remote".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::Database {
            url: "https://lib.example.com".into(),
            auth: auth.into(),
        },
        workflow: Default::default(),
        users: Default::default(),
        classes: Vec::new(),
    }
}

#[test]
fn from_snxlib_with_keychain_resolves_the_token_under_the_servers_account() {
    // `fake_keychain` fails the test when asked for any other account.
    let store = fake_keychain("team-lib", Ok("s3cret-token"));
    let manifest = snxlib_with_auth("@signex-keychain:team-lib");
    let library_id = manifest.library_id;
    let adapter = DatabaseAdapter::from_snxlib_with_keychain(manifest, &store)
        .expect("a stored token resolves");
    assert_eq!(adapter.token.as_deref(), Some("s3cret-token"));
    assert_eq!(adapter.manifest().library.library_id, library_id);
    assert!(!format!("{adapter:?}").contains("s3cret-token"));
}

#[test]
fn from_snxlib_with_keychain_refuses_a_missing_entry_without_the_token() {
    // The secret exists, but under another account: the lookup must miss.
    let other = keychain_account("https://other.example.net", "team-lib").expect("an origin");
    let store = move |asked: &str| {
        if asked == other {
            Ok("s3cret-token".to_string())
        } else {
            Err(KeychainReadError::NotFound)
        }
    };
    let err = DatabaseAdapter::from_snxlib_with_keychain(
        snxlib_with_auth("@signex-keychain:team-lib"),
        &store,
    )
    .expect_err("a missing entry must refuse");
    let msg = err.to_string();
    assert!(msg.contains("team-lib"), "{msg}");
    assert!(!msg.contains("s3cret-token"), "{msg}");
    assert!(!format!("{err:?}").contains("s3cret-token"), "{err:?}");
}
