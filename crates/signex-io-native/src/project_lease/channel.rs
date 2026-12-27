//! The files a client attaches to a running app by: the session token of the
//! app's boot and the endpoint it listens at, a Unix socket beside the token
//! or a Windows named pipe. Who may connect is the listener's own check; see
//! `docs/AGENT_SOCKET.md`, "Files" and "Client".

use std::io::Read as _;
use std::path::{Path, PathBuf};

use signex_io::{ChannelAccess, ChannelToken};

use super::files;

/// The token is 64 hex characters; a file larger than this is not one.
const MAX_TOKEN_BYTES: u64 = 256;

/// Is `text` the form of a boot id: 16 lowercase hex characters? An entry file
/// is data another process wrote; this keeps it from naming anything else.
pub(super) fn is_boot_id(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A fresh boot id for a headless run, or `None` when the system has no
/// randomness. Not a secret: it names the registry entry of one run.
pub(super) fn random_boot_id() -> Option<String> {
    let mut raw = [0_u8; 8];
    getrandom::fill(&mut raw).ok()?;
    Some(raw.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The endpoint of `boot_id` in `dir`, as a registry entry names it.
#[cfg(unix)]
pub(super) fn endpoint_name(dir: &Path, boot_id: &str) -> String {
    socket_path(dir, boot_id).to_string_lossy().into_owned()
}

#[cfg(unix)]
fn socket_path(dir: &Path, boot_id: &str) -> PathBuf {
    dir.join(format!("{boot_id}.sock"))
}

/// The endpoint of `boot_id`, as a registry entry names it: a pipe, which is
/// in no folder.
#[cfg(not(unix))]
pub(super) fn endpoint_name(_dir: &Path, boot_id: &str) -> String {
    format!(r"\\.\pipe\signex-agent-{boot_id}")
}

/// Where the session token of `boot_id` is stored, beside the socket.
pub(super) fn token_path(dir: &Path, boot_id: &str) -> PathBuf {
    dir.join(format!("{boot_id}.token"))
}

/// Prepare the folder, store the token and clear the way for the endpoint. A
/// failure part way removes what was made.
pub(super) fn open(dir: &Path, boot_id: &str, token: &ChannelToken) -> Result<String, String> {
    files::prepare_dir(dir)?;
    let opened = files::write_private(&token_path(dir, boot_id), token.as_str().as_bytes())
        // A stale file at the socket's path is removed only if it is our own
        // plain file or socket; a link or another user's file stops the start.
        .and_then(|()| {
            remove_endpoint(dir, boot_id).map_err(|why| format!("cannot listen: {why}"))
        });
    if let Err(why) = opened {
        for left in close(dir, boot_id) {
            tracing::warn!("Agent connections: cleanup: {left}");
        }
        return Err(why);
    }
    Ok(endpoint_name(dir, boot_id))
}

/// Make the bound socket of `boot_id` 0600.
#[cfg(unix)]
pub(super) fn protect(dir: &Path, boot_id: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let private = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(socket_path(dir, boot_id), private).map_err(|error| error.to_string())
}

/// A pipe is made with its access list.
#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the Unix twin, which can fail"
)]
pub(super) fn protect(_dir: &Path, _boot_id: &str) -> Result<(), String> {
    Ok(())
}

/// Remove the token and the socket of `boot_id`; what could not be removed.
pub(super) fn close(dir: &Path, boot_id: &str) -> Vec<String> {
    [
        files::remove_if_ours(&token_path(dir, boot_id)),
        remove_endpoint(dir, boot_id),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect()
}

#[cfg(unix)]
fn remove_endpoint(dir: &Path, boot_id: &str) -> Result<(), String> {
    files::remove_if_ours(&socket_path(dir, boot_id))
}

/// A pipe has no file to remove.
#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the Unix twin, which can fail"
)]
fn remove_endpoint(_dir: &Path, _boot_id: &str) -> Result<(), String> {
    Ok(())
}

/// The endpoint of `boot_id` in `dir` and its session token. The token file
/// must be a plain file of this user that nobody else can read; the endpoint
/// must be the socket of this user (or the pipe) the boot id names.
pub(super) fn access(dir: &Path, boot_id: &str) -> Result<ChannelAccess, String> {
    let token = read_token(&token_path(dir, boot_id))?;
    let endpoint = endpoint_name(dir, boot_id);
    #[cfg(unix)]
    check_socket(&endpoint)?;
    Ok(ChannelAccess {
        endpoint,
        token: ChannelToken::new(token),
    })
}

/// The endpoint must be a socket of this user (not a link or a file put in
/// its place).
#[cfg(unix)]
fn check_socket(endpoint: &str) -> Result<(), String> {
    use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
    let meta = std::fs::symlink_metadata(endpoint)
        .map_err(|error| format!("not attaching: {endpoint}: {error}"))?;
    if !meta.file_type().is_socket() || meta.uid() != files::own_uid() {
        return Err(format!(
            "not attaching: {endpoint} is not a socket of this user"
        ));
    }
    Ok(())
}

/// Read the session token at `path`. It must be a plain file (never a link)
/// of this user that no other user can read, holding 64 hex characters.
fn read_token(path: &Path) -> Result<String, String> {
    let why = |what: &dyn std::fmt::Display| {
        format!("not attaching: the session token {} {what}", path.display())
    };
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        // Never through a link, and never blocking on a pipe planted there.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    {
        if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(why(&"is a link"));
        }
    }
    let file = options
        .open(path)
        .map_err(|error| why(&format!("cannot be opened ({error})")))?;
    let meta = file.metadata().map_err(|error| why(&error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        token_file_verdict(meta.is_file(), meta.uid(), meta.mode(), files::own_uid())
            .map_err(|reason| why(&reason))?;
    }
    #[cfg(not(unix))]
    {
        if !meta.is_file() {
            return Err(why(&"is not a plain file"));
        }
    }
    let mut text = String::new();
    file.take(MAX_TOKEN_BYTES)
        .read_to_string(&mut text)
        .map_err(|error| why(&error))?;
    let is_token = text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    if is_token {
        Ok(text)
    } else {
        Err(why(&"is not a session token"))
    }
}

/// Whether a token file may be read: a plain file of this user with no
/// group or other permission.
#[cfg(unix)]
fn token_file_verdict(
    is_file: bool,
    owner: u32,
    mode: u32,
    own_uid: u32,
) -> Result<(), &'static str> {
    if !is_file {
        return Err("is not a plain file");
    }
    if owner != own_uid {
        return Err("is owned by another user");
    }
    if mode & 0o077 != 0 {
        return Err("can be read by other users (it must be mode 0600)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_runs_do_not_share_a_boot_id_and_only_that_form_is_one() {
        let (a, b) = (random_boot_id().unwrap(), random_boot_id().unwrap());
        assert_ne!(a, b);
        assert!(is_boot_id(&a) && is_boot_id(&b));
        for other in ["", "cc", "../../../../evil", "CCCCCCCCCCCCCCCC"] {
            assert!(!is_boot_id(other), "{other}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_an_own_plain_private_file_is_a_token() {
        assert!(token_file_verdict(true, 501, 0o100600, 501).is_ok());
        assert!(token_file_verdict(true, 501, 0o100400, 501).is_ok());
        let foreign = token_file_verdict(true, 0, 0o100600, 501).unwrap_err();
        assert!(foreign.contains("another user"), "{foreign}");
        for wide in [0o100644, 0o100640, 0o100604, 0o100666] {
            let why = token_file_verdict(true, 501, wide, 501).unwrap_err();
            assert!(why.contains("0600"), "{wide:o}: {why}");
        }
        assert!(token_file_verdict(false, 501, 0o40700, 501).is_err());
    }
}
