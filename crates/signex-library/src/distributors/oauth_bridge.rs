//! Carries an `oauth2` token request over the [`HttpTransport`] port, so the
//! token exchanges are sent by the host like every other distributor request
//! (#3329). A token endpoint is never followed through a redirect.

use oauth2::http::{Method, Response};
use oauth2::{HttpRequest as TokenRequest, HttpResponse as TokenResponse};

use crate::distributor_http::{HttpError, HttpMethod, HttpRequest, HttpTransport};

/// Send `request` through `transport` and hand `oauth2` the reply.
pub(super) fn send_token_request(
    transport: &dyn HttpTransport,
    request: TokenRequest,
) -> Result<TokenResponse, HttpError> {
    let reply = transport.send(&port_request(request)?)?;
    let mut out = Response::builder().status(reply.status);
    for (name, value) in &reply.headers {
        out = out.header(name.as_str(), value.as_str());
    }
    out.body(reply.body)
        .map_err(|e| HttpError::Network(format!("malformed token response: {e}")))
}

fn port_request(request: TokenRequest) -> Result<HttpRequest, HttpError> {
    let method = if *request.method() == Method::POST {
        HttpMethod::Post
    } else if *request.method() == Method::GET {
        HttpMethod::Get
    } else {
        return Err(HttpError::Network(format!(
            "unsupported token request method {}",
            request.method()
        )));
    };
    let (parts, body) = request.into_parts();
    let headers = parts
        .headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect();
    Ok(HttpRequest {
        method,
        url: parts.uri.to_string(),
        headers,
        body: (!body.is_empty()).then_some(body),
        follow_redirects: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distributor_http::HttpResponse;
    use crate::distributors::http::fake::FakeTransport;

    fn token_request(method: Method) -> TokenRequest {
        oauth2::http::Request::builder()
            .method(method)
            .uri("https://auth.example.test/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(b"grant_type=refresh_token".to_vec())
            .unwrap()
    }

    #[test]
    fn a_token_request_crosses_the_port_without_redirects() {
        let fake = FakeTransport::replying(vec![Ok(
            HttpResponse::new(200, "{}").with_header("Content-Type", "application/json")
        )]);
        let reply = send_token_request(fake.as_ref(), token_request(Method::POST)).unwrap();
        let sent = &fake.requests()[0];
        assert_eq!(sent.method, HttpMethod::Post);
        assert_eq!(sent.url, "https://auth.example.test/token");
        assert_eq!(
            sent.header_value("content-type"),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(sent.body.as_deref(), Some(&b"grant_type=refresh_token"[..]));
        assert!(!sent.follow_redirects);
        assert_eq!(reply.status(), 200);
        assert_eq!(reply.body(), b"{}");
        assert_eq!(reply.headers()["content-type"], "application/json");
    }

    #[test]
    fn an_unsupported_method_and_a_transport_failure_are_errors() {
        let fake = FakeTransport::replying(vec![]);
        let put = send_token_request(fake.as_ref(), token_request(Method::PUT)).unwrap_err();
        assert!(matches!(put, HttpError::Network(m) if m.contains("PUT")));
        assert!(fake.requests().is_empty());
        let down = send_token_request(fake.as_ref(), token_request(Method::POST)).unwrap_err();
        assert!(matches!(down, HttpError::Network(_)));
    }
}
