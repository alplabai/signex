//! Why a command's open or create made no document (#4064). A command
//! request arms the slot with the path it asked for before the open or
//! create starts; the failure reporters fill it only for that path; the
//! answer takes it. A person's open never arms it, so nothing is kept from
//! them and a later command cannot read an old failure.

use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub(crate) struct CommandRefusal {
    armed: Option<Armed>,
}

#[derive(Debug)]
struct Armed {
    /// The path the request asked for; `None` until a create that names its
    /// path in its handler binds it.
    path: Option<PathBuf>,
    /// The first failure reported for `path`.
    reason: Option<String>,
}

impl CommandRefusal {
    /// Arm for `path`, dropping whatever an earlier request left.
    pub(crate) fn arm(&mut self, path: Option<PathBuf>) {
        self.armed = Some(Armed { path, reason: None });
    }

    /// Bind an armed slot that names no path yet to `path`.
    pub(crate) fn bind(&mut self, path: &Path) {
        if let Some(armed) = self.armed.as_mut()
            && armed.path.is_none()
        {
            armed.path = Some(path.to_path_buf());
        }
    }

    /// The path an armed slot waits on, if it waits on one.
    pub(crate) fn armed_path(&self) -> Option<&Path> {
        self.armed.as_ref().and_then(|armed| armed.path.as_deref())
    }

    /// Keep `reason` unless an earlier failure was kept. The caller has
    /// checked that the failure is for [`Self::armed_path`].
    pub(crate) fn fill(&mut self, reason: &str) {
        if let Some(armed) = self.armed.as_mut()
            && armed.reason.is_none()
        {
            armed.reason = Some(reason.to_owned());
        }
    }

    /// Disarm, answering the reason kept, if any.
    pub(crate) fn take(&mut self) -> Option<String> {
        self.armed.take().and_then(|armed| armed.reason)
    }

    #[cfg(test)]
    pub(crate) fn is_armed(&self) -> bool {
        self.armed.is_some()
    }
}
