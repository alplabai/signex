//! The Unix socket: `<runtime dir>/<boot id>.sock`, mode 0600, in a folder that
//! is mode 0700 and ours. The peer's user id comes from the kernel
//! (`getpeereid` on macOS, `SO_PEERCRED` on Linux, through tokio) and must be
//! ours.

use std::io;

use tokio::net::{UnixListener, UnixStream};

/// Whether a connection from user `peer_uid` may be served by a process of
/// user `own_uid`: only the same user. The one decision, apart from reading
/// the ids, so it is tested alone.
pub(in crate::app::agent) fn peer_allowed(peer_uid: u32, own_uid: u32) -> bool {
    peer_uid == own_uid
}

fn own_uid() -> u32 {
    // SAFETY: `geteuid` takes no arguments, cannot fail and touches no memory.
    unsafe { libc::geteuid() }
}

pub(in crate::app::agent) enum Accepted {
    Connection {
        conn: UnixStream,
        pid: Option<u32>,
    },
    /// A peer that is not the user running the app, or whose user the system
    /// could not tell. Nothing was read from it.
    Refused {
        pid: Option<u32>,
        reason: String,
    },
}

pub(in crate::app::agent) struct Listener {
    inner: UnixListener,
    own_uid: u32,
}

impl Listener {
    /// Bind the socket at `endpoint`. The lease made way for it: a stale file
    /// of ours there is gone (`ProjectLease::open_channel`).
    ///
    /// The socket is made with the process's umask, and the lease `chmod`s it
    /// 0600 right after (`ProjectLease::protect_channel`, called by `start`).
    /// A `umask` call would be process-wide and race every other thread that
    /// creates a file, so it is not used: until the `chmod` the socket is
    /// still unreachable to others, because its folder is ours and mode 0700
    /// (which the lease checked before this runs).
    pub(in crate::app::agent) fn bind(endpoint: &str) -> io::Result<Self> {
        let inner = UnixListener::bind(endpoint)?;
        Ok(Self {
            inner,
            own_uid: own_uid(),
        })
    }

    pub(in crate::app::agent) async fn accept(&mut self) -> io::Result<Accepted> {
        let (conn, _) = self.inner.accept().await?;
        let cred = match conn.peer_cred() {
            Ok(cred) => cred,
            Err(error) => {
                return Ok(Accepted::Refused {
                    pid: None,
                    reason: format!("the peer's user could not be read: {error}"),
                });
            }
        };
        let pid = cred.pid().and_then(|pid| u32::try_from(pid).ok());
        if peer_allowed(cred.uid(), self.own_uid) {
            Ok(Accepted::Connection { conn, pid })
        } else {
            Ok(Accepted::Refused {
                pid,
                reason: format!(
                    "user {} is not the user running Signex ({})",
                    cred.uid(),
                    self.own_uid
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The peer's user comes from the kernel; faking another one in a test is
    /// not possible, so the decision made on it is tested alone, and that the
    /// listener reads the kernel's answer for our own connection.
    #[test]
    fn only_the_user_running_the_app_is_served() {
        assert!(peer_allowed(501, 501));
        assert!(peer_allowed(0, 0));
        assert!(!peer_allowed(0, 501), "root is another user");
        assert!(!peer_allowed(502, 501));
        assert!(!peer_allowed(501, 0));
        assert!(!peer_allowed(u32::MAX, 501));
    }

    #[test]
    fn a_bound_socket_is_0600_and_sits_in_a_0700_folder_whatever_the_umask() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = tempfile::Builder::new()
            .prefix("snx-1924-bind")
            .tempdir()
            .unwrap();
        let dir = root.path().join("run");
        let lease = crate::configure::native::native_project_lease_in(dir.clone(), Vec::new());
        let token = signex_io::ChannelToken::new("a token");
        let endpoint =
            signex_io::answer_inline(|reply| lease.open_channel("bound".into(), token, reply))
                .expect("answered")
                .expect("made way");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = rt.enter();
        let _listener = Listener::bind(&endpoint).expect("bound");
        signex_io::answer_inline(|reply| lease.protect_channel("bound".into(), reply))
            .expect("answered")
            .expect("made private");
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(Path::new(&endpoint)), 0o600);
    }

    #[test]
    fn our_own_connection_reports_our_user_and_pid() {
        let dir = tempfile::Builder::new()
            .prefix("snx-1924-peer")
            .tempdir()
            .unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let socket = dir.path().join("peer.sock").to_string_lossy().into_owned();
            let mut listener = Listener::bind(&socket).expect("bound");
            let client = tokio::net::UnixStream::connect(&socket).await.unwrap();
            let accepted = listener.accept().await.unwrap();
            let Accepted::Connection { pid, .. } = accepted else {
                panic!("our own connection was refused");
            };
            assert_eq!(pid, Some(std::process::id()));
            drop(client);
        });
    }
}
