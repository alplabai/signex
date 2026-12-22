//! Whether something is at a path an extension's document is to take, read
//! off the UI thread through the regular-file read port (#4043).

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::Message;
use crate::app::untrusted_file::UntrustedRead;
use crate::io_ports::{LocalRegularFiles, RegularFileRead};

/// The task that looks at `path` and hands `then` whether something is
/// there (`Ok(true)`), nothing is (`Ok(false)`), or why it could not tell.
pub(super) fn something_at(
    path: PathBuf,
    then: impl FnOnce(Result<bool, String>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || look_at(&path))
                .await
                .and_then(|found| found)
        },
        then,
    )
}

/// Blocking: open `path` as a regular file through the port. A file or a
/// folder is something; only "not found" is nothing.
fn look_at(path: &Path) -> Result<bool, String> {
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    match disk.read_head(path, 0) {
        Ok(_) | Err(UntrustedRead::NotARegularFile | UntrustedRead::TooLarge { .. }) => Ok(true),
        Err(UntrustedRead::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(UntrustedRead::Io(error)) => Err(format!(
            "{}: cannot tell whether a file is there: {error}",
            path.display()
        )),
    }
}
