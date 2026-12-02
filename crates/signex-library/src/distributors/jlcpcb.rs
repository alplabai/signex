//! JLCPCB distributor adapter — anonymous, polite-throttled (1 req/s).
//!
//! Same shape as LCSC — no auth, 1 req/s throttle, disk cache with
//! 24h TTL. JLCPCB's public component search returns an LCSC-style
//! response (the JLCPCB parts catalogue is a curated subset of LCSC).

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

const JLCPCB_PROVIDER_KEY: &str = "jlcpcb";
const JLCPCB_NAME: &str = "JLCPCB";
const JLCPCB_DEFAULT_BASE: &str =
    "https://jlcpcb.com/api/overseas-pcb-order/v1/shoppingCart/smtGood/list";
const THROTTLE_INTERVAL: Duration = Duration::from_secs(1);

pub struct JlcpcbAdapter {
    base_url: String,
    cache: Option<DistributorCache>,
    throttle: Mutex<Option<Instant>>,
    http: SharedTransport,
}

impl JlcpcbAdapter {
    pub fn new(cache: Option<DistributorCache>, http: SharedTransport) -> Self {
        Self::with_base_url(JLCPCB_DEFAULT_BASE, cache, http)
    }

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

    fn polite_wait(&self) {
        super::throttle::polite_wait(&self.throttle, THROTTLE_INTERVAL);
    }

    fn http_post_json<B: serde::Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        url: &str,
        body: &B,
    ) -> Result<T, DistributorError> {
        let request = HttpRequest::post(url)
            .json(body)
            .map_err(super::http::encode_error)?;
        self.polite_wait();
        let resp = super::http::send_checked(self.http.as_ref(), &request, None)?;
        super::http::decode_json(&resp)
    }

    fn search_by_keyword(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        let body = serde_json::json!({
            "keyword": mpn,
            "currentPage": 1,
            "pageSize": 25,
        });
        let raw: JlcpcbResponse = self.http_post_json(&self.base_url, &body)?;
        Ok(raw.into_parts())
    }
}

impl DistributorAdapter for JlcpcbAdapter {
    fn name(&self) -> &'static str {
        JLCPCB_NAME
    }

    fn source(&self) -> DistributorSource {
        DistributorSource::Jlcpcb
    }

    fn lookup_by_url(&self, url: &Url) -> Result<Option<DistributorPart>, DistributorError> {
        let host = url.host_str().unwrap_or("");
        if !super::host_in_domain(host, "jlcpcb.com") {
            return Ok(None);
        }
        // JLCPCB part URLs include the LCSC code as a query param `partno=Cxxxx`
        // or in the path. Pull the first `C<digits>` token we find.
        let from_query = url
            .query_pairs()
            .find(|(k, _)| k == "partno" || k == "componentCode")
            .map(|(_, v)| v.to_string());
        let from_path = url.path().split('/').rev().find_map(|seg| {
            if super::lcsc::is_lcsc_code(seg) {
                Some(seg.to_string())
            } else {
                None
            }
        });
        let token = from_query.or(from_path).unwrap_or_default();
        if token.is_empty() {
            return Ok(None);
        }
        let hits = self.search_by_keyword(&token)?;
        Ok(super::price::pick_url_hit(
            hits,
            &token,
            &["jlcpcb_component_code"],
        ))
    }

    fn lookup_by_mpn(&self, mpn: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        super::http::cached_lookup(
            self.cache.as_ref(),
            JLCPCB_PROVIDER_KEY,
            JLCPCB_NAME,
            mpn,
            || self.search_by_keyword(mpn),
        )
    }

    fn refresh_pricing(
        &self,
        _part: &DistributorPart,
    ) -> Result<crate::distributor::PricingSnapshot, DistributorError> {
        // The search response has no price fields, so there is nothing to
        // refresh from; say so instead of reporting "not found".
        Err(super::price::pricing_unavailable(JLCPCB_NAME))
    }
}

// ---------------------------------------------------------------------------
// Response shape (subset).
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct JlcpcbResponse {
    #[serde(default)]
    data: Option<JlcpcbData>,
}

#[derive(Debug, Deserialize)]
struct JlcpcbData {
    #[serde(default)]
    list: Vec<JlcpcbItem>,
}

#[derive(Debug, Deserialize)]
struct JlcpcbItem {
    #[serde(default, rename = "componentCode")]
    component_code: String,
    #[serde(default, rename = "mfrPart")]
    mfr_part: String,
    #[serde(default, rename = "manufacturer")]
    manufacturer: String,
    #[serde(default, rename = "describe")]
    describe: String,
    #[serde(default, rename = "stockCount")]
    stock_count: Option<u32>,
    #[serde(default, rename = "dataManualUrl")]
    data_manual_url: Option<String>,
    #[serde(default, rename = "componentSpecificationEn")]
    component_specification_en: Option<String>,
}

impl JlcpcbResponse {
    fn into_parts(self) -> Vec<DistributorPart> {
        let Some(data) = self.data else {
            return vec![];
        };
        data.list
            .into_iter()
            .map(|i| {
                let mut extra = BTreeMap::new();
                if !i.component_code.is_empty() {
                    extra.insert("jlcpcb_component_code".into(), i.component_code);
                }
                DistributorPart {
                    mpn: i.mfr_part,
                    manufacturer: i.manufacturer,
                    description: i.describe,
                    datasheet_url: i
                        .data_manual_url
                        .as_deref()
                        .and_then(|u| Url::parse(u).ok()),
                    footprint_hint: i.component_specification_en,
                    parameters: ParamMap::new(),
                    pricing: None,
                    stock: i.stock_count,
                    source: DistributorSource::Jlcpcb,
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

    fn adapter_on(fake: &std::sync::Arc<FakeTransport>) -> JlcpcbAdapter {
        JlcpcbAdapter::with_base_url("http://unused.invalid/search", None, fake.clone())
    }

    /// An adapter whose port has no reply: a call that reaches it fails.
    fn offline_adapter() -> JlcpcbAdapter {
        adapter_on(&FakeTransport::replying(vec![]))
    }

    fn one_hit() -> serde_json::Value {
        serde_json::json!({ "data": { "list": [{
            "componentCode": "C17414",
            "mfrPart": "RC0805FR-0710KL",
            "manufacturer": "YAGEO",
            "stockCount": 5,
            "componentSpecificationEn": "0805"
        }] } })
    }

    #[test]
    fn name_and_source_are_stable() {
        let a = offline_adapter();
        assert_eq!(a.name(), "JLCPCB");
        assert_eq!(a.source(), DistributorSource::Jlcpcb);
    }

    #[test]
    fn lookup_by_url_rejects_non_jlcpcb_host() {
        let a = offline_adapter();
        let url = Url::parse("https://example.com/parts/C123").unwrap();
        assert!(a.lookup_by_url(&url).unwrap().is_none());
    }

    #[test]
    fn lookup_by_url_rejects_lookalike_host_offline() {
        // Dot-anchored host check returns before any request is built.
        let fake = FakeTransport::replying(vec![]);
        let a = adapter_on(&fake);
        let url = Url::parse("https://eviljlcpcb.com/parts?partno=C123").unwrap();
        assert!(a.lookup_by_url(&url).unwrap().is_none());
        assert!(fake.requests().is_empty());
    }

    #[test]
    fn a_search_posts_the_keyword_as_json_and_parses_the_hit() {
        let fake = FakeTransport::json(200, one_hit());
        let parts = adapter_on(&fake).lookup_by_mpn("RC0805FR-0710KL").unwrap();
        let sent = fake.requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, HttpMethod::Post);
        assert_eq!(sent[0].url, "http://unused.invalid/search");
        assert_eq!(
            sent[0].header_value("content-type"),
            Some("application/json")
        );
        assert!(sent[0].follow_redirects);
        let body: serde_json::Value =
            serde_json::from_slice(sent[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["keyword"], "RC0805FR-0710KL");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].mpn, "RC0805FR-0710KL");
        assert_eq!(parts[0].manufacturer, "YAGEO");
        assert_eq!(parts[0].stock, Some(5));
        assert_eq!(parts[0].footprint_hint.as_deref(), Some("0805"));
        assert_eq!(
            parts[0]
                .extra
                .get("jlcpcb_component_code")
                .map(String::as_str),
            Some("C17414")
        );
    }

    #[test]
    fn a_url_lookup_searches_by_the_code_in_the_url() {
        let fake = FakeTransport::json(200, one_hit());
        let url = Url::parse("https://jlcpcb.com/partdetail/X?partno=C17414").unwrap();
        let part = adapter_on(&fake).lookup_by_url(&url).unwrap().unwrap();
        assert_eq!(part.mpn, "RC0805FR-0710KL");
        let body: serde_json::Value =
            serde_json::from_slice(fake.requests()[0].body.as_ref().unwrap()).unwrap();
        assert_eq!(body["keyword"], "C17414");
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
            reply(429, Some("7")),
            DistributorError::RateLimited {
                retry_after_seconds: 7
            }
        ));
        assert!(matches!(
            reply(429, None),
            DistributorError::RateLimited {
                retry_after_seconds: 60
            }
        ));
        assert!(matches!(reply(404, None), DistributorError::NotFound));
        // No credentials to reject: 401 is a plain backend error.
        assert!(
            matches!(&reply(401, None), DistributorError::Backend(m) if m == "HTTP 401 Unauthorized")
        );
        assert!(
            matches!(&reply(500, None), DistributorError::Backend(m) if m == "HTTP 500 Internal Server Error")
        );
    }

    #[test]
    fn a_transport_failure_is_a_network_error_and_a_bad_body_a_decode_error() {
        let down =
            FakeTransport::replying(vec![Err(HttpError::Network("connection refused".into()))]);
        assert!(matches!(
            adapter_on(&down).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Network(m) if m == "connection refused"
        ));
        let no_client =
            FakeTransport::replying(vec![Err(HttpError::ClientUnavailable("tls".into()))]);
        assert!(matches!(
            adapter_on(&no_client).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Backend(m) if m == "http client: tls"
        ));
        let junk = FakeTransport::replying(vec![Ok(HttpResponse::new(200, "not json"))]);
        assert!(matches!(
            adapter_on(&junk).lookup_by_mpn("X").unwrap_err(),
            DistributorError::Backend(m) if m.starts_with("decode: ")
        ));
    }

    #[test]
    fn refresh_pricing_says_jlcpcb_has_no_pricing_without_a_request() {
        let fake = FakeTransport::replying(vec![]);
        let part = DistributorPart {
            mpn: "X".into(),
            manufacturer: String::new(),
            description: String::new(),
            datasheet_url: None,
            footprint_hint: None,
            parameters: ParamMap::new(),
            pricing: None,
            stock: None,
            source: DistributorSource::Jlcpcb,
            captured_at: Utc::now(),
            extra: BTreeMap::new(),
        };
        let err = adapter_on(&fake).refresh_pricing(&part).unwrap_err();
        assert!(
            err.to_string()
                .contains("pricing not available from JLCPCB"),
            "{err}"
        );
        assert!(fake.requests().is_empty());
    }
}
