//! The listener, as an iced `Subscription` (#1924). One future owns the
//! socket, every connection and the files in the runtime directory: when the
//! setting goes off the runtime drops the subscription, and with it the
//! listener, the connections and (through [`Guard`]) the socket, the token and
//! the registry entries. A connection only frames lines: each becomes a
//! `Message::Agent` that `Signex::update` answers, so nothing here touches the
//! app's state. See `docs/AGENT_SOCKET.md`.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;

use iced::Subscription;
use iced::futures::channel::mpsc;
use iced::futures::stream::FuturesUnordered;
use iced::futures::{SinkExt as _, Stream, StreamExt as _};
use signex_commands::agent::MAX_REQUEST_BYTES;
use signex_io::{ChannelToken, Lost, ProjectLease, answer_inline};
use tokio::io::{
    AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader,
};

use super::token::Token;
use super::transport::{Accepted, Listener};
use super::{AgentCall, AgentMsg, AgentReply, ConnectionId, Input};
use crate::app::Message;

/// How many agent connections are served at once; more are dropped.
pub(super) const MAX_CONNECTIONS: usize = 8;

/// How long a connection may sit without sending a request.
pub(super) const IDLE_TIMEOUT: Duration = Duration::from_secs(120);

/// How much of an oversized request is read and dropped, and for how long,
/// before its connection is closed.
const MAX_DRAINED_BYTES: u64 = 64 * 1024 * 1024;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// How long writing one reply may take; a client that does not read its
/// replies is dropped after it.
pub(super) const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// Failed accepts in a row before the listener gives up.
const MAX_ACCEPT_FAILURES: u32 = 20;

/// What one run of the listener is made from. Its identity (the subscription's)
/// is the boot id and the token: a new boot or token is a new listener.
#[derive(Clone)]
pub(super) struct ListenerConfig {
    pub(super) boot_id: String,
    pub(super) token: Token,
    /// Keeps the token where clients read it, and names the endpoint.
    pub(super) lease: Arc<dyn ProjectLease>,
}

impl Hash for ListenerConfig {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.boot_id.hash(state);
        self.token.hash(state);
    }
}

/// The subscription that runs the listener, or none while `config` is `None`.
pub(super) fn subscription(config: Option<ListenerConfig>) -> Subscription<Message> {
    match config {
        Some(config) => Subscription::run_with(config, |config| run(config.clone())),
        None => Subscription::none(),
    }
}

fn run(config: ListenerConfig) -> impl Stream<Item = Message> {
    iced::stream::channel(16, async move |out| serve(config, out).await)
}

/// Removes this boot's token, socket and registry entries when the listener
/// ends, however it ends: the setting went off, the app is quitting or the
/// runtime dropped the task.
struct Guard {
    boot_id: String,
    lease: Arc<dyn ProjectLease>,
}

impl Drop for Guard {
    /// The entries stay: the app still has its projects open, and the next
    /// registry write makes them the entries of an app that does not listen.
    fn drop(&mut self) {
        cleanup(&*self.lease, &self.boot_id, false);
    }
}

/// Remove the token and the socket of `boot_id`, and with `entries` the
/// registry entries of this process (the app is quitting). A registry write
/// that runs after it can still land; the quit path cleans again. Safe to
/// repeat; what cannot be removed is said in Messages.
pub(super) fn cleanup(lease: &dyn ProjectLease, boot_id: &str, entries: bool) {
    let left = answer_inline(|reply| lease.close_channel(boot_id.to_string(), entries, reply))
        .unwrap_or_else(|Lost| vec!["the removal did not answer".to_string()]);
    for why in left {
        crate::diagnostics::log_warning(format!("Agent connections: cleanup: {why}"));
    }
}

/// Store the token and bind the endpoint, off the update thread. The guard is
/// made before the bind, so a failure there removes the token.
async fn start(config: &ListenerConfig) -> Result<(Listener, Guard, String), String> {
    let config = config.clone();
    crate::io_ports::worker::run_job(move || {
        let token = ChannelToken::new(config.token.as_str());
        let endpoint = answer_inline(|reply| {
            config
                .lease
                .open_channel(config.boot_id.clone(), token, reply);
        })
        .map_err(|Lost| "the runtime folder did not answer".to_string())??;
        let guard = Guard {
            boot_id: config.boot_id.clone(),
            lease: Arc::clone(&config.lease),
        };
        let listener =
            Listener::bind(&endpoint).map_err(|error| format!("cannot listen: {error}"))?;
        answer_inline(|reply| config.lease.protect_channel(config.boot_id.clone(), reply))
            .map_err(|Lost| "the runtime folder did not answer".to_string())?
            .map_err(|why| format!("cannot listen: {why}"))?;
        Ok((listener, guard, endpoint))
    })
    .await
    .map_err(|error| format!("the listener's start did not finish: {error}"))?
}

/// Run the listener until its future is dropped (or it fails): bind, say so,
/// then accept and serve connections.
pub(super) async fn serve(config: ListenerConfig, mut out: mpsc::Sender<Message>) {
    let (mut listener, _guard, endpoint) = match start(&config).await {
        Ok(started) => started,
        Err(reason) => {
            let boot_id = config.boot_id.clone();
            say(&mut out, AgentMsg::ListenerFailed { boot_id, reason }).await;
            return;
        }
    };
    let boot_id = config.boot_id.clone();
    if !say(&mut out, AgentMsg::ListenerStarted { boot_id, endpoint }).await {
        return;
    }
    let mut connections = FuturesUnordered::new();
    // The number the last served connection took (#3701).
    let mut numbered = 0_u64;
    let mut failures = 0_u32;
    let mut healthy = false;
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Err(error) => {
                    failures += 1;
                    if failures > MAX_ACCEPT_FAILURES {
                        let boot_id = config.boot_id.clone();
                        let reason = format!("accept failed: {error}");
                        say(&mut out, AgentMsg::ListenerFailed { boot_id, reason }).await;
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Ok(Accepted::Refused { pid, reason }) => {
                    failures = 0;
                    if !say(&mut out, AgentMsg::PeerRefused { pid, reason }).await {
                        return;
                    }
                }
                Ok(Accepted::Connection { conn, pid }) => {
                    failures = 0;
                    if !healthy {
                        // The first connection shows the listener works.
                        healthy = true;
                        let boot_id = config.boot_id.clone();
                        if !say(&mut out, AgentMsg::ListenerHealthy { boot_id }).await {
                            return;
                        }
                    }
                    if connections.len() >= MAX_CONNECTIONS {
                        drop(conn);
                        let reason = format!("more than {MAX_CONNECTIONS} connections at once");
                        if !say(&mut out, AgentMsg::PeerRefused { pid, reason }).await {
                            return;
                        }
                    } else {
                        if !say(&mut out, AgentMsg::ConnectionOpened { pid }).await {
                            return;
                        }
                        numbered += 1;
                        let connection = ConnectionId::new(&config.boot_id, numbered);
                        let served = out.clone();
                        connections.push(async move {
                            serve_connection(conn, (pid, connection.clone()), served).await;
                            (pid, connection)
                        });
                    }
                }
            },
            Some((pid, connection)) = connections.next(), if !connections.is_empty() => {
                if !say(&mut out, AgentMsg::ConnectionClosed { pid, connection }).await {
                    return;
                }
            }
        }
    }
}

/// Send `msg` to the app; `false` once the app is no longer listening.
async fn say(out: &mut mpsc::Sender<Message>, msg: AgentMsg) -> bool {
    out.send(Message::Agent(msg)).await.is_ok()
}

/// One connection: each line is a request, answered by one line, in order.
/// The connection ends when the client closes it, sits idle too long, sends a
/// line over the limit or the app stops answering.
/// `peer` is the client's process and the connection's id.
pub(super) async fn serve_connection<S>(
    stream: S,
    peer: (Option<u32>, ConnectionId),
    out: mpsc::Sender<Message>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    serve_connection_within(stream, peer, out, WRITE_TIMEOUT).await;
}

/// [`serve_connection`] closing the connection when a reply takes longer than
/// `write_timeout` to write.
pub(super) async fn serve_connection_within<S>(
    stream: S,
    (pid, connection): (Option<u32>, ConnectionId),
    mut out: mpsc::Sender<Message>,
    write_timeout: Duration,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (read, mut write) = tokio::io::split(stream);
    let mut read = BufReader::new(read);
    loop {
        let Some(input) = read_input(&mut read).await else {
            return;
        };
        // After a line over the limit the bytes cannot be framed again.
        let last = matches!(input, Input::Oversized);
        let (reply, answer) = AgentReply::channel_on(connection.clone());
        if !say(&mut out, AgentMsg::Request(AgentCall { pid, input, reply })).await {
            return;
        }
        let Ok(line) = answer.await else {
            return;
        };
        let written = async {
            write.write_all(line.as_bytes()).await?;
            write.write_all(b"\n").await?;
            write.flush().await
        };
        // A client that does not read must not hold its slot for ever.
        if !matches!(
            tokio::time::timeout(write_timeout, written).await,
            Ok(Ok(()))
        ) {
            return;
        }
        if last {
            refuse_the_rest(write, read).await;
            return;
        }
    }
}

/// End a connection whose request was over the limit: the client gets its
/// reply and the end of the stream, then what it was still sending is read
/// and dropped for a short while, so closing does not reset the connection
/// before the reply is read.
async fn refuse_the_rest<W, R>(mut write: W, mut read: BufReader<R>)
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    write.shutdown().await.ok();
    let mut limited = (&mut read).take(MAX_DRAINED_BYTES);
    let mut sink = tokio::io::sink();
    let rest = tokio::io::copy(&mut limited, &mut sink);
    tokio::time::timeout(DRAIN_TIMEOUT, rest).await.ok();
}

/// The next request line: at most [`MAX_REQUEST_BYTES`] of it is read. `None`
/// when the client is gone, idle for [`IDLE_TIMEOUT`] or unreadable.
async fn read_input<R>(read: &mut BufReader<R>) -> Option<Input>
where
    R: AsyncRead + Unpin,
{
    let mut line = Vec::new();
    // Room for the newline and an optional carriage return.
    let window = (MAX_REQUEST_BYTES + 2) as u64;
    let mut limited = (&mut *read).take(window);
    let next = limited.read_until(b'\n', &mut line);
    match tokio::time::timeout(IDLE_TIMEOUT, next).await {
        Err(_) | Ok(Err(_)) | Ok(Ok(0)) => return None,
        Ok(Ok(_)) => {}
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    if line.len() > MAX_REQUEST_BYTES {
        return Some(Input::Oversized);
    }
    Some(match String::from_utf8(line) {
        Ok(text) => Input::Line(text),
        Err(_) => Input::NotUtf8,
    })
}
