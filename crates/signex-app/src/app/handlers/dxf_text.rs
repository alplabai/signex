//! The one read of a DXF file the user picked (#3750): sheet graphics,
//! board drawings and sketch imports all read through it, with one cap and
//! one decoding. The read is the shell's capped regular-file read, so a
//! pipe or device is refused without blocking. Text outside UTF-8 is
//! decoded lossily: in a DXF it is only ever names and labels.

use std::path::Path;

use crate::app::state::untrusted_file::UntrustedRead;

/// The largest file a DXF import reads: far past any drawing, and a stray
/// pick of a huge file is refused instead of read into memory.
pub(crate) const MAX_DXF_BYTES: u64 = 64 * 1024 * 1024;

/// The text of the DXF file at `path`, or why it was not read (without the
/// path; each caller names the file its own way). Blocking: run it off the
/// UI thread.
pub(crate) fn read_dxf_text(path: &Path) -> Result<String, String> {
    match crate::io_ports::read_capped(path, MAX_DXF_BYTES) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(UntrustedRead::TooLarge { bytes }) => Err(format!(
            "the file is {bytes} bytes, more than the {MAX_DXF_BYTES} a DXF import reads"
        )),
        Err(UntrustedRead::NotARegularFile) => Err("it is not a regular file".to_string()),
        Err(UntrustedRead::Io(error)) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use crate::app::handlers::placement_extras::read_import_text;

    /// The sheet import takes a DXF with text outside UTF-8, as the board
    /// import always did (#3750); it used to refuse the whole file.
    #[test]
    fn a_sheet_import_reads_a_dxf_that_is_not_utf8() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("latin1.dxf");
        // "0\nTEXT\n1\n25°" with the degree sign in Latin-1.
        std::fs::write(&path, b"0\nTEXT\n1\n25\xB0\n").unwrap();

        let text = read_import_text(&path).expect("read lossily");

        assert!(text.starts_with("0\nTEXT\n1\n25"), "{text:?}");
        assert!(text.contains('\u{FFFD}'), "{text:?}");
    }

    /// A pipe picked as a sheet graphic is refused without blocking
    /// (#3750); the read used to wait for a writer forever.
    #[allow(
        clippy::disallowed_methods,
        reason = "the test makes a FIFO with mkfifo"
    )]
    #[cfg(unix)]
    #[test]
    fn a_sheet_import_refuses_a_fifo_without_blocking() {
        let tmp = tempfile::tempdir().unwrap();
        let fifo = tmp.path().join("pipe.dxf");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());

        let read = read_import_text(&fifo);

        assert!(read.is_err(), "{read:?}");
    }
}
