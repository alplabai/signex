//! Reading a file whose kind and size nobody vouches for (#3249): a sheet's
//! child, a placed image, a picked font. One open, the decision taken on the
//! handle that was opened, and never more than the cap read.

use std::io::Read;
use std::path::Path;

/// Why [`read_regular_file`] read nothing.
#[derive(Debug)]
pub(crate) enum UntrustedRead {
    /// A FIFO, device, socket or folder: never read.
    NotARegularFile,
    /// Over the cap; `bytes` is the size found (the handle's length, or
    /// what was read when the file grew past it).
    TooLarge {
        bytes: u64,
    },
    Io(std::io::Error),
}

/// Open `path` for reading; on Unix with `O_NONBLOCK`, so a FIFO or device
/// swapped in after a metadata check cannot hang the open.
pub(crate) fn open_nonblocking(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

/// The bytes of the regular file at `path`, at most `max_bytes` of them.
/// The open never blocks on a FIFO, the kind is read from the opened handle,
/// and a file that grows past the cap while it is read is refused.
pub(crate) fn read_regular_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead> {
    let file = open_nonblocking(path).map_err(|error| refused_open(path, error))?;
    let meta = file.metadata().map_err(UntrustedRead::Io)?;
    if !meta.is_file() {
        return Err(UntrustedRead::NotARegularFile);
    }
    if meta.len() > max_bytes {
        return Err(UntrustedRead::TooLarge { bytes: meta.len() });
    }
    // One byte past the cap tells a file that grew from one that fits.
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(UntrustedRead::Io)?;
    if bytes.len() as u64 > max_bytes {
        return Err(UntrustedRead::TooLarge {
            bytes: bytes.len() as u64,
        });
    }
    Ok(bytes)
}

/// Why the open of `path` failed: a folder (Windows refuses to open one for
/// reading) or another non-file is [`UntrustedRead::NotARegularFile`], so a
/// caller treats it as a taken name, not as an IO failure.
pub(crate) fn refused_open(path: &Path, error: std::io::Error) -> UntrustedRead {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => UntrustedRead::NotARegularFile,
        _ => UntrustedRead::Io(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_at_the_cap_is_read_and_one_byte_over_is_refused() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("a.bin");
        std::fs::write(&path, [7_u8; 10]).expect("write");

        assert_eq!(read_regular_file(&path, 10).expect("fits"), vec![7; 10]);
        assert!(matches!(
            read_regular_file(&path, 9),
            Err(UntrustedRead::TooLarge { bytes: 10 })
        ));
    }

    #[test]
    fn a_folder_is_not_a_regular_file() {
        let tmp = tempfile::tempdir().expect("tempdir");

        assert!(matches!(
            read_regular_file(tmp.path(), 10),
            Err(UntrustedRead::NotARegularFile)
        ));
    }

    /// A folder whose open is refused (as Windows refuses every folder) is
    /// still not a regular file, never an IO failure.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_opened_is_not_a_regular_file() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("tempdir");
        let folder = tmp.path().join("locked");
        std::fs::create_dir(&folder).expect("mkdir");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).expect("chmod");

        let read = read_regular_file(&folder, 10);

        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        assert!(
            matches!(read, Err(UntrustedRead::NotARegularFile)),
            "{read:?}"
        );
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "the test makes a FIFO with mkfifo"
    )]
    #[cfg(unix)]
    #[test]
    fn a_fifo_with_no_writer_is_refused_without_blocking() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let fifo = tmp.path().join("pipe.png");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());

        assert!(matches!(
            read_regular_file(&fifo, 10),
            Err(UntrustedRead::NotARegularFile)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_device_is_never_read() {
        assert!(matches!(
            read_regular_file(Path::new("/dev/zero"), 10),
            Err(UntrustedRead::NotARegularFile)
        ));
    }
}
