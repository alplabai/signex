//! What the distributor clients share on top of the [`HttpTransport`] port:
//! status-to-error mapping, JSON decoding and the cached MPN lookup. The
//! blocking client, its timeouts and redirect policy live in the host that
//! implements the port (#3329).

use oauth2::http::StatusCode;

use crate::distributor::{DistributorError, DistributorPart};
use crate::distributor_http::{HttpRequest, HttpResponse, HttpTransport};
use crate::distributors::cache::{DEFAULT_TTL, DistributorCache};

/// Send `request` through `transport`, then map the status onto the adapter
/// error or hand the response back for decoding; see [`check_response`].
pub(super) fn send_checked(
    transport: &dyn HttpTransport,
    request: &HttpRequest,
    auth_rejection: Option<&str>,
) -> Result<HttpResponse, DistributorError> {
    let resp = transport.send(request)?;
    check_response(resp, auth_rejection)
}

/// Turn a response status into the adapter error, or hand the response back
/// for decoding. A 401/403 is an [`DistributorError::Auth`] reading
/// `"{auth_rejection} (HTTP {status})"` when the adapter has credentials to
/// reject, and a plain backend error otherwise.
pub(super) fn check_response(
    resp: HttpResponse,
    auth_rejection: Option<&str>,
) -> Result<HttpResponse, DistributorError> {
    let status = status_text(resp.status);
    if let Some(what) = auth_rejection
        && matches!(resp.status, 401 | 403)
    {
        return Err(DistributorError::Auth(format!("{what} (HTTP {status})")));
    }
    if resp.status == 429 {
        let retry_after_seconds = resp
            .header_value("retry-after")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60);
        return Err(DistributorError::RateLimited {
            retry_after_seconds,
        });
    }
    if resp.status == 404 {
        return Err(DistributorError::NotFound);
    }
    if !(200..300).contains(&resp.status) {
        return Err(DistributorError::Backend(format!("HTTP {status}")));
    }
    Ok(resp)
}

/// `404 Not Found` style text for a status code.
fn status_text(status: u16) -> String {
    match StatusCode::from_u16(status) {
        Ok(code) => code.to_string(),
        Err(_) => status.to_string(),
    }
}

/// Decode a JSON reply body.
pub(super) fn decode_json<T: serde::de::DeserializeOwned>(
    resp: &HttpResponse,
) -> Result<T, DistributorError> {
    serde_json::from_slice(&resp.body)
        .map_err(|e| DistributorError::Backend(format!("decode: {e}")))
}

/// A JSON request body that could not be serialised.
pub(super) fn encode_error(e: serde_json::Error) -> DistributorError {
    DistributorError::Backend(format!("encode: {e}"))
}

/// `lookup_by_mpn` for every adapter: a fresh cache hit wins, otherwise run
/// `search` and cache its first part. A failed cache write is logged and the
/// live result still returned.
pub(super) fn cached_lookup(
    cache: Option<&DistributorCache>,
    provider_key: &str,
    display_name: &str,
    mpn: &str,
    search: impl FnOnce() -> Result<Vec<DistributorPart>, DistributorError>,
) -> Result<Vec<DistributorPart>, DistributorError> {
    if let Some(cache) = cache
        && let Some(hit) = cache.get_or_warn(provider_key, mpn, DEFAULT_TTL)
    {
        return Ok(vec![hit]);
    }
    let hits = search()?;
    if let (Some(cache), Some(first)) = (cache, hits.first())
        && let Err(e) = cache.put(provider_key, first)
    {
        tracing::warn!(
            error = %e,
            mpn = %mpn,
            "{display_name} cache write failed; live result returned but not persisted",
        );
    }
    Ok(hits)
}

/// A transport that answers from a queue and records what it was asked.
#[cfg(test)]
pub(crate) mod fake {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use crate::distributor_http::{HttpError, HttpRequest, HttpResponse, HttpTransport};

    #[derive(Default)]
    pub(crate) struct FakeTransport {
        replies: Mutex<VecDeque<Result<HttpResponse, HttpError>>>,
        seen: Mutex<Vec<HttpRequest>>,
    }

    impl FakeTransport {
        /// A fake that answers each request with the next reply in order.
        pub(crate) fn replying(replies: Vec<Result<HttpResponse, HttpError>>) -> Arc<Self> {
            Arc::new(Self {
                replies: Mutex::new(replies.into()),
                seen: Mutex::default(),
            })
        }

        pub(crate) fn json(status: u16, body: serde_json::Value) -> Arc<Self> {
            Self::replying(vec![Ok(HttpResponse::new(status, body.to_string()))])
        }

        /// Every request sent so far, oldest first.
        pub(crate) fn requests(&self) -> Vec<HttpRequest> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            self.seen.lock().unwrap().push(request.clone());
            self.replies.lock().unwrap().pop_front().unwrap_or_else(|| {
                Err(HttpError::Network(
                    "fake transport has no reply left".into(),
                ))
            })
        }
    }
}
