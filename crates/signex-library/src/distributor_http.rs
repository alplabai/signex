//! Driven port for distributor HTTP (#3329, step 2 of #3220).
//!
//! The distributor clients build an [`HttpRequest`] and parse the
//! [`HttpResponse`]; they send nothing themselves. The host supplies the
//! [`HttpTransport`] that does (signex-app's blocking `reqwest` adapter), so
//! this crate makes no network call, as ADR-0006 S3 asks of a domain crate.
//! Both types are plain data; no HTTP-library type crosses the port.
//!
//! `send` blocks until the reply or a transport failure. A caller runs it off
//! the UI thread, as the library clients already are.

use std::fmt;
use std::sync::Arc;

/// The methods the distributor clients use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// One request to send. `Debug` shows header names only and the body's length,
/// so a token or an OAuth form never reaches a log line.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// Whether the transport may follow a redirect. DigiKey's requests carry
    /// `false`, so a bearer token or an OAuth secret cannot be bounced to
    /// another host; a 3xx then comes back as a response.
    pub follow_redirects: bool,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self::new(HttpMethod::Get, url)
    }

    pub fn post(url: impl Into<String>) -> Self {
        Self::new(HttpMethod::Post, url)
    }

    fn new(method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            follow_redirects: true,
        }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Refuse redirects; see [`Self::follow_redirects`].
    pub fn without_redirects(mut self) -> Self {
        self.follow_redirects = false;
        self
    }

    /// Set a JSON body and its `Content-Type`.
    pub fn json<B: serde::Serialize>(mut self, body: &B) -> Result<Self, serde_json::Error> {
        self.body = Some(serde_json::to_vec(body)?);
        Ok(self.header("Content-Type", "application/json"))
    }

    /// The value of the first header called `name` (any case).
    pub fn header_value(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &header_names(&self.headers))
            .field("body_len", &self.body.as_ref().map(Vec::len))
            .field("follow_redirects", &self.follow_redirects)
            .finish()
    }
}

/// A reply, whatever its status. `Debug` is redacted as for [`HttpRequest`].
#[derive(Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// The value of the first header called `name` (any case).
    pub fn header_value(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &header_names(&self.headers))
            .field("body_len", &self.body.len())
            .finish()
    }
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn header_names(headers: &[(String, String)]) -> Vec<&str> {
    headers.iter().map(|(n, _)| n.as_str()).collect()
}

/// Why a request got no reply at all. A reply with an error status is an
/// [`HttpResponse`], not this.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// Connect, TLS, timeout or read failure.
    #[error("{0}")]
    Network(String),
    /// The host's HTTP stack could not start (for example its TLS backend).
    #[error("http client: {0}")]
    ClientUnavailable(String),
}

impl From<HttpError> for crate::DistributorError {
    fn from(e: HttpError) -> Self {
        match &e {
            HttpError::Network(m) => Self::Network(m.clone()),
            HttpError::ClientUnavailable(_) => Self::Backend(e.to_string()),
        }
    }
}

/// What sends a distributor request. Implementations keep the timeouts and
/// honour [`HttpRequest::follow_redirects`].
pub trait HttpTransport: Send + Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError>;
}

/// The port as a client holds it: shared, since one transport serves every
/// client and a pricing walk's worker threads.
pub type SharedTransport = Arc<dyn HttpTransport>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_shows_header_names_and_body_length_only() {
        let req = HttpRequest::post("https://example.test/x")
            .header("Authorization", "Bearer SECRET-TOKEN")
            .json(&serde_json::json!({"client_secret": "SECRET-BODY"}))
            .unwrap();
        let shown = format!("{req:?}");
        assert!(shown.contains("Authorization"), "{shown}");
        assert!(!shown.contains("SECRET-TOKEN"), "{shown}");
        assert!(!shown.contains("SECRET-BODY"), "{shown}");
        let resp =
            HttpResponse::new(200, "SECRET-REPLY").with_header("Set-Cookie", "SECRET-COOKIE");
        let shown = format!("{resp:?}");
        assert!(
            !shown.contains("SECRET-COOKIE") && !shown.contains("SECRET-REPLY"),
            "{shown}"
        );
    }

    #[test]
    fn header_lookup_ignores_case() {
        let resp = HttpResponse::new(429, "").with_header("Retry-After", "7");
        assert_eq!(resp.header_value("retry-after"), Some("7"));
        assert_eq!(resp.header_value("etag"), None);
    }

    #[test]
    fn a_request_follows_redirects_unless_told_not_to() {
        assert!(HttpRequest::get("https://example.test").follow_redirects);
        assert!(
            !HttpRequest::get("https://example.test")
                .without_redirects()
                .follow_redirects
        );
    }
}
