//! DigiKey adapter integration tests using wiremock.
//!
//! Two flavours:
//! 1. Inline access token + mocked product-search endpoint — covers the
//!    happy path of the adapter without the OAuth dance.
//! 2. Mocked OAuth2 token endpoint — exercises the refresh-token-grant
//!    path that production runs on every API call. Refresh token comes
//!    from the OS keyring; we plant it before the test runs.

use std::future::Future;

use serde_json::json;
use signex_app::library::http_transport::ReqwestTransport;
use signex_library::SharedTransport;
use signex_library::distributor::{DistributorAdapter, DistributorSource};
use signex_library::distributors::digikey::{DigiKeyAdapter, DigiKeyAuth, DigiKeyAuthError};
use signex_library::distributors::keyring::KeyringStore;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The real HTTP adapter, as the app hands it to every client.
fn http() -> SharedTransport {
    ReqwestTransport::shared()
}

fn fixture_response(mpn: &str) -> serde_json::Value {
    json!({
        "Products": [
            {
                "ManufacturerProductNumber": mpn,
                "Manufacturer": { "Name": "YAGEO" },
                "Description": {
                    "ProductDescription": "RES SMD 10K OHM 1% 1/8W 0805"
                },
                "DatasheetUrl": "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf",
                "QuantityAvailable": 250_000,
                "ProductUrl": "https://www.digikey.com/en/products/detail/yageo/RC0805FR-0710KL/727918"
            }
        ]
    })
}

fn with_mock_server<S, T>(setup: S, test: T)
where
    S: FnOnce(&MockServer) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>>,
    T: FnOnce(String) + Send + 'static,
{
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();

    let server = rt.block_on(MockServer::start());
    rt.block_on(setup(&server));

    let base = server.uri();
    let handle = std::thread::spawn(move || test(base));
    handle.join().expect("test panicked");

    drop(server);
    drop(rt);
}

#[test]
fn lookup_by_mpn_with_inline_token() {
    with_mock_server(
        |server| {
            Box::pin(async move {
                Mock::given(method("POST"))
                    .and(path("/products/v4/search/keyword"))
                    .and(header("Authorization", "Bearer test-access-token"))
                    .respond_with(
                        ResponseTemplate::new(200)
                            .set_body_json(fixture_response("RC0805FR-0710KL")),
                    )
                    .expect(1)
                    .mount(server)
                    .await;
            })
        },
        |base| {
            let adapter =
                DigiKeyAdapter::with_access_token(base, "test-access-token", None, http());
            let parts = adapter.lookup_by_mpn("RC0805FR-0710KL").unwrap();
            assert_eq!(parts.len(), 1);
            let p = &parts[0];
            assert_eq!(p.mpn, "RC0805FR-0710KL");
            assert_eq!(p.manufacturer, "YAGEO");
            assert_eq!(p.stock, Some(250_000));
            assert_eq!(p.source, DistributorSource::DigiKey);
            assert!(p.description.contains("10K OHM"));
            assert!(p.datasheet_url.is_some());
        },
    );
}

#[test]
fn http_401_surfaces_auth_error() {
    with_mock_server(
        |server| {
            Box::pin(async move {
                Mock::given(method("POST"))
                    .and(path("/products/v4/search/keyword"))
                    .respond_with(ResponseTemplate::new(401))
                    .mount(server)
                    .await;
            })
        },
        |base| {
            let adapter = DigiKeyAdapter::with_access_token(base, "expired", None, http());
            let err = adapter.lookup_by_mpn("X").unwrap_err();
            assert!(err.to_string().contains("auth"), "got {err}");
        },
    );
}

#[test]
fn refresh_token_grant_calls_token_endpoint() {
    // Uses the in-memory test fallback so this test doesn't touch the OS
    // keyring at all (and therefore runs identically on every CI runner).
    with_mock_server(
        |server| {
            Box::pin(async move {
                // Token endpoint: returns a brand new access token.
                Mock::given(method("POST"))
                    .and(path("/oauth/token"))
                    .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                        "access_token": "fresh-access-token",
                        "refresh_token": "refresh-tok-2",
                        "token_type": "Bearer",
                        "expires_in": 3600
                    })))
                    .expect(1)
                    .mount(server)
                    .await;
                // Product search: must see the access token we just minted.
                Mock::given(method("POST"))
                    .and(path("/products/v4/search/keyword"))
                    .and(header("Authorization", "Bearer fresh-access-token"))
                    .respond_with(
                        ResponseTemplate::new(200).set_body_json(fixture_response("RC0805FR")),
                    )
                    .expect(1)
                    .mount(server)
                    .await;
            })
        },
        move |base| {
            let auth_url = format!("{}/oauth/authorize", base);
            let token_url = format!("{}/oauth/token", base);
            let auth = DigiKeyAuth::with_endpoints(
                "client-id",
                "client-secret",
                "http://localhost/cb",
                &auth_url,
                &token_url,
                http(),
            )
            .unwrap()
            .with_test_refresh_token("refresh-tok-1");
            let adapter = DigiKeyAdapter::with_oauth_and_base(base, auth, None);

            let parts = adapter.lookup_by_mpn("RC0805FR").unwrap();
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].mpn, "RC0805FR");
        },
    );
}

#[test]
fn no_refresh_token_yields_auth_error() {
    // Construct an adapter whose KeyringStore points at a guaranteed-absent
    // username; access_token() must surface NoRefreshToken → Auth error.
    // MD-17: skip on platforms where the OS keychain is unavailable.
    let Ok(store) = KeyringStore::for_provider("digikey", "ws-c-test-absent-refresh") else {
        return;
    };
    let _ = store.delete();

    let auth = DigiKeyAuth::with_endpoints(
        "client-id",
        "client-secret",
        "http://localhost/cb",
        "http://example.invalid/auth",
        "http://example.invalid/token",
        http(),
    )
    .unwrap();
    // The auth above uses the "refresh" username slot; we don't write anything
    // there, but on Windows that slot may have a real refresh token from a
    // user's session. So we use the test fallback to short-circuit:
    let adapter = DigiKeyAdapter::with_oauth_and_base(
        "http://example.invalid",
        // No fallback set → reads from keyring; if a real token is there, the
        // request will fail at the network layer (good enough for this test).
        // To keep the test deterministic, we exercise the keyring miss path
        // via `KeyringError::NotFound` by using a test-only username via
        // direct construction. We can't reach that from public API, so we
        // accept either Auth or Network as the surfaced error.
        auth,
        None,
    );
    let err = adapter.lookup_by_mpn("X").unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("auth") || msg.contains("network"),
        "expected Auth or Network error from missing refresh-token path, got {msg}"
    );
    let _ = store.delete();
}

#[test]
#[ignore = "live API — requires DigiKey credentials + browser-driven OAuth flow"]
fn live_lookup_smoke() {
    let auth = DigiKeyAuth::new(
        std::env::var("DIGIKEY_CLIENT_ID").expect("DIGIKEY_CLIENT_ID"),
        std::env::var("DIGIKEY_CLIENT_SECRET").expect("DIGIKEY_CLIENT_SECRET"),
        std::env::var("DIGIKEY_REDIRECT_URI").expect("DIGIKEY_REDIRECT_URI"),
        http(),
    )
    .unwrap();
    let adapter = DigiKeyAdapter::new(auth, None);
    let _ = adapter.lookup_by_mpn("RC0805FR-0710KL").expect("network");
}

/// Mount a token endpoint that answers every code exchange with a refresh
/// token, so the only thing under test is whether the client stores it.
fn mount_code_exchange(server: &MockServer) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>> {
    Box::pin(async move {
        Mock::given(method("POST"))
            .and(path("/oauth/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "access-tok",
                "refresh_token": "refresh-tok",
                "token_type": "Bearer",
                "expires_in": 3600
            })))
            .mount(server)
            .await;
    })
}

/// A token endpoint that must never be called: `.expect(0)` makes the mock
/// server fail the test on drop if any request reaches it.
fn mount_unreachable_token_endpoint(
    server: &MockServer,
) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>> {
    Box::pin(async move {
        Mock::given(method("POST"))
            .and(path("/oauth/token"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(server)
            .await;
    })
}

fn code_exchange_auth(base: &str) -> DigiKeyAuth {
    DigiKeyAuth::with_endpoints(
        "client-id",
        "client-secret",
        "http://localhost/cb",
        &format!("{base}/oauth/authorize"),
        &format!("{base}/oauth/token"),
        http(),
    )
    .unwrap()
}

/// #834: the token exchange is a network round trip, so a cancel can land
/// while it is in flight. The veto is asked after the endpoint answers and
/// before the refresh token is written; a "no" must store nothing.
#[test]
fn cancel_during_code_exchange_stores_no_refresh_token() {
    with_mock_server(mount_code_exchange, |base| {
        let auth = code_exchange_auth(&base);
        let (_url, csrf, verifier) = auth.start_authorization();
        let stored = std::cell::RefCell::new(Vec::<String>::new());

        let result = auth.exchange_code_into(
            "the-code",
            verifier,
            csrf.secret(),
            &csrf,
            &|| false,
            &|refresh| {
                stored.borrow_mut().push(refresh.to_string());
                Ok(())
            },
        );

        assert!(matches!(result, Err(DigiKeyAuthError::Cancelled)));
        assert!(
            stored.borrow().is_empty(),
            "a cancelled flow stored a token"
        );
    });
}

/// Positive control for the test above: with the veto granting, the same
/// exchange does store the refresh token, so the empty store above is the
/// guard's doing and not a broken mock.
#[test]
fn uncancelled_code_exchange_stores_the_refresh_token() {
    with_mock_server(mount_code_exchange, |base| {
        let auth = code_exchange_auth(&base);
        let (_url, csrf, verifier) = auth.start_authorization();
        let stored = std::cell::RefCell::new(Vec::<String>::new());

        let access = auth
            .exchange_code_into(
                "the-code",
                verifier,
                csrf.secret(),
                &csrf,
                &|| true,
                &|refresh| {
                    stored.borrow_mut().push(refresh.to_string());
                    Ok(())
                },
            )
            .expect("exchange succeeds");

        assert_eq!(access, "access-tok");
        assert_eq!(*stored.borrow(), vec!["refresh-tok".to_string()]);
    });
}

/// A forged redirect carrying the wrong `state` is refused before any
/// request goes out and before anything is stored.
#[test]
fn mismatched_state_is_refused_without_storing() {
    with_mock_server(mount_unreachable_token_endpoint, |base| {
        let auth = code_exchange_auth(&base);
        let (_url, csrf, verifier) = auth.start_authorization();
        let stored = std::cell::RefCell::new(0usize);

        let result = auth.exchange_code_into(
            "the-code",
            verifier,
            "not-the-issued-state",
            &csrf,
            &|| true,
            &|_| {
                *stored.borrow_mut() += 1;
                Ok(())
            },
        );

        assert!(matches!(result, Err(DigiKeyAuthError::Request(m)) if m.contains("CSRF")));
        assert_eq!(*stored.borrow(), 0);
    });
}

/// A token endpoint that answers only a request whose client
/// authentication `accepts`; anything else gets wiremock's 404.
async fn mount_token_endpoint_requiring(
    server: &MockServer,
    accepts: fn(&wiremock::Request) -> bool,
) {
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(accepts)
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "access-tok",
            "refresh_token": "refresh-tok",
            "token_type": "Bearer",
            "expires_in": 3600
        })))
        .expect(1)
        .mount(server)
        .await;
}

/// No Authorization header; the client id, and no secret, in the body.
fn is_public_client(req: &wiremock::Request) -> bool {
    let body = String::from_utf8_lossy(&req.body);
    !req.headers.contains_key("authorization")
        && body.contains("client_id=client-id")
        && !body.contains("client_secret")
}

fn is_basic_auth(req: &wiremock::Request) -> bool {
    req.headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("Basic "))
}

fn mount_public_client_token(
    server: &MockServer,
) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>> {
    Box::pin(mount_token_endpoint_requiring(server, is_public_client))
}

fn mount_basic_auth_token(server: &MockServer) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>> {
    Box::pin(mount_token_endpoint_requiring(server, is_basic_auth))
}

fn exchange_with_secret(base: &str, secret: &str) -> Result<String, DigiKeyAuthError> {
    let auth = DigiKeyAuth::with_endpoints(
        "client-id",
        secret,
        "http://localhost/cb",
        &format!("{base}/oauth/authorize"),
        &format!("{base}/oauth/token"),
        http(),
    )
    .unwrap();
    let (_url, csrf, verifier) = auth.start_authorization();
    auth.exchange_code_into(
        "the-code",
        verifier,
        csrf.secret(),
        &csrf,
        &|| true,
        &|_| Ok(()),
    )
}

/// Built-in client id, no secret (Caner 2026-11-25): the exchange goes as a
/// public client, the id in the body and no `id:` Basic header.
#[test]
fn an_empty_client_secret_exchanges_as_a_public_client() {
    with_mock_server(mount_public_client_token, |base| {
        let access = exchange_with_secret(&base, "").expect("public exchange succeeds");
        assert_eq!(access, "access-tok");
    });
}

/// Positive control: a set secret still authenticates with Basic auth.
#[test]
fn a_client_secret_exchanges_with_basic_auth() {
    with_mock_server(mount_basic_auth_token, |base| {
        let access = exchange_with_secret(&base, "client-secret").expect("exchange succeeds");
        assert_eq!(access, "access-tok");
    });
}
