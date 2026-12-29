//! Idle poll for open documents changed on disk (#1877).
//!
//! The save-time check (#1826) finds an outside change only when the user
//! saves. This is the earlier warning: each poll tick re-reads the files of
//! open schematic and board tabs off the UI thread, and a file that no longer
//! holds what the document knew raises the same card a save would, once per
//! change. The open Design Notebooks are polled on the same tick by their
//! own slice (`notebook_tab::disk`, #3082). Files with a write in flight are not read: the save ledger holds
//! them, and their own completion records the new baseline. Nor are the files
//! of a running rename or delete (write-ledger.md, E4 10). Which files are
//! read and which change is told is decided in `app/state/disk_watch.rs`.

use std::time::Duration;

use iced::Task;

use super::save::file_label;
use crate::app::state::ErrorNotice;
use crate::app::state::disk_watch::{DiskCheck, DiskRead};
use crate::app::{FileMsg, Message, Signex};
use crate::persist::{ContentHash, DiskDrift};

/// A file modified more recently than this may still change within the
/// timestamp's resolution, so its stamp is not trusted.
const RACY_WINDOW: Duration = Duration::from_secs(2);

/// Blocking half; run it on a worker. A file whose stamp matches the cached
/// one keeps its cached hash; the hash, not the stamp, decides what changed.
fn read_all(paths: Vec<DiskCheck>) -> Vec<DiskRead> {
    paths
        .into_iter()
        .filter_map(|(path, cached)| {
            let stamp = std::fs::metadata(&path)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?)));
            if let (Some(now), Some((old, hash))) = (stamp, cached)
                && now == old
            {
                return Some((path, Ok(hash), Some(now)));
            }
            let seen = match std::fs::read(&path) {
                Ok(bytes) => Ok(ContentHash::of(&bytes)),
                // Absence is told apart from a gone folder the way a save does.
                Err(_) => match crate::persist::drift_from(&path, &[]) {
                    Ok(Some(gone @ (DiskDrift::Missing | DiskDrift::FolderMissing))) => Err(gone),
                    // Unreadable for another reason: say nothing.
                    _ => return None,
                },
            };
            let reusable = stamp.filter(|(_, mtime)| {
                seen.is_ok() && mtime.elapsed().is_ok_and(|age| age > RACY_WINDOW)
            });
            Some((path, seen, reusable))
        })
        .collect()
}

impl Signex {
    /// Poll tick: re-read the open documents' files, unless the last pass is
    /// still running, and the open Design Notebooks' files (#3082).
    pub(crate) fn start_document_disk_poll(&mut self) -> Task<Message> {
        start_document_disk_poll(self)
    }

    /// The poll of the open sheets' and boards' files.
    fn start_sheet_and_board_disk_poll(&mut self) -> Task<Message> {
        start_sheet_and_board_disk_poll(self)
    }

    pub(crate) fn handle_document_disk_polled(&mut self, seen: Vec<DiskRead>) -> Task<Message> {
        handle_document_disk_polled(self, seen)
    }
}

fn start_document_disk_poll(app: &mut Signex) -> Task<Message> {
    let notebooks = app.start_notebook_disk_poll();
    Task::batch([notebooks, app.start_sheet_and_board_disk_poll()])
}

fn start_sheet_and_board_disk_poll(app: &mut Signex) -> Task<Message> {
    let work = app.document_state.begin_disk_poll();
    if work.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            // ast-grep-ignore: no-raw-blocking-spawn (read_all does file IO itself; census edit rule)
            tokio::task::spawn_blocking(move || read_all(work))
                .await
                .unwrap_or_default()
        },
        |seen| Message::File(FileMsg::DocumentDiskPolled(seen)),
    )
}

fn handle_document_disk_polled(app: &mut Signex, seen: Vec<DiskRead>) -> Task<Message> {
    let is_card_up = app.document_view.error_notice.is_some();
    if let Some((path, drift)) = app.document_state.disk_poll_ended(seen, is_card_up) {
        crate::diagnostics::log_warning(format!(
            "[disk] {} {}; nothing was changed in the open document",
            file_label(&path),
            drift.describe()
        ));
        app.document_view.error_notice = Some(ErrorNotice::disk_changed(path, drift));
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_unchanged_file_is_not_read_again_but_a_new_one_is() {
        let dir = std::env::temp_dir().join(format!("snx-poll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.snxsch");
        std::fs::write(&path, b"one").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        let stamp = (meta.len(), meta.modified().unwrap());
        // A cached hash that does not match the bytes proves the gate was used.
        let fake = ContentHash::of(b"cached");
        let out = read_all(vec![(path.clone(), Some((stamp, fake)))]);
        assert_eq!(out[0].1, Ok(fake));
        // A different stamp forces a real read.
        let stale = (stamp.0 + 1, stamp.1);
        let out = read_all(vec![(path, Some((stale, fake)))]);
        assert_eq!(out[0].1, Ok(ContentHash::of(b"one")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
