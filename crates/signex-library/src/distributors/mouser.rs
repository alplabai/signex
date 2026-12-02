//! Mouser distributor adapter — API-key auth from OS keyring.
//!
//! - API key stored in OS keyring under service name
//!   `signex-distributor-mouser`. Adapter accepts the key directly via
//!   `with_api_key` (test-friendly) or pulls it lazily from `KeyringStore`.
//! - Mouser's Search API takes JSON POST bodies with an `apiKey` query
//!   string parameter. We use that placement (vs header) for spec parity
//!   with Mouser's documented flow; the spec calls this "header auth" but
//!   Mouser actually accepts both — we use the simpler query form.
//! - 24h disk cache, polite throttle, same error-mapping as LCSC.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Deserialize;
use url::Url;

use crate::distributor::{
    DistributorAdapter, DistributorError, DistributorPart, DistributorSource, PriceBreak,
    PricingSnapshot,
};
use crate::distributor_http::{HttpRequest, SharedTransport};
use crate::distributors::cache::DistributorCache;
use crate::distributors::keyring::{KeyringError, KeyringStore};
use crate::manufacturer::ManufacturerLifecycle;
use crate::param::ParamMap;

const MOUSER_PROVIDER_KEY: &str = "mouser";
const MOUSER_NAME: &str = "Mouser";
const MOUSER_DEFAULT_BASE: &str = "https://api.mouser.com/api/v1/search/keyword";
const THROTTLE_INTERVAL: Duration = Duration::from_secs(1);

/// How the Mouser adapter retrieves its API key.
enum AuthSource {
    /// Direct key (tests). Bypasses the keyring.
    Inline(String),
    /// Keyring-backed lookup at request time.
    Keyring(KeyringStore),
}

pub struct MouserAdapter {
    base_url: String,
    cache: Option<DistributorCache>,
    throttle: Mutex<Option<Instant>>,
    http: SharedTransport,
    auth: AuthSource,
}

impl MouserAdapter {
    /// Production constructor: pulls the API key from `signex-distributor-mouser`
    /// at request time. The username slot defaults to `"default"` to match
    /// what the eventual UI will write.
    ///
    /// MD-17: returns `Result` because the OS keychain may not be
    /// available (Linux Docker without dbus, etc). On error, callers
    /// can fall back to `with_api_key` (env-var-driven) or surface a
    /// "keychain unavailable" message to the user.
    pub fn from_keyring(
        cache: Option<DistributorCache>,
        http: SharedTransport,
    ) -> Result<Self, super::keyring::KeyringError> {
        Ok(Self {
            base_url: MOUSER_DEFAULT_BASE.into(),
            cache,
            throttle: Mutex::new(None),
            http,
            auth: AuthSource::Keyring(KeyringStore::for_provider("mouser", "default")?),
        })
    }

    /// Test constructor: inline API key, override base URL.
    pub fn with_api_key(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        cache: Option<DistributorCache>,
        http: SharedTransport,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            cache,
            throttle: Mutex::new(None),
            http,
            auth: AuthSource::Inline(api_key.into()),
        }
    }

    fn polite_wait(&self) {
        super::throttle::polite_wait(&self.throttle, THROTTLE_INTERVAL);
    }

    fn resolve_api_key(&self) -> Result<String, DistributorError> {
        match &self.auth {
            AuthSource::Inline(k) => Ok(k.clone()),
            AuthSource::Keyring(store) => store.get_secret().map_err(|e| match e {
                KeyringError::NotFound => DistributorError::Auth(
                    "no Mouser API key in keyring (signex-distributor-mouser/default)".into(),
                ),
                KeyringError::Backend(msg) => DistributorError::Auth(msg),
            }),
        }
    }

    fn search_by_keyword(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        let body = serde_json::json!({
            "SearchByKeywordRequest": {
                "keyword": mpn,
                "records": 25,
                "startingRecord": 0,
            }
        });
        self.post_search(&self.base_url, &body)
    }

    /// Look a Mouser part number up directly (`/search/partnumber`).
    fn search_by_part_number(&self, sku: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        let url = match self.base_url.strip_suffix("/keyword") {
            Some(prefix) => format!("{prefix}/partnumber"),
            None => self.base_url.clone(),
        };
        let body = serde_json::json!({
            "SearchByPartRequest": { "mouserPartNumber": sku }
        });
        self.post_search(&url, &body)
    }

    fn post_search(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<Vec<DistributorPart>, DistributorError> {
        let api_key = self.resolve_api_key()?;
        // H2: previously the Mouser API key was placed on the query string
        // (`?apiKey=...`), which leaks into proxy logs, CDN access logs, and
        // browser history if the URL is ever inspected via the wire. The
        // Mouser SearchAPI also accepts the key via the `apiKey` HTTP header,
        // which keeps the credential out of URL space.
        let request = HttpRequest::post(url)
            .header("Accept", "application/json")
            .header("apiKey", api_key)
            .json(body)
            .map_err(super::http::encode_error)?;
        self.polite_wait();
        let resp =
            super::http::send_checked(self.http.as_ref(), &request, Some("Mouser rejected key"))?;
        let raw: MouserResponse = super::http::decode_json(&resp)?;
        raw.into_parts()
    }
}

impl DistributorAdapter for MouserAdapter {
    fn name(&self) -> &'static str {
        MOUSER_NAME
    }

    fn source(&self) -> DistributorSource {
        DistributorSource::Mouser
    }

    fn lookup_by_url(&self, url: &Url) -> Result<Option<DistributorPart>, DistributorError> {
        let host = url.host_str().unwrap_or("");
        if !super::host_in_domain(host, "mouser.com") {
            return Ok(None);
        }
        // Mouser product pages have the part number in either the path or
        // a query parameter. Try the obvious shapes.
        let from_query = url
            .query_pairs()
            .find(|(k, _)| {
                let lk = k.to_ascii_lowercase();
                lk == "qs" || lk == "search" || lk == "keyword"
            })
            .map(|(_, v)| v.to_string());
        let from_path = url
            .path()
            .rsplit('/')
            .find(|seg| !seg.is_empty())
            .map(|s| s.to_string());
        let token = from_query.or(from_path).unwrap_or_default();
        if token.is_empty() {
            return Ok(None);
        }
        let hits = self.search_by_keyword(&token)?;
        Ok(super::price::pick_url_hit(hits, &token, &["mouser_pn"]))
    }

    fn lookup_by_mpn(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        super::http::cached_lookup(
            self.cache.as_ref(),
            MOUSER_PROVIDER_KEY,
            MOUSER_NAME,
            mpn,
            || self.search_by_keyword(mpn),
        )
    }

    fn refresh_pricing(
        &self,
        part: &DistributorPart,
    ) -> Result<crate::distributor::PricingSnapshot, DistributorError> {
        let sku = part
            .extra
            .get("sku")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        // The part searches are fuzzy, so a hit is accepted only when it IS
        // the row's part: the SKU exactly, or (no SKU) the MPN and maker
        // exactly. Anything else is "not found" — never a neighbour's price.
        let fresh = match sku {
            Some(sku) => self
                .search_by_part_number(sku)?
                .into_iter()
                .find(|p| {
                    p.extra
                        .get("mouser_pn")
                        .is_some_and(|pn| pn.trim().eq_ignore_ascii_case(sku))
                })
                .ok_or(DistributorError::NotFound)?,
            None => {
                let hits = self.search_by_keyword(&part.mpn)?;
                super::price::pick_exact_mpn_hit(&hits, part)
                    .cloned()
                    .ok_or(DistributorError::NotFound)?
            }
        };
        super::price::pricing_or_error(fresh)
    }

    fn supports_pricing(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// Response shape (subset of Mouser SearchByKeyword v1).
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MouserResponse {
    /// Mouser reports a bad key or an exhausted quota with HTTP 200 and this
    /// list populated, not with a 4xx.
    #[serde(default, rename = "Errors")]
    errors: Vec<MouserApiError>,
    #[serde(default, rename = "SearchResults")]
    search_results: Option<MouserSearchResults>,
}

#[derive(Debug, Deserialize)]
struct MouserApiError {
    #[serde(default, rename = "Code")]
    code: String,
    #[serde(default, rename = "Message")]
    message: String,
    #[serde(default, rename = "ResourceKey")]
    resource_key: String,
}

impl MouserApiError {
    fn into_error(self) -> DistributorError {
        let text = format!("{} {} {}", self.code, self.resource_key, self.message).to_lowercase();
        let detail = if self.message.trim().is_empty() {
            self.code.clone()
        } else {
            self.message.clone()
        };
        if text.contains("toomany") || text.contains("too many") || text.contains("limit") {
            DistributorError::RateLimited {
                retry_after_seconds: 60,
            }
        } else if text.contains("unauthor")
            || text.contains("apikey")
            || text.contains("api key")
            || text.contains("identifier")
            || text.contains("forbidden")
        {
            DistributorError::Auth(detail)
        } else {
            DistributorError::Backend(detail)
        }
    }
}

#[derive(Debug, Deserialize)]
struct MouserSearchResults {
    #[serde(default, rename = "Parts")]
    parts: Vec<MouserPartDto>,
}

#[derive(Debug, Deserialize)]
struct MouserPartDto {
    #[serde(default, rename = "MouserPartNumber")]
    mouser_pn: String,
    #[serde(default, rename = "ManufacturerPartNumber")]
    manufacturer_pn: String,
    #[serde(default, rename = "Manufacturer")]
    manufacturer: String,
    #[serde(default, rename = "Description")]
    description: String,
    #[serde(default, rename = "DataSheetUrl")]
    datasheet_url: Option<String>,
    #[serde(default, rename = "Availability")]
    availability: Option<String>,
    /// Units in stock as a bare number (string or number in the payload).
    #[serde(default, rename = "AvailabilityInStock")]
    availability_in_stock: Option<serde_json::Value>,
    #[serde(default, rename = "PriceBreaks")]
    price_breaks: Vec<MouserPriceBreak>,
    /// The maker's lifecycle text (`"End of Life"`, ...); absent or `null`
    /// for most parts.
    #[serde(default, rename = "LifecycleStatus")]
    lifecycle_status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MouserPriceBreak {
    #[serde(default, rename = "Quantity")]
    quantity: u32,
    /// Display string in the request locale: `"$0.10"`, `"0,10 €"`.
    #[serde(default, rename = "Price")]
    price: String,
    #[serde(default, rename = "Currency")]
    currency: String,
}

/// Read Mouser's `PriceBreaks`: one currency across the breaks, finite
/// prices. `None` when the part lists no prices (a quote-only part).
fn mouser_pricing(
    breaks: &[MouserPriceBreak],
    stock: Option<u32>,
    part_number: Option<String>,
) -> Option<Result<PricingSnapshot, String>> {
    let first = breaks.first()?;
    let read = || -> Result<PricingSnapshot, String> {
        let currency = first.currency.trim().to_ascii_uppercase();
        let mut out = Vec::with_capacity(breaks.len());
        for b in breaks {
            if !b.currency.trim().eq_ignore_ascii_case(&currency) {
                return Err(format!(
                    "price breaks mix currencies ({currency} and {})",
                    b.currency
                ));
            }
            out.push(PriceBreak {
                qty: b.quantity,
                unit_price: super::price::parse_price(&b.price, &currency)?,
            });
        }
        Ok(super::price::snapshot(
            MOUSER_NAME,
            &currency,
            stock,
            part_number,
            out,
        ))
    };
    Some(read())
}

impl MouserResponse {
    fn into_parts(mut self) -> Result<Vec<DistributorPart>, DistributorError> {
        if !self.errors.is_empty() {
            return Err(self.errors.remove(0).into_error());
        }
        let Some(results) = self.search_results else {
            return Ok(vec![]);
        };
        Ok(results
            .parts
            .into_iter()
            .map(|p| {
                let mut extra = BTreeMap::new();
                let mouser_pn = Some(p.mouser_pn.clone()).filter(|pn| !pn.is_empty());
                if let Some(pn) = &mouser_pn {
                    extra.insert("mouser_pn".into(), pn.clone());
                }
                let stock = p
                    .availability_in_stock
                    .as_ref()
                    .and_then(|v| match v {
                        serde_json::Value::Number(n) => {
                            n.as_u64().and_then(|n| u32::try_from(n).ok())
                        }
                        serde_json::Value::String(s) => {
                            s.replace(',', "").trim().parse::<u32>().ok()
                        }
                        _ => None,
                    })
                    .or_else(|| {
                        p.availability
                            .as_deref()
                            .and_then(|s| s.split_whitespace().next())
                            .and_then(|n| n.replace(',', "").parse::<u32>().ok())
                    });
                let lifecycle = p
                    .lifecycle_status
                    .as_deref()
                    .and_then(ManufacturerLifecycle::from_distributor_text);
                let pricing = match mouser_pricing(&p.price_breaks, stock, mouser_pn.clone()) {
                    Some(Ok(snapshot)) => Some(PricingSnapshot {
                        lifecycle,
                        ..snapshot
                    }),
                    Some(Err(why)) => {
                        extra.insert(super::price::PRICING_ERROR_KEY.into(), why);
                        None
                    }
                    None => None,
                };
                DistributorPart {
                    mpn: p.manufacturer_pn,
                    manufacturer: p.manufacturer,
                    description: p.description,
                    datasheet_url: p.datasheet_url.as_deref().and_then(|u| Url::parse(u).ok()),
                    footprint_hint: None,
                    parameters: ParamMap::new(),
                    pricing,
                    stock,
                    source: DistributorSource::Mouser,
                    captured_at: Utc::now(),
                    extra,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distributor_http::{HttpError, HttpMethod, HttpResponse};
    use crate::distributors::http::fake::FakeTransport;

    const KEYWORD_URL: &str = "http://unused.invalid/api/v1/search/keyword";

    fn adapter_on(fake: &std::sync::Arc<FakeTransport>) -> MouserAdapter {
        MouserAdapter::with_api_key(KEYWORD_URL, "TEST-KEY", None, fake.clone())
    }

    /// An adapter whose port has no reply: a call that reaches it fails.
    fn offline_adapter() -> MouserAdapter {
        adapter_on(&FakeTransport::replying(vec![]))
    }

    fn one_priced_part() -> serde_json::Value {
        serde_json::json!({ "SearchResults": { "Parts": [{
            "MouserPartNumber": "603-RC0805FR-0710KL",
            "ManufacturerPartNumber": "RC0805FR-0710KL",
            "Manufacturer": "YAGEO",
            "AvailabilityInStock": "1234",
            "PriceBreaks": [{ "Quantity": 1, "Price": "$0.10", "Currency": "USD" }]
        }] } })
    }

    #[test]
    fn a_search_posts_json_with_the_key_in_a_header_never_the_url() {
        let fake = FakeTransport::json(200, one_priced_part());
        let parts = adapter_on(&fake).lookup_by_mpn("RC0805FR-0710KL").unwrap();
        let sent = fake.requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, HttpMethod::Post);
        assert_eq!(sent[0].url, KEYWORD_URL);
        assert!(!sent[0].url.contains("TEST-KEY"));
        assert_eq!(sent[0].header_value("apiKey"), Some("TEST-KEY"));
        assert_eq!(sent[0].header_value("accept"), Some("application/json"));
        assert_eq!(
            sent[0].header_value("content-type"),
            Some("application/json")
        );
        let body: serde_json::Value =
            serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["SearchByKeywordRequest"]["keyword"], "RC0805FR-0710KL");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "RC0805FR-0710KL");
        assert_eq!(parts[0].manufacturer, "YAGEO");
        assert_eq!(parts[0].stock, Some(1234));
        assert!(parts[0].pricing.is_some());
    }

    #[test]
    fn a_part_number_search_posts_to_the_partnumber_endpoint() {
        let fake = FakeTransport::json(200, one_priced_part());
        let part = DistributorPart {
            mpn: "RC0805FR-0710KL".into(),
            manufacturer: "YAGEO".into(),
            description: String::new(),
            datasheet_url: None,
            footprint_hint: None,
            parameters: ParamMap::new(),
            pricing: None,
            stock: None,
            source: DistributorSource::Mouser,
            captured_at: Utc::now(),
            extra: BTreeMap::from([("sku".to_string(), "603-RC0805FR-0710KL".to_string())]),
        };
        adapter_on(&fake).refresh_pricing(&part).unwrap();
        let sent = fake.requests();
        assert_eq!(
            sent[0].url,
            "http://unused.invalid/api/v1/search/partnumber"
        );
        let body: serde_json::Value =
            serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(
            body["SearchByPartRequest"]["mouserPartNumber"],
            "603-RC0805FR-0710KL"
        );
    }

    #[test]
    fn a_rejected_key_is_an_auth_error_by_status_and_by_error_list() {
        let by_status = adapter_on(&FakeTransport::replying(vec![Ok(HttpResponse::new(
            401, "",
        ))]))
        .lookup_by_mpn("X")
        .unwrap_err();
        assert!(
            matches!(&by_status, DistributorError::Auth(m) if m == "Mouser rejected key (HTTP 401 Unauthorized)"),
            "{by_status:?}"
        );
        let by_list = adapter_on(&FakeTransport::json(
            200,
            serde_json::json!({ "Errors": [{ "Code": "Invalid", "Message": "Invalid unique identifier." }] }),
        ))
        .lookup_by_mpn("X")
        .unwrap_err();
        assert!(matches!(by_list, DistributorError::Auth(_)), "{by_list:?}");
    }

    #[test]
    fn other_statuses_and_transport_failures_map_onto_distributor_errors() {
        let status = |s| {
            adapter_on(&FakeTransport::replying(vec![Ok(HttpResponse::new(s, ""))]))
                .lookup_by_mpn("X")
                .unwrap_err()
        };
        assert!(matches!(
            status(429),
            DistributorError::RateLimited {
                retry_after_seconds: 60
            }
        ));
        assert!(matches!(status(404), DistributorError::NotFound));
        assert!(
            matches!(&status(500), DistributorError::Backend(m) if m == "HTTP 500 Internal Server Error")
        );
        let down = FakeTransport::replying(vec![Err(HttpError::Network("reset".into()))]);
        assert!(matches!(
            adapter_on(&down).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Network(m) if m == "reset"
        ));
        let junk = FakeTransport::replying(vec![Ok(HttpResponse::new(200, "nope"))]);
        assert!(matches!(
            adapter_on(&junk).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Backend(m) if m.starts_with("decode: ")
        ));
    }

    #[test]
    fn an_empty_result_is_no_parts() {
        let fake =
            FakeTransport::json(200, serde_json::json!({ "SearchResults": { "Parts": [] } }));
        assert!(adapter_on(&fake).lookup_by_mpn("X").unwrap().is_empty());
    }

    #[test]
    fn name_and_source_are_stable() {
        let a = offline_adapter();
        assert_eq!(a.name(), "Mouser");
        assert_eq!(a.source(), DistributorSource::Mouser);
    }

    #[test]
    fn lookup_by_url_rejects_non_mouser_host() {
        let a = offline_adapter();
        let url = Url::parse("https://example.com/x").unwrap();
        assert!(a.lookup_by_url(&url).unwrap().is_none());
    }

    #[test]
    fn missing_keyring_key_yields_auth_error() {
        // Force keyring path with a guaranteed-absent username.
        // MD-17: skip on platforms without a keyring daemon.
        let Ok(store) = KeyringStore::for_provider("mouser", "ws-c-deliberately-absent-user")
        else {
            return;
        };
        let _ = store.delete();
        let adapter = MouserAdapter {
            base_url: "http://unused.invalid".into(),
            cache: None,
            throttle: Mutex::new(None),
            http: FakeTransport::replying(vec![]),
            auth: AuthSource::Keyring(store),
        };
        let err = adapter.resolve_api_key().expect_err("should be Auth");
        match err {
            DistributorError::Auth(_) => {}
            other => panic!("expected Auth, got {other:?}"),
        }
    }

    /// #3046: `LifecycleStatus` in a synthetic response of the recorded
    /// shape (`tests/fixtures/distributors/mouser_lifecycle.json`, no real
    /// part data): each status Mouser words, `null` and a missing field.
    /// `None` is what the picker and the Supply tab show as Unknown.
    #[test]
    fn each_lifecycle_status_rides_on_the_price_snapshot() {
        use ManufacturerLifecycle::*;
        let json = include_str!("../../tests/fixtures/distributors/mouser_lifecycle.json");
        let response: MouserResponse = serde_json::from_str(json).unwrap();
        let got: Vec<(String, Option<ManufacturerLifecycle>)> = response
            .into_parts()
            .unwrap()
            .into_iter()
            .map(|p| (p.mpn, p.pricing.expect("priced").lifecycle))
            .collect();
        let want = [
            ("SYN-M-1", Some(Active)),
            ("SYN-M-2", Some(Nrnd)),
            ("SYN-M-3", Some(Eol)),
            ("SYN-M-4", Some(Eol)),
            ("SYN-M-5", None),
            ("SYN-M-6", None),
        ];
        assert_eq!(got.len(), want.len());
        for ((mpn, lifecycle), (want_mpn, want_lifecycle)) in got.iter().zip(want) {
            assert_eq!(mpn, want_mpn);
            assert_eq!(*lifecycle, want_lifecycle, "{mpn}");
        }
    }

    #[test]
    fn lookup_by_url_rejects_lookalike_host_offline() {
        // Dot-anchored host check returns before any request is built.
        let fake = FakeTransport::replying(vec![]);
        let a = adapter_on(&fake);
        let url = Url::parse("https://evilmouser.com/x").unwrap();
        assert!(a.lookup_by_url(&url).unwrap().is_none());
        assert!(fake.requests().is_empty());
    }
}
