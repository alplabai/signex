//! LCSC distributor adapter — anonymous, polite-throttled (1 req/s).
//!
//! - No auth (anonymous public catalogue endpoint).
//! - **1 req/s** polite throttle. Implemented as a `Mutex<Option<Instant>>`
//!   that delays the next request until at least 1 s after the last one
//!   completed. (Spec mentions `tokio::time::interval`; that fits async,
//!   but `DistributorAdapter` is a sync trait — `std::thread::sleep` is the
//!   sync equivalent and avoids spinning up a runtime per adapter.)
//! - Disk cache via `DistributorCache` with 24h TTL (per `DEFAULT_TTL`).
//! - Unit tests run against a fake [`HttpTransport`](crate::HttpTransport) to
//!   verify URL shape and parsing; the live-server tests are in signex-app.
//!
//! `lookup_by_url` recognises `https://www.lcsc.com/product-detail/<slug>.html`
//! shapes and extracts the slug; the slug is sent verbatim to LCSC's search
//! endpoint to obtain the canonical part record.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Deserialize;
use url::Url;

use crate::distributor::{
    DistributorAdapter, DistributorError, DistributorPart, DistributorSource,
};
use crate::distributor_http::{HttpRequest, SharedTransport};
use crate::distributors::cache::DistributorCache;
use crate::param::ParamMap;

const LCSC_PROVIDER_KEY: &str = "lcsc";
const LCSC_NAME: &str = "LCSC";
/// Default search base. Tests inject a wiremock URL via `with_base_url`.
const LCSC_DEFAULT_BASE: &str = "https://wmsc.lcsc.com/wmsc/product/list";
const THROTTLE_INTERVAL: Duration = Duration::from_secs(1);

/// LCSC adapter.
///
/// Construct with [`LcscAdapter::new`] for production (default base URL) or
/// [`LcscAdapter::with_base_url`] for tests. Either way the host supplies the
/// [`HttpTransport`](crate::HttpTransport) that sends the requests.
pub struct LcscAdapter {
    base_url: String,
    cache: Option<DistributorCache>,
    throttle: Mutex<Option<Instant>>,
    http: SharedTransport,
}

impl LcscAdapter {
    /// Production constructor: default base URL, optional disk cache.
    pub fn new(cache: Option<DistributorCache>, http: SharedTransport) -> Self {
        Self::with_base_url(LCSC_DEFAULT_BASE, cache, http)
    }

    /// Test constructor: override the base URL.
    pub fn with_base_url(
        base_url: impl Into<String>,
        cache: Option<DistributorCache>,
        http: SharedTransport,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            cache,
            throttle: Mutex::new(None),
            http,
        }
    }

    /// Wait until at least `THROTTLE_INTERVAL` has elapsed since the last
    /// call. Records the current instant on exit so subsequent calls are
    /// rate-limited consistently across threads.
    fn polite_wait(&self) {
        super::throttle::polite_wait(&self.throttle, THROTTLE_INTERVAL);
    }

    fn http_get_json<T: for<'de> serde::Deserialize<'de>>(
        &self,
        url: &str,
    ) -> Result<T, DistributorError> {
        self.polite_wait();
        let resp = super::http::send_checked(self.http.as_ref(), &HttpRequest::get(url), None)?;
        super::http::decode_json(&resp)
    }

    fn search_by_keyword(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        let url = format!(
            "{base}?keyword={mpn}",
            base = self.base_url,
            mpn = urlencoding_minimal(mpn)
        );
        let raw: LcscSearchResponse = self.http_get_json(&url)?;
        Ok(raw.into_parts())
    }
}

impl DistributorAdapter for LcscAdapter {
    fn name(&self) -> &'static str {
        LCSC_NAME
    }

    fn source(&self) -> DistributorSource {
        DistributorSource::Lcsc
    }

    fn lookup_by_url(&self, url: &Url) -> Result<Option<DistributorPart>, DistributorError> {
        // LCSC product detail URLs look like:
        //   https://www.lcsc.com/product-detail/Resistors_YAGEO-RC0805FR-0710KL_C17414.html
        // We extract the trailing `_C<digits>` slug and search by it.
        let host = url.host_str().unwrap_or("");
        if !super::host_in_domain(host, "lcsc.com") {
            return Ok(None);
        }
        let path = url.path();
        let stem = path
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".html");
        let token = stem.rsplit('_').find(|t| is_lcsc_code(t)).unwrap_or("");
        if token.is_empty() {
            return Ok(None);
        }
        let hits = self.search_by_keyword(token)?;
        Ok(super::price::pick_url_hit(
            hits,
            token,
            &["lcsc_product_code"],
        ))
    }

    fn lookup_by_mpn(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        super::http::cached_lookup(
            self.cache.as_ref(),
            LCSC_PROVIDER_KEY,
            LCSC_NAME,
            mpn,
            || self.search_by_keyword(mpn),
        )
    }

    fn refresh_pricing(
        &self,
        _part: &DistributorPart,
    ) -> Result<crate::distributor::PricingSnapshot, DistributorError> {
        // The product list response has no price fields, so there is
        // nothing to refresh from; say so instead of reporting "not found".
        Err(super::price::pricing_unavailable(LCSC_NAME))
    }
}

/// Whether `token` is an LCSC part code: `C` then digits. A bare `C` passes.
pub(super) fn is_lcsc_code(token: &str) -> bool {
    token.starts_with('C') && token[1..].chars().all(|c| c.is_ascii_digit())
}

/// Minimal percent-encoding for the `keyword=` query parameter. Avoids
/// pulling `percent-encoding` as a hard dep — `url::Url` doesn't easily
/// support partial encoding without a base.
fn urlencoding_minimal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            for b in ch.to_string().bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// LCSC wmsc product/list response shape.
//
// We model only the fields we need; LCSC returns much more. Unknown fields
// are dropped via serde's default behaviour. This shape is also exercised
// by `tests` below using a wiremock fixture.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct LcscSearchResponse {
    #[serde(default)]
    result: Option<LcscResult>,
}

#[derive(Debug, Deserialize)]
struct LcscResult {
    #[serde(default, rename = "productList")]
    product_list: Vec<LcscProduct>,
}

#[derive(Debug, Deserialize)]
struct LcscProduct {
    #[serde(default, rename = "productCode")]
    product_code: String,
    #[serde(default, rename = "productModel")]
    product_model: String,
    #[serde(default, rename = "brandNameEn")]
    brand_name_en: String,
    #[serde(default, rename = "productIntroEn")]
    product_intro_en: String,
    #[serde(default, rename = "stockNumber")]
    stock_number: Option<u32>,
    #[serde(default, rename = "pdfUrl")]
    pdf_url: Option<String>,
    #[serde(default, rename = "encapStandard")]
    encap_standard: Option<String>,
}

impl LcscSearchResponse {
    fn into_parts(self) -> Vec<DistributorPart> {
        let Some(result) = self.result else {
            return vec![];
        };
        result
            .product_list
            .into_iter()
            .map(|p| {
                let mut extra = BTreeMap::new();
                if !p.product_code.is_empty() {
                    extra.insert("lcsc_product_code".into(), p.product_code);
                }
                DistributorPart {
                    mpn: p.product_model,
                    manufacturer: p.brand_name_en,
                    description: p.product_intro_en,
                    datasheet_url: p.pdf_url.as_deref().and_then(|u| Url::parse(u).ok()),
                    footprint_hint: p.encap_standard,
                    parameters: ParamMap::new(),
                    pricing: None,
                    stock: p.stock_number,
                    source: DistributorSource::Lcsc,
                    captured_at: Utc::now(),
                    extra,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distributor_http::{HttpError, HttpMethod, HttpResponse};
    use crate::distributors::http::fake::FakeTransport;

    fn adapter_on(fake: &std::sync::Arc<FakeTransport>) -> LcscAdapter {
        LcscAdapter::with_base_url("http://unused.invalid/list", None, fake.clone())
    }

    /// An adapter whose port has no reply: a call that reaches it fails.
    fn offline_adapter() -> LcscAdapter {
        adapter_on(&FakeTransport::replying(vec![]))
    }

    fn one_hit() -> serde_json::Value {
        serde_json::json!({ "result": { "productList": [{
            "productCode": "C17414",
            "productModel": "RC0805FR-0710KL",
            "brandNameEn": "YAGEO",
            "stockNumber": 9,
            "encapStandard": "0805"
        }] } })
    }

    #[test]
    fn a_search_gets_the_encoded_keyword_and_parses_the_hit() {
        let fake = FakeTransport::json(200, one_hit());
        let parts = adapter_on(&fake).lookup_by_mpn("RC 0805/FR").unwrap();
        let sent = fake.requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, HttpMethod::Get);
        assert_eq!(
            sent[0].url,
            "http://unused.invalid/list?keyword=RC%200805%2FFR"
        );
        assert!(sent[0].body.is_none());
        assert!(sent[0].follow_redirects);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "RC0805FR-0710KL");
        assert_eq!(parts[0].manufacturer, "YAGEO");
        assert_eq!(parts[0].stock, Some(9));
        assert_eq!(parts[0].footprint_hint.as_deref(), Some("0805"));
        assert_eq!(
            parts[0].extra.get("lcsc_product_code").map(String::as_str),
            Some("C17414")
        );
    }

    #[test]
    fn a_url_lookup_searches_by_the_code_in_the_url() {
        let fake = FakeTransport::json(200, one_hit());
        let url = Url::parse("https://www.lcsc.com/product-detail/Resistors_YAGEO-X_C17414.html")
            .unwrap();
        let part = adapter_on(&fake).lookup_by_url(&url).unwrap().unwrap();
        assert_eq!(part.mpn, "RC0805FR-0710KL");
        assert_eq!(
            fake.requests()[0].url,
            "http://unused.invalid/list?keyword=C17414"
        );
    }

    #[test]
    fn statuses_map_onto_distributor_errors() {
        let reply = |status, retry: Option<&str>| {
            let mut r = HttpResponse::new(status, "");
            if let Some(v) = retry {
                r = r.with_header("Retry-After", v);
            }
            adapter_on(&FakeTransport::replying(vec![Ok(r)]))
                .lookup_by_mpn("X")
                .unwrap_err()
        };
        assert!(matches!(
            reply(429, Some("42")),
            DistributorError::RateLimited {
                retry_after_seconds: 42
            }
        ));
        assert!(matches!(reply(404, None), DistributorError::NotFound));
        assert!(
            matches!(&reply(503, None), DistributorError::Backend(m) if m == "HTTP 503 Service Unavailable")
        );
    }

    #[test]
    fn a_transport_failure_is_a_network_error_and_a_bad_body_a_decode_error() {
        let down = FakeTransport::replying(vec![Err(HttpError::Network("timed out".into()))]);
        assert!(matches!(
            adapter_on(&down).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Network(m) if m == "timed out"
        ));
        let junk = FakeTransport::replying(vec![Ok(HttpResponse::new(200, "<html>"))]);
        assert!(matches!(
            adapter_on(&junk).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Backend(m) if m.starts_with("decode: ")
        ));
    }

    #[test]
    fn an_empty_product_list_is_no_parts() {
        let fake = FakeTransport::json(200, serde_json::json!({ "result": { "productList": [] } }));
        assert!(adapter_on(&fake).lookup_by_mpn("X").unwrap().is_empty());
    }

    #[test]
    fn polite_wait_blocks_until_one_second_passed() {
        let adapter = offline_adapter();
        let t0 = Instant::now();
        adapter.polite_wait();
        // First call should be instant (no prior call).
        assert!(t0.elapsed() < Duration::from_millis(500));
        // Second call must wait ~1 s.
        let t1 = Instant::now();
        adapter.polite_wait();
        assert!(
            t1.elapsed() >= Duration::from_millis(900),
            "polite_wait should sleep ~1s; elapsed = {:?}",
            t1.elapsed()
        );
    }

    #[test]
    fn lookup_by_url_extracts_lcsc_token() {
        let adapter = offline_adapter();
        // Non-LCSC host → None, no network.
        let url = Url::parse("https://example.com/product-detail/foo_C123.html").unwrap();
        assert!(adapter.lookup_by_url(&url).unwrap().is_none());
    }

    #[test]
    fn urlencoding_minimal_matches_standard_chars() {
        assert_eq!(urlencoding_minimal("RC0805FR-0710KL"), "RC0805FR-0710KL");
        assert_eq!(urlencoding_minimal("a b"), "a%20b");
        assert_eq!(urlencoding_minimal("/"), "%2F");
    }

    #[test]
    fn name_and_source_are_stable() {
        let a = offline_adapter();
        assert_eq!(a.name(), "LCSC");
        assert_eq!(a.source(), DistributorSource::Lcsc);
    }

    #[test]
    fn lookup_by_url_rejects_lookalike_host_offline() {
        // Dot-anchored host check returns before any request is built.
        let fake = FakeTransport::replying(vec![]);
        let a = adapter_on(&fake);
        let url = Url::parse("https://evillcsc.com/product-detail/X_C17414.html").unwrap();
        assert!(a.lookup_by_url(&url).unwrap().is_none());
        assert!(fake.requests().is_empty());
    }
}
