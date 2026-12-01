//! DigiKey against a fake [`HttpTransport`]: the shape of the product and
//! OAuth token requests and how replies and failures map onto errors (#3329).
//! The live-server versions of these run in signex-app.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use super::digikey::{DigiKeyAdapter, DigiKeyAuth, DigiKeyAuthError};
use crate::distributor::{
    DistributorAdapter, DistributorError, DistributorPart, DistributorSource,
};
use crate::distributor_http::{HttpError, HttpMethod, HttpRequest, HttpResponse};
use crate::distributors::http::fake::FakeTransport;

const TOKEN_URL: &str = "http://unused.invalid/v1/oauth2/token";

fn tokens(access: &str, refresh: &str) -> HttpResponse {
    HttpResponse::new(
        200,
        serde_json::json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": 600,
            "refresh_token": refresh,
        })
        .to_string(),
    )
    .with_header("Content-Type", "application/json")
}

fn form(request: &HttpRequest) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(request.body.as_deref().expect("a form body"))
        .into_owned()
        .collect()
}

/// A client id no other test uses: the token session is per process and keyed by it.
fn auth_on(client_id: &str, secret: &str, fake: &Arc<FakeTransport>) -> DigiKeyAuth {
    DigiKeyAuth::with_endpoints(
        client_id,
        secret,
        "http://localhost/cb",
        "http://unused.invalid/v1/oauth2/authorize",
        TOKEN_URL,
        fake.clone(),
    )
    .unwrap()
}

fn adapter_on(fake: &Arc<FakeTransport>) -> DigiKeyAdapter {
    DigiKeyAdapter::with_access_token("http://unused.invalid", "ACCESS-1", None, fake.clone())
        .with_client_id("cid")
}

fn one_product() -> serde_json::Value {
    serde_json::json!({ "Products": [{
        "ManufacturerProductNumber": "RC0805FR-0710KL",
        "Manufacturer": { "Name": "YAGEO" },
        "QuantityAvailable": 7
    }] })
}

#[test]
fn a_search_posts_json_with_bearer_client_id_and_currency_and_refuses_redirects() {
    let fake = FakeTransport::json(200, one_product());
    let parts = adapter_on(&fake)
        .with_currency("eur")
        .lookup_by_mpn("RC0805FR-0710KL")
        .unwrap();
    let sent = fake.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, HttpMethod::Post);
    assert_eq!(
        sent[0].url,
        "http://unused.invalid/products/v4/search/keyword"
    );
    assert_eq!(
        sent[0].header_value("authorization"),
        Some("Bearer ACCESS-1")
    );
    assert_eq!(sent[0].header_value("x-digikey-client-id"), Some("cid"));
    assert_eq!(
        sent[0].header_value("x-digikey-locale-currency"),
        Some("EUR")
    );
    assert_eq!(sent[0].header_value("accept"), Some("application/json"));
    assert!(
        !sent[0].follow_redirects,
        "the bearer token must not follow a redirect"
    );
    let body: serde_json::Value = serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
    assert_eq!(body["Keywords"], "RC0805FR-0710KL");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mpn, "RC0805FR-0710KL");
    assert_eq!(parts[0].manufacturer, "YAGEO");
    assert_eq!(parts[0].stock, Some(7));
    assert_eq!(parts[0].source, DistributorSource::DigiKey);
}

#[test]
fn a_sku_refresh_gets_the_productdetails_url_with_the_sku_encoded() {
    let fake = FakeTransport::json(200, serde_json::json!({ "Product": null }));
    let part = DistributorPart {
        mpn: "X".into(),
        manufacturer: String::new(),
        description: String::new(),
        datasheet_url: None,
        footprint_hint: None,
        parameters: Default::default(),
        pricing: None,
        stock: None,
        source: DistributorSource::DigiKey,
        captured_at: chrono::Utc::now(),
        extra: BTreeMap::from([("sku".to_string(), "311-10.0KCRCT-ND".to_string())]),
    };
    // No product in the reply: reported as not found, never as a neighbour's price.
    let err = adapter_on(&fake).refresh_pricing(&part).unwrap_err();
    assert!(matches!(err, DistributorError::NotFound), "{err:?}");
    let sent = fake.requests();
    assert_eq!(sent[0].method, HttpMethod::Get);
    assert_eq!(
        sent[0].url,
        "http://unused.invalid/products/v4/search/311-10.0KCRCT-ND/productdetails"
    );
    assert!(sent[0].body.is_none());
    assert!(!sent[0].follow_redirects);
}

#[test]
fn statuses_and_failures_map_onto_distributor_errors() {
    let err_for = |reply: Result<HttpResponse, HttpError>| {
        adapter_on(&FakeTransport::replying(vec![reply]))
            .lookup_by_mpn("X")
            .unwrap_err()
    };
    let rejected = err_for(Ok(HttpResponse::new(401, "")));
    assert!(
        matches!(&rejected, DistributorError::Auth(m) if m == "DigiKey rejected token (HTTP 401 Unauthorized)"),
        "{rejected:?}"
    );
    assert!(matches!(
        err_for(Ok(
            HttpResponse::new(429, "").with_header("Retry-After", "11")
        )),
        DistributorError::RateLimited {
            retry_after_seconds: 11
        }
    ));
    assert!(matches!(
        err_for(Ok(HttpResponse::new(404, ""))),
        DistributorError::NotFound
    ));
    // A refused redirect arrives as the 3xx it is, and is an error.
    let moved = err_for(Ok(
        HttpResponse::new(302, "").with_header("Location", "https://evil.test/")
    ));
    assert!(
        matches!(&moved, DistributorError::Backend(m) if m == "HTTP 302 Found"),
        "{moved:?}"
    );
    assert!(matches!(
        err_for(Err(HttpError::Network("reset".into()))),
        DistributorError::Network(m) if m == "reset"
    ));
    assert!(matches!(
        err_for(Ok(HttpResponse::new(200, "not json"))),
        DistributorError::Backend(m) if m.starts_with("decode: ")
    ));
}

#[test]
fn the_refresh_grant_goes_through_the_port_once_per_token_lifetime() {
    let fake = FakeTransport::replying(vec![Ok(tokens("ACCESS-A", "REFRESH-B"))]);
    let auth = auth_on("cid-refresh-grant", "s3cret", &fake).with_test_refresh_token("REFRESH-A");
    assert_eq!(auth.access_token().unwrap(), "ACCESS-A");
    // The cached token answers the second call: no second request.
    assert_eq!(auth.access_token().unwrap(), "ACCESS-A");
    let sent = fake.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, HttpMethod::Post);
    assert_eq!(sent[0].url, TOKEN_URL);
    assert!(!sent[0].follow_redirects);
    let fields = form(&sent[0]);
    assert_eq!(fields["grant_type"], "refresh_token");
    assert_eq!(fields["refresh_token"], "REFRESH-A");
    assert!(
        sent[0]
            .header_value("authorization")
            .is_some_and(|v| v.starts_with("Basic ")),
        "a confidential client authenticates with its secret"
    );
}

#[test]
fn a_public_client_sends_its_id_in_the_body_and_no_secret() {
    let fake = FakeTransport::replying(vec![Ok(tokens("ACCESS-P", "REFRESH-P2"))]);
    let auth = auth_on("cid-public", "", &fake).with_test_refresh_token("REFRESH-P");
    auth.access_token().unwrap();
    let sent = &fake.requests()[0];
    assert_eq!(sent.header_value("authorization"), None);
    assert_eq!(form(sent)["client_id"], "cid-public");
}

#[test]
fn the_code_exchange_sends_code_and_verifier_and_stores_the_refresh_token() {
    let fake = FakeTransport::replying(vec![Ok(tokens("ACCESS-X", "REFRESH-X"))]);
    let auth = auth_on("cid-code-exchange", "s3cret", &fake);
    let (_url, csrf, verifier) = auth.start_authorization();
    let stored = Mutex::new(Vec::new());
    let access = auth
        .exchange_code_into(
            "CODE-1",
            verifier,
            csrf.secret(),
            &csrf,
            &|| true,
            &|refresh| {
                stored.lock().unwrap().push(refresh.to_string());
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(access, "ACCESS-X");
    assert_eq!(*stored.lock().unwrap(), ["REFRESH-X"]);
    let sent = fake.requests();
    assert_eq!(sent.len(), 1);
    assert!(!sent[0].follow_redirects);
    let fields = form(&sent[0]);
    assert_eq!(fields["grant_type"], "authorization_code");
    assert_eq!(fields["code"], "CODE-1");
    assert_eq!(fields["redirect_uri"], "http://localhost/cb");
    assert!(fields.contains_key("code_verifier"));
}

#[test]
fn a_mismatched_state_sends_nothing_and_a_cancel_stores_nothing() {
    let fake = FakeTransport::replying(vec![Ok(tokens("ACCESS-Y", "REFRESH-Y"))]);
    let auth = auth_on("cid-state-and-cancel", "s3cret", &fake);
    let (_url, csrf, verifier) = auth.start_authorization();
    let err = auth
        .exchange_code_into("C", verifier, "forged", &csrf, &|| true, &|_| Ok(()))
        .unwrap_err();
    assert!(matches!(err, DigiKeyAuthError::Request(m) if m.contains("CSRF")));
    assert!(fake.requests().is_empty());

    let (_url, csrf, verifier) = auth.start_authorization();
    let stored = Mutex::new(0);
    let err = auth
        .exchange_code_into("C", verifier, csrf.secret(), &csrf, &|| false, &|_| {
            *stored.lock().unwrap() += 1;
            Ok(())
        })
        .unwrap_err();
    assert!(matches!(err, DigiKeyAuthError::Cancelled));
    assert_eq!(*stored.lock().unwrap(), 0);
}

#[test]
fn token_endpoint_failures_map_onto_auth_errors() {
    let exchange = |reply: Result<HttpResponse, HttpError>, id: &str| {
        let fake = FakeTransport::replying(vec![reply]);
        let auth = auth_on(id, "s3cret", &fake);
        let (_url, csrf, verifier) = auth.start_authorization();
        auth.exchange_code_into("C", verifier, csrf.secret(), &csrf, &|| true, &|_| Ok(()))
            .unwrap_err()
    };
    let refused = exchange(
        Ok(HttpResponse::new(400, r#"{"error":"invalid_client"}"#)),
        "cid-err-refused",
    );
    assert!(
        matches!(&refused, DigiKeyAuthError::Request(m) if m.contains("invalid_client")),
        "{refused:?}"
    );
    let down = exchange(Err(HttpError::Network("reset".into())), "cid-err-down");
    assert!(matches!(down, DigiKeyAuthError::Request(_)));
    let no_client = exchange(
        Err(HttpError::ClientUnavailable("tls init failed".into())),
        "cid-err-client",
    );
    assert!(
        matches!(&no_client, DigiKeyAuthError::Config(m) if m == "http client: tls init failed"),
        "{no_client:?}"
    );
}

#[test]
fn a_refresh_failure_reaches_the_adapter_as_an_auth_error() {
    let fake = FakeTransport::replying(vec![Err(HttpError::Network("reset".into()))]);
    let auth = auth_on("cid-adapter-refresh", "s3cret", &fake).with_test_refresh_token("R");
    let adapter = DigiKeyAdapter::with_oauth_and_base("http://unused.invalid", auth, None);
    let err = adapter.lookup_by_mpn("X").unwrap_err();
    assert!(matches!(err, DistributorError::Auth(_)), "{err:?}");
    // Only the token request was attempted; the search never went out.
    assert_eq!(fake.requests().len(), 1);
    assert_eq!(fake.requests()[0].url, TOKEN_URL);
}
