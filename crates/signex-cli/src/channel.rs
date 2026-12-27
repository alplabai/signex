//! The client's own transport on the agent channel (#1924): one connection to
//! a running app. Who has a project, the endpoint and the session token come
//! from the `ProjectLease` port, whose adapter makes the checks a client owes
//! (`docs/AGENT_SOCKET.md`, "Client").

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::sync::mpsc;
use std::time::Duration;

use signex_app::keymap::permission::AgentPermissionMode;
use signex_commands::agent::{MAX_REPLY_BYTES, Reply, RequestForm, parse_reply, request_line};
use signex_io::{ProjectLease, RunningApp, answer_inline};

/// How long a reply may take before the client gives up. The app answers
/// inside its update loop, so a long edit list can take a while.
const REPLY_TIMEOUT: Duration = Duration::from_secs(120);

/// How long a connect may take: a socket whose backlog is full blocks it.
#[cfg(unix)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// One open connection to a running app. Replies are read by a thread of
/// their own, so a wait for one is bounded on every platform. That thread
/// reads only once a request is written: Windows runs the calls on one pipe
/// one at a time, copies of its handle included, so a read already waiting
/// would hold the write back for ever.
pub struct Connection {
    writer: Stream,
    /// One message per request written: read its reply. Dropping it ends the
    /// reading thread, and with it the connection.
    sent: mpsc::Sender<()>,
    replies: mpsc::Receiver<Result<String, String>>,
    token: String,
    form: RequestForm,
    timeout: Duration,
    /// A request failed: see [`Connection::ask`].
    broken: bool,
    /// The client name and rights sent with every request, for the app's
    /// access journal (#2253).
    identity: Option<(String, Vec<String>)>,
    /// The run's permission mode, sent with every request (#2274): the app
    /// applies the stricter of it and the person's.
    mode: Option<AgentPermissionMode>,
}

impl Connection {
    /// Connect to `app`, which `lease` found holding the project, with the
    /// session token `lease` reads for it.
    ///
    /// # Errors
    ///
    /// The token or the endpoint fails a check, or the app does not answer.
    pub fn to(lease: &dyn ProjectLease, app: &RunningApp) -> Result<Self, String> {
        let access = answer_inline(|reply| lease.channel_access(app.clone(), reply))
            .map_err(|_| "not attaching: the running Signex could not be looked up")??;
        let stream = open_stream(&access.endpoint)?;
        Ok(Self {
            form: RequestForm::for_app(app.protocol.as_deref()),
            ..Self::new(stream, access.token.as_str().to_string())?
        })
    }

    fn new(stream: Stream, token: String) -> Result<Self, String> {
        let reader = stream
            .try_clone()
            .map_err(|error| format!("cannot read from the running Signex: {error}"))?;
        let (sender, replies) = mpsc::channel();
        let (sent, requests) = mpsc::channel();
        let reader = ReplyReader {
            stream: reader,
            requests,
        };
        std::thread::spawn(move || read_replies(reader, &sender));
        Ok(Self {
            writer: stream,
            sent,
            replies,
            token,
            form: RequestForm::Unversioned,
            timeout: REPLY_TIMEOUT,
            broken: false,
            identity: None,
            mode: None,
        })
    }

    /// Send `client` (the program's name) and `claimed_rights` (what the run
    /// may do) with every request; the app records them in its access journal.
    /// The app trusts neither: its own checks apply on top.
    #[must_use]
    pub fn with_identity(mut self, client: String, claimed_rights: Vec<String>) -> Self {
        self.identity = Some((client, claimed_rights));
        self
    }

    /// Send `mode` with every request; the app can only make it stricter.
    #[must_use]
    pub fn with_mode(mut self, mode: AgentPermissionMode) -> Self {
        self.mode = Some(mode);
        self
    }

    /// Wait at most `timeout` for a reply, instead of the default.
    #[must_use]
    pub fn with_reply_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Send one command and read its reply. Replies are matched to requests
    /// by order, so after any failure (a timeout above all: the reply may still
    /// arrive) the connection is broken for good: a late reply must never be
    /// taken for the answer to the next request. Every later `ask` fails.
    pub fn ask(&mut self, id: &str, operands: &[(String, String)]) -> Result<Reply, String> {
        if self.broken {
            return Err(
                "the connection to the running Signex failed earlier in this run, so nothing \
                 more is sent on it"
                    .into(),
            );
        }
        let line = request_line(
            self.form,
            &self.token,
            id,
            operands,
            self.identity.as_ref(),
            self.mode,
        )?;
        let outcome = self.exchange(id, &line);
        self.broken = outcome.is_err();
        outcome
    }

    fn exchange(&mut self, id: &str, line: &str) -> Result<Reply, String> {
        self.writer
            .write_all(line.as_bytes())
            .and_then(|()| self.writer.write_all(b"\n"))
            .and_then(|()| self.writer.flush())
            .map_err(|error| format!("sending to the running Signex: {error}"))?;
        self.sent
            .send(())
            .map_err(|_| "the connection to the running Signex ended".to_string())?;
        let reply = match self.replies.recv_timeout(self.timeout) {
            Ok(reply) => parse_reply(reply?.trim_end())?,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "the running Signex did not answer within {} s",
                    self.timeout.as_secs_f32()
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("the connection to the running Signex ended".into());
            }
        };
        // The app names the command it answers; another one is not our reply.
        match reply.id.as_deref() {
            Some(answered) if answered != id => Err(format!(
                "the running Signex answered `{answered}` to a request for `{id}`"
            )),
            _ => Ok(reply),
        }
    }
}

/// The reading side of a [`Connection`]: its stream, and one message per
/// request written, each a reply line to read.
struct ReplyReader {
    stream: Stream,
    requests: mpsc::Receiver<()>,
}

/// Read one reply line of the stream for each request written and send it,
/// until the stream ends or the connection is dropped.
fn read_replies(replies: ReplyReader, sender: &mpsc::Sender<Result<String, String>>) {
    let ReplyReader { stream, requests } = replies;
    let mut reader = BufReader::new(stream);
    while requests.recv().is_ok() {
        let mut line = String::new();
        let read = (&mut reader).take(MAX_REPLY_BYTES).read_line(&mut line);
        let item = match read {
            Ok(0) => Err("the running Signex closed the connection without a reply".to_string()),
            Ok(_) if !line.ends_with('\n') => {
                Err("the running Signex sent a reply that is cut off".to_string())
            }
            Ok(_) => Ok(line),
            Err(error) => Err(format!("reading the running Signex's reply: {error}")),
        };
        let last = item.is_err();
        if sender.send(item).is_err() || last {
            return;
        }
    }
}

/// Run `work` on a thread of its own and wait at most `limit` for it. A blocked
/// call is left behind (the thread ends when it returns), not waited for.
#[cfg(any(unix, test))]
fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(work()).ok());
    receiver
        .recv_timeout(limit)
        .map_err(|_| format!("timed out after {} s", limit.as_secs_f32()))
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;

/// Connect to the socket, which the lease has checked is this user's.
#[cfg(unix)]
fn open_stream(endpoint: &str) -> Result<Stream, String> {
    let path = endpoint.to_string();
    let stream = within(CONNECT_TIMEOUT, move || Stream::connect(path))
        .map_err(|why| format!("cannot connect to {endpoint}: {why}"))?
        .map_err(|error| format!("cannot connect to {endpoint}: {error}"))?;
    stream
        .set_write_timeout(Some(REPLY_TIMEOUT))
        .map_err(|error| format!("cannot set a timeout on {endpoint}: {error}"))?;
    Ok(stream)
}

#[cfg(windows)]
type Stream = std::fs::File;

/// Open the pipe of the boot id for identification only, so a server that
/// squats the name cannot act as this user.
#[cfg(windows)]
fn open_stream(pipe: &str) -> Result<Stream, String> {
    use std::os::windows::fs::OpenOptionsExt as _;
    /// `SECURITY_IDENTIFICATION` (`SecurityIdentification << 16`).
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe)
        .map_err(|error| format!("cannot connect to {pipe}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_blocks_is_given_up_on_after_its_limit() {
        let slow = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(5));
        });
        assert!(slow.unwrap_err().contains("timed out"));
        let fast = within(Duration::from_secs(5), || 7);
        assert_eq!(fast, Ok(7));
    }

    /// What a connection writes on its socket for one `apply_edits`.
    #[cfg(unix)]
    fn sent_line(change: impl FnOnce(Connection) -> Connection) -> String {
        let (client, server) = Stream::pair().expect("a socket pair");
        let app = std::thread::spawn(move || {
            let mut server = BufReader::new(server);
            let mut line = String::new();
            server.read_line(&mut line).expect("a request");
            let reply = r#"{"id":null,"status":"ran","messages":[],"changed":[]}"#;
            writeln!(server.get_mut(), "{reply}").expect("sent");
            line
        });
        let connection = Connection::new(client, "tok".into()).expect("a connection");
        let operands = [
            ("document".to_string(), "doc".to_string()),
            (
                "edits".to_string(),
                r#"[{"id":"undo","args":{}}]"#.to_string(),
            ),
            ("expect_revision".to_string(), "3".to_string()),
        ];
        change(connection)
            .ask("apply_edits", &operands)
            .expect("answered");
        app.join().expect("the app's side")
    }

    /// The bytes an app that names no protocol version is sent: those
    /// written before the wire had one.
    #[cfg(unix)]
    #[test]
    fn a_connection_writes_the_unversioned_request_bytes() {
        assert_eq!(
            sent_line(|plain| plain),
            concat!(
                r#"{"args":{"document":"doc","edits":[{"args":{},"id":"undo"}],"expect_revision":"3"},"id":"apply_edits","token":"tok"}"#,
                "\n"
            )
        );
        let named = sent_line(|plain| {
            plain
                .with_identity("signex-cli".into(), vec!["read".into(), "edit".into()])
                .with_mode(AgentPermissionMode::AutoEdit)
        });
        assert_eq!(
            named,
            concat!(
                r#"{"args":{"document":"doc","edits":[{"args":{},"id":"undo"}],"expect_revision":"3"},"client":"signex-cli","grants":["read","edit"],"id":"apply_edits","mode":"auto-edit","token":"tok"}"#,
                "\n"
            )
        );
    }

    /// An app that accepts and never answers must not hang a run.
    #[cfg(unix)]
    #[test]
    fn a_reply_that_never_comes_is_given_up_on() {
        let (client, _silent) = Stream::pair().expect("a socket pair");
        let mut connection = Connection::new(client, "tok".into())
            .expect("a connection")
            .with_reply_timeout(Duration::from_millis(100));

        let started = std::time::Instant::now();
        let why = connection.ask("list_documents", &[]).unwrap_err();

        assert!(why.contains("did not answer"), "{why}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// Replies are matched to requests by order. A reply that comes after its
    /// request timed out must not be taken for the answer to the next one: it
    /// would let a check of one document pass for another's.
    #[cfg(unix)]
    #[test]
    fn a_late_reply_is_never_taken_for_the_answer_to_the_next_request() {
        let (client, mut app) = Stream::pair().expect("a socket pair");
        let mut connection = Connection::new(client, "tok".into())
            .expect("a connection")
            .with_reply_timeout(Duration::from_millis(100));
        let first = connection.ask("read_document", &[]).unwrap_err();
        assert!(first.contains("did not answer"), "{first}");

        // The first reply comes now; the second request must not receive it.
        let late = r#"{"id":"read_document","status":"answered","data":{"revision":1},"messages":[],"changed":[]}"#;
        writeln!(app, "{late}").expect("sent");
        let second = connection.ask("read_document", &[]);

        let why = second.expect_err("a late reply was taken for the next answer");
        assert!(why.contains("failed earlier"), "{why}");
    }

    /// The client's own exchange over a real pipe. The app's side reads the
    /// request before it answers, as the listener does.
    #[cfg(windows)]
    #[test]
    fn requests_on_a_windows_pipe_are_sent_and_answered_in_turn() {
        let name = format!(r"\\.\pipe\signex-client-test-{}", std::process::id());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let _entered = runtime.enter();
        let server = tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .expect("a pipe");
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            let mut asked = Connection::new(open_stream(&name).expect("opened"), "t".into())
                .expect("a connection")
                .with_reply_timeout(Duration::from_secs(10));
            // Time for a reader that does not wait to block the pipe.
            std::thread::sleep(Duration::from_millis(200));
            for _ in 0..2 {
                let reply = asked.ask("list_documents", &[]);
                done.send(reply.map(|reply| reply.id)).ok();
            }
        });
        runtime.block_on(async {
            use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
            let served = async {
                server.connect().await.expect("connected");
                let mut server = tokio::io::BufReader::new(server);
                for _ in 0..2 {
                    let mut line = String::new();
                    server.read_line(&mut line).await.expect("a request");
                    assert!(line.contains("list_documents"), "{line}");
                    let reply = concat!(
                        r#"{"id":"list_documents","status":"answered","messages":[],"changed":[]}"#,
                        "\n"
                    );
                    let sent = server.get_mut().write_all(reply.as_bytes()).await;
                    sent.expect("sent");
                }
                let mut rest = String::new();
                let read = server.read_line(&mut rest).await;
                assert!(
                    matches!(read, Ok(0) | Err(_)),
                    "dropping it closes the pipe"
                );
            };
            tokio::time::timeout(Duration::from_secs(20), served)
                .await
                .expect("the request arrived, and the dropped connection closed");
        });
        for _ in 0..2 {
            let reply = finished
                .recv_timeout(Duration::from_secs(5))
                .expect("asked");
            assert_eq!(reply, Ok(Some("list_documents".to_string())));
        }
    }

    /// The same exchange on a unix socket, and dropping the connection closes
    /// it at once: no reading thread keeps a copy of the socket open.
    #[cfg(unix)]
    #[test]
    fn requests_on_a_unix_socket_are_answered_in_turn_and_a_drop_closes_it() {
        let (client, server) = Stream::pair().expect("a socket pair");
        server
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("a read timeout");
        let mut asked = Connection::new(client, "t".into())
            .expect("a connection")
            .with_reply_timeout(Duration::from_secs(10));
        let (done, served) = mpsc::channel();
        std::thread::spawn(move || {
            let mut server = BufReader::new(server);
            for _ in 0..2 {
                let mut line = String::new();
                server.read_line(&mut line).expect("a request");
                assert!(line.contains("list_documents"), "{line}");
                let reply = concat!(
                    r#"{"id":"list_documents","status":"answered","messages":[],"changed":[]}"#,
                    "\n"
                );
                server.get_mut().write_all(reply.as_bytes()).expect("sent");
            }
            let mut rest = String::new();
            done.send(server.read_line(&mut rest).map_err(|error| error.kind()))
                .ok();
        });
        for _ in 0..2 {
            let reply = asked.ask("list_documents", &[]);
            assert_eq!(
                reply.map(|reply| reply.id),
                Ok(Some("list_documents".to_string()))
            );
        }
        drop(asked);
        let closed = served
            .recv_timeout(Duration::from_secs(10))
            .expect("the server read on");
        assert_eq!(closed, Ok(0), "dropping the connection closes the socket");
    }
}
