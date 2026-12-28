//! The blocking `reqwest` adapter behind the distributor HTTP port (#3329).
//!
//! `signex-library` builds the requests and parses the replies; this is what
//! sends them. It keeps the connect and overall-request timeouts the
//! distributor clients always had, and builds a second client that follows no
//! redirect for the requests that ask for that (DigiKey's), so a bearer token
//! or an OAuth secret cannot be bounced to another host. Callers run it off
//! the UI thread, as the pricing walk and the Test buttons already do.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::blocking::{Client, ClientBuilder};
use signex_library::{
    HttpError, HttpMethod, HttpRequest, HttpResponse, HttpTransport, SharedTransport,
};

/// Maximum time to establish the TCP/TLS connection.
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum time for one whole request (connect + send + response body).
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

const USER_AGENT: &str = concat!(
    "signex-library/",
    env!("CARGO_PKG_VERSION"),
    " (+https://signex.dev)"
);

/// A client builder preloaded with the user agent and both timeouts.
fn client_builder() -> ClientBuilder {
    builder_with_timeouts(HTTP_CONNECT_TIMEOUT, HTTP_REQUEST_TIMEOUT)
}

fn builder_with_timeouts(connect: Duration, request: Duration) -> ClientBuilder {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(connect)
        .timeout(request)
}

/// Builds a client, or the reason the platform TLS backend could not start.
type ClientBuild = fn() -> Result<Client, String>;

fn build_following_client() -> Result<Client, String> {
    client_builder().build().map_err(|e| e.to_string())
}

fn build_strict_client() -> Result<Client, String> {
    client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

/// A client built on first use. Making the transport never touches the TLS
/// backend, so it cannot panic; a backend that cannot start surfaces as
/// [`HttpError::ClientUnavailable`] on the first request, and the failure is
/// remembered.
struct LazyClient {
    build: ClientBuild,
    cell: OnceLock<Result<Client, String>>,
}

impl LazyClient {
    fn new(build: ClientBuild) -> Self {
        Self {
            build,
            cell: OnceLock::new(),
        }
    }

    fn get(&self) -> Result<&Client, HttpError> {
        self.cell
            .get_or_init(self.build)
            .as_ref()
            .map_err(|e| HttpError::ClientUnavailable(e.clone()))
    }
}

/// The distributor HTTP port, sent with blocking `reqwest`.
pub struct ReqwestTransport {
    following: LazyClient,
    strict: LazyClient,
}

impl ReqwestTransport {
    pub fn new() -> Self {
        Self::with_builds(build_following_client, build_strict_client)
    }

    /// The transport as the distributor clients hold it.
    pub fn shared() -> SharedTransport {
        Arc::new(Self::new())
    }

    fn with_builds(following: ClientBuild, strict: ClientBuild) -> Self {
        Self {
            following: LazyClient::new(following),
            strict: LazyClient::new(strict),
        }
    }
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ReqwestTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReqwestTransport").finish_non_exhaustive()
    }
}

impl HttpTransport for ReqwestTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
        let client = if request.follow_redirects {
            self.following.get()?
        } else {
            self.strict.get()?
        };
        let method = match request.method {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
        };
        let mut builder = client.request(method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(body) = &request.body {
            builder = builder.body(body.clone());
        }
        let reply = builder
            .send()
            .map_err(|e| HttpError::Network(e.to_string()))?;
        let status = reply.status().as_u16();
        let headers = reply
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                let value = value.to_str().ok()?;
                Some((name.as_str().to_string(), value.to_string()))
            })
            .collect();
        let body = reply
            .bytes()
            .map_err(|e| HttpError::Network(e.to_string()))?
            .to_vec();
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    /// Answers one connection with `reply`, then returns the request head.
    fn serve_once(listener: TcpListener, reply: String) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a connection");
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let _ = stream.write_all(reply.as_bytes());
            String::from_utf8_lossy(&buf[..n]).into_owned()
        })
    }

    #[test]
    fn built_client_times_out_against_a_server_that_never_answers() {
        // Accepts the connection, reads the request, never responds.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let _server = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                std::thread::sleep(Duration::from_secs(5));
            }
        });
        // Same code path as `client_builder`, with a short overall timeout.
        let client = builder_with_timeouts(Duration::from_secs(2), Duration::from_millis(300))
            .build()
            .unwrap();
        let t0 = Instant::now();
        let err = client.get(format!("http://{addr}/")).send().unwrap_err();
        assert!(err.is_timeout(), "expected timeout, got {err}");
        assert!(t0.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn built_client_times_out_connecting_to_a_non_routable_address() {
        // 10.255.255.1 is in a private range nothing answers on; the SYN is
        // dropped (or the network is unreachable), so only the connect
        // timeout can end the call. Either outcome below is accepted as long
        // as it is a prompt error rather than a hang; on a host that routes
        // it and fails fast the error is still a connect failure.
        let client = builder_with_timeouts(Duration::from_millis(300), Duration::from_secs(20))
            .build()
            .unwrap();
        let t0 = Instant::now();
        let err = client.get("http://10.255.255.1/").send().unwrap_err();
        assert!(
            err.is_timeout() || err.is_connect(),
            "expected a connect failure, got {err}"
        );
        assert!(t0.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn the_timeouts_are_the_distributor_clients_ten_and_thirty_seconds() {
        assert_eq!(HTTP_CONNECT_TIMEOUT, Duration::from_secs(10));
        assert_eq!(HTTP_REQUEST_TIMEOUT, Duration::from_secs(30));
    }

    #[test]
    fn a_failed_client_build_is_an_error_not_a_panic_and_is_remembered() {
        let transport = ReqwestTransport::with_builds(
            || Err("tls init failed".into()),
            || Err("tls init failed".into()),
        );
        let request = HttpRequest::get("http://127.0.0.1:1/");
        let want = HttpError::ClientUnavailable("tls init failed".into());
        assert_eq!(transport.send(&request).unwrap_err(), want);
        assert_eq!(
            transport.send(&request.without_redirects()).unwrap_err(),
            want
        );
    }

    #[test]
    fn a_request_asking_for_no_redirects_gets_the_redirect_back() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/start", first.local_addr().unwrap());
        let location = format!("http://{}/elsewhere", target.local_addr().unwrap());
        let server = serve_once(
            first,
            format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        );
        let reply = ReqwestTransport::new()
            .send(
                &HttpRequest::post(&url)
                    .header("Authorization", "Bearer T")
                    .without_redirects(),
            )
            .unwrap();
        server.join().unwrap();
        assert_eq!(reply.status, 302);
        assert_eq!(reply.header_value("location"), Some(location.as_str()));
        assert!(
            target.accept().is_err(),
            "the redirect target must never be contacted"
        );
    }

    #[test]
    fn a_request_that_allows_redirects_follows_them() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/start", first.local_addr().unwrap());
        let location = format!("http://{}/elsewhere", target.local_addr().unwrap());
        let redirect = serve_once(
            first,
            format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        );
        let landing = serve_once(
            target,
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string(),
        );
        let reply = ReqwestTransport::new()
            .send(&HttpRequest::get(&url))
            .unwrap();
        redirect.join().unwrap();
        landing.join().unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, b"ok");
    }

    #[test]
    fn headers_and_body_reach_the_server_and_the_reply_comes_back_whole() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/search", listener.local_addr().unwrap());
        let server = serve_once(
            listener,
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 9\r\nContent-Length: 4\r\nConnection: close\r\n\r\nslow"
                .to_string(),
        );
        let request = HttpRequest::post(&url)
            .header("apiKey", "K-1")
            .json(&serde_json::json!({"q": 1}))
            .unwrap();
        let reply = ReqwestTransport::new().send(&request).unwrap();
        let head = server.join().unwrap().to_ascii_lowercase();
        assert!(head.starts_with("post /search "), "{head}");
        assert!(head.contains("apikey: k-1"), "{head}");
        assert!(head.contains("content-type: application/json"), "{head}");
        assert!(head.contains("signex-library/"), "{head}");
        assert_eq!(reply.status, 429);
        assert_eq!(reply.header_value("retry-after"), Some("9"));
        assert_eq!(reply.body, b"slow");
    }

    #[test]
    fn a_refused_connection_is_a_network_error() {
        // Port 1 on loopback has nothing listening.
        let err = ReqwestTransport::new()
            .send(&HttpRequest::get("http://127.0.0.1:1/"))
            .unwrap_err();
        assert!(matches!(err, HttpError::Network(_)), "{err:?}");
    }
}
