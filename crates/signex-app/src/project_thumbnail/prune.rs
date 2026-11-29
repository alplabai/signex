//! Pruning the thumbnail cache (#2694): a cache file whose project is no
//! longer recent or pinned is deleted, so the folder does not only grow.
//! Every change to the recent or pinned list, and boot, starts one prune
//! off the UI thread; a prune removes a file only while no later list
//! change has started another, so a file a newer list keeps is never
//! removed. Rules: `docs/PROJECT_THUMBNAILS.md`, "Pruning".

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use iced::Task;
use signex_i18n::{ids, t};

use super::{ProjectThumbnailMsg, cache, message};
use crate::app::{Message, Signex};

/// The newest prune ticket taken. The prunes' own lock, not the prefs
/// writes' one: a prune holds it only around a single file's removal.
static NEWEST_PRUNE: Mutex<u64> = Mutex::new(0);

fn newest_prune() -> MutexGuard<'static, u64> {
    NEWEST_PRUNE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A prune's place in the order the lists changed, taken on the UI thread
/// with the list change. A prune removes a file only while its ticket is
/// still the newest, checked under the lock around that one removal, so a
/// list change taken after the check waits for at most one removal and the
/// prune stops before the next.
#[derive(Debug)]
pub(crate) struct PruneTicket(u64);

impl PruneTicket {
    /// Take the next ticket. Call on the UI thread, with the list change.
    pub(crate) fn take() -> Self {
        let mut newest = newest_prune();
        *newest += 1;
        Self(*newest)
    }

    /// Whether no later ticket was taken.
    pub(crate) fn is_newest(&self) -> bool {
        *newest_prune() == self.0
    }

    /// Remove `file` while this is still the newest ticket; `None`, with
    /// nothing removed, once a later one was taken.
    fn remove(&self, file: &Path) -> Option<std::io::Result<()>> {
        let newest = newest_prune();
        (*newest == self.0).then(|| std::fs::remove_file(file))
    }
}

/// What one prune removed, and the files it could not remove with why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrunedThumbnails {
    pub removed: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// Whether `name` is a cache file name ([`cache::file_name`]): 16 lower-case
/// hex digits and `.json`. Anything else in the folder (a write's temporary
/// file, a file the person put there) is never touched.
pub fn is_cache_file_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".json") else {
        return false;
    };
    stem.len() == 16 && stem.bytes().all(is_lower_hex)
}

fn is_lower_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// The cache files among `names` that no project in `keep` owns, in the
/// order given.
pub fn stale_files<'a>(names: impl IntoIterator<Item = &'a str>, keep: &[PathBuf]) -> Vec<String> {
    let kept: BTreeSet<String> = keep
        .iter()
        .map(|project| cache::file_name(project))
        .collect();
    names
        .into_iter()
        .filter(|name| is_cache_file_name(name) && !kept.contains(*name))
        .map(str::to_string)
        .collect()
}

/// Remove the cache files under the config `root` that no project in `keep`
/// owns. Blocking: run it on a worker. No cache folder is nothing to prune;
/// a file another prune removed first is not a failure.
pub fn prune(root: &Path, keep: &[PathBuf]) -> Result<PrunedThumbnails, String> {
    prune_with(root, keep, |file| Some(std::fs::remove_file(file)))
}

/// [`prune`] for the list change `ticket` was taken with: nothing is removed
/// once a later list change took its own ticket. Blocking.
pub(crate) fn prune_in_order(
    root: &Path,
    keep: &[PathBuf],
    ticket: &PruneTicket,
) -> Result<PrunedThumbnails, String> {
    if !ticket.is_newest() {
        return Ok(PrunedThumbnails::default());
    }
    prune_with(root, keep, |file| ticket.remove(file))
}

/// [`prune`] with each removal made by `remove`, which answers `None` to
/// stop the prune with nothing more removed.
fn prune_with(
    root: &Path,
    keep: &[PathBuf],
    remove: impl Fn(&Path) -> Option<std::io::Result<()>>,
) -> Result<PrunedThumbnails, String> {
    let dir = root.join(cache::CACHE_DIR);
    let unlisted = |error: std::io::Error| format!("{}: {error}", dir.display());
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PrunedThumbnails::default());
        }
        Err(error) => return Err(unlisted(error)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unlisted)?;
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    let mut pruned = PrunedThumbnails::default();
    for name in stale_files(names.iter().map(String::as_str), keep) {
        match remove(&dir.join(&name)) {
            None => break,
            Some(Ok(())) => pruned.removed.push(name),
            Some(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {}
            Some(Err(error)) => pruned.failed.push((name, error.to_string())),
        }
    }
    Ok(pruned)
}

impl Signex {
    /// The projects whose cache files a prune keeps: the recent ones, then
    /// the pinned ones, as the lists spell them.
    pub(crate) fn thumbnail_keep_list(&self) -> Vec<PathBuf> {
        let mut keep: Vec<PathBuf> = self.ui_state.recent_projects.entries().to_vec();
        for pinned in self.ui_state.pinned_projects.entries() {
            if !keep.contains(pinned) {
                keep.push(pinned.clone());
            }
        }
        keep
    }

    /// Start a prune of the thumbnail cache against the recent and pinned
    /// lists as they are now; the answer comes back as
    /// [`ProjectThumbnailMsg::Pruned`]. The bundled sample project's preview
    /// is kept too: the Home reference card shows it.
    pub(crate) fn prune_project_thumbnails(&self) -> Task<Message> {
        let mut keep = self.thumbnail_keep_list();
        let sample = self.ui_state.start_screen.sample_project.clone();
        // Taken here, on the UI thread, in the order the lists changed.
        let ticket = PruneTicket::take();
        Task::perform(
            crate::app::path_op_jobs::run_blocking(move || {
                let Some(root) = crate::config_root::config_root() else {
                    return Ok(PrunedThumbnails::default());
                };
                if let Some(sample) = sample {
                    // The card looks the preview up as the lists spell it.
                    keep.push(crate::recent_projects::RecentProjects::spelling_of(&sample));
                    keep.push(sample);
                }
                prune_in_order(&root, &keep, &ticket)
            }),
            |result| message(ProjectThumbnailMsg::Pruned(result.and_then(|p| p))),
        )
    }

    /// A prune finished: what it could not remove is said in Messages.
    pub(super) fn finish_thumbnail_prune(&self, result: Result<PrunedThumbnails, String>) {
        let reasons: Vec<String> = match result {
            Ok(pruned) => pruned
                .failed
                .into_iter()
                .map(|(name, reason)| format!("{name}: {reason}"))
                .collect(),
            Err(reason) => vec![reason],
        };
        for reason in reasons {
            crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::START_THUMBNAIL_PRUNE_FAILED, "reason" => reason)
                    .into_string(),
            );
        }
    }
}
