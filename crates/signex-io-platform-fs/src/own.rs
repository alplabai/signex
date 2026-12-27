//! Read a file of one name in a folder of one name, both held below the
//! root: the journal read (`.signex/<journal>`). Nothing is created and no
//! link is followed; a lookup that a rename raced is made again, so a
//! healthy file being replaced is read whole, never reported missing.

use std::ffi::OsStr;
use std::path::{Component, Path};
use std::time::Duration;

use crate::ConfineError;
use crate::imp;
use crate::root::{Entry, Root, read_capped, require_plain_names};

/// How many times a lookup a rename raced is made in all.
const OWN_READ_ATTEMPTS: usize = 5;

/// The pause before a lookup is made again.
const OWN_READ_PAUSE: Duration = Duration::from_millis(10);

/// Which of the two names a refusal of [`Root::read_own_in`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnName {
    Folder,
    File,
}

/// One lookup's answer.
enum Lookup {
    /// The folder or the file is not there, and the root still is.
    Missing,
    Read(Vec<u8>),
    /// A rename raced the lookup: make it again, or give this error up.
    Again(ConfineError),
}

impl Root {
    /// Read at most `max_bytes` of the regular file `name` in the folder
    /// `folder` of the root. Each must be one plain name. The folder is
    /// opened from the held root and the file from the held folder, neither
    /// through a link, nothing is made, and the file must have one link.
    /// `Ok(None)`: the root is still in place and holds no such folder or
    /// no such file.
    ///
    /// # Errors
    ///
    /// The name the refusal is about, with why: not one plain name; the
    /// bound root no longer at its path; a link or anything but a folder at
    /// the folder's name; a link, a second link or anything but a regular
    /// file at the file's name; `TooLarge`; the platform's IO error. A lookup
    /// that a rename raced is made again a few times; its last error comes
    /// back, never `None`.
    pub fn read_own_in(
        &self,
        folder: &OsStr,
        name: &OsStr,
        max_bytes: u64,
    ) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
        one_name(folder).map_err(|error| (OwnName::Folder, error))?;
        one_name(name).map_err(|error| (OwnName::File, error))?;
        retry_lookups(|| self.look_up(folder, name, max_bytes))
    }

    fn look_up(
        &self,
        folder: &OsStr,
        name: &OsStr,
        max_bytes: u64,
    ) -> Result<Lookup, (OwnName, ConfineError)> {
        let in_folder = |error| (OwnName::Folder, error);
        let in_file = |error| (OwnName::File, error);
        imp::root_in_place(self).map_err(in_folder)?;
        let held = match imp::open_folder_in(self, folder) {
            Ok(held) => held,
            Err(ConfineError::NotFound) => {
                imp::root_in_place(self).map_err(in_folder)?;
                return Ok(Lookup::Missing);
            }
            Err(error) => return Err(in_folder(error)),
        };
        after_own_hold();
        let entry = match imp::entry(&held, name) {
            Ok(entry) => entry,
            // The file a rotation just replaced, still being deleted.
            Err(error) if delete_pending(&error) => return Ok(Lookup::Again(error)),
            Err(error) => return Err(in_file(error)),
        };
        match entry {
            Entry::File { .. } => {}
            Entry::Nothing => return self.missing_if_still(folder, &held),
            Entry::Link => return Err(in_file(ConfineError::Link)),
            Entry::Other => return Err(in_file(ConfineError::NotAFile)),
        }
        let file = match imp::open_file(&held, name) {
            Ok(file) => file,
            Err(error) if raced(&error) => return Ok(Lookup::Again(error)),
            Err(error) => return Err(in_file(error)),
        };
        before_own_checks();
        if !file
            .metadata()
            .map_err(ConfineError::from_io)
            .map_err(in_file)?
            .is_file()
        {
            return Err(in_file(ConfineError::NotAFile));
        }
        if let Err(error) = imp::require_one_link(&file) {
            return Ok(Lookup::Again(error));
        }
        // The folder handles go before the bytes are read.
        drop(held);
        read_capped(file, max_bytes)
            .map(Lookup::Read)
            .map_err(in_file)
    }

    /// The held folder had nothing at the name: missing only if the root is
    /// still in place and (Unix, where a held folder can be renamed) the
    /// folder at its name is still the one held.
    fn missing_if_still(
        &self,
        folder: &OsStr,
        held: &imp::Folder,
    ) -> Result<Lookup, (OwnName, ConfineError)> {
        imp::root_in_place(self).map_err(|error| (OwnName::Folder, error))?;
        #[cfg(unix)]
        {
            let again = match imp::open_folder_in(self, folder) {
                Ok(again) => again,
                Err(error) => return Ok(Lookup::Again(error)),
            };
            if !imp::same_folder(held, &again).map_err(|error| (OwnName::Folder, error))? {
                return Ok(Lookup::Again(ConfineError::NotFound));
            }
        }
        #[cfg(windows)]
        let _held_cannot_move = (folder, held);
        Ok(Lookup::Missing)
    }
}

/// Make a lookup up to [`OWN_READ_ATTEMPTS`] times, [`OWN_READ_PAUSE`]
/// apart, while a rename races it; then its last error. Any other answer,
/// a refusal included, comes back at once.
fn retry_lookups(
    mut look_up: impl FnMut() -> Result<Lookup, (OwnName, ConfineError)>,
) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
    let mut last = ConfineError::NotFound;
    for attempt in 0..OWN_READ_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(OWN_READ_PAUSE);
        }
        match look_up()? {
            Lookup::Missing => return Ok(None),
            Lookup::Read(bytes) => return Ok(Some(bytes)),
            Lookup::Again(error) => last = error,
        }
    }
    Err((OwnName::File, last))
}

/// Whether an open of a file a lookup found failed because a rename raced it.
fn raced(error: &ConfineError) -> bool {
    matches!(
        error,
        ConfineError::Link | ConfineError::NotFound | ConfineError::Busy(_)
    ) || delete_pending(error)
}

/// Windows: the file at the name is being deleted, as the file a rotation
/// replaced is for a moment (#4264), so a lookup is made again. Only that
/// status, kept apart from "access is denied" when the NT call failed
/// (`windows_nt::nt_error`), so a real refusal is not slowed down. Never on
/// Unix.
fn delete_pending(error: &ConfineError) -> bool {
    #[cfg(windows)]
    {
        matches!(error, ConfineError::PermissionNeeded(cause)
            if cause.raw_os_error() == Some(crate::error_class::win::ERROR_DELETE_PENDING))
    }
    #[cfg(not(windows))]
    {
        let _no_such_state_here = error;
        false
    }
}

/// Refuse `name` unless it is exactly one plain name: no separator, no
/// `.` or `..`, no root or prefix, no NUL.
fn one_name(name: &OsStr) -> Result<(), ConfineError> {
    let path = Path::new(name);
    let mut parts = path.components();
    let one = matches!(parts.next(), Some(Component::Normal(part)) if part == name)
        && parts.next().is_none()
        && !name.as_encoded_bytes().contains(&0);
    if !one {
        return Err(ConfineError::UnsupportedName);
    }
    require_plain_names(path)
}

#[cfg(test)]
thread_local! {
    /// Runs once right after the folder is held, before the file is looked
    /// up, so a test can replace the folder at that moment.
    pub(crate) static AFTER_OWN_HOLD: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right after the file is opened, before its checks, so a
    /// test can rotate the file at that moment.
    pub(crate) static BEFORE_OWN_CHECKS: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// The test hook of [`AFTER_OWN_HOLD`]; nothing outside tests.
fn after_own_hold() {
    #[cfg(test)]
    AFTER_OWN_HOLD.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_OWN_CHECKS`]; nothing outside tests.
fn before_own_checks() {
    #[cfg(test)]
    BEFORE_OWN_CHECKS.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

#[cfg(test)]
mod retry_tests {
    //! #4264: a file being deleted (the file a rotation replaced) counts as
    //! a raced lookup on Windows only, and the retries stay bounded: a
    //! refusal that lasts is reported as it was, a plain "access is denied"
    //! at once.

    use super::*;

    /// "access is denied" and "being deleted", as the platform reports them.
    fn denied() -> ConfineError {
        ConfineError::PermissionNeeded(std::io::Error::from_raw_os_error(5))
    }

    fn being_deleted() -> ConfineError {
        ConfineError::PermissionNeeded(std::io::Error::from_raw_os_error(303))
    }

    #[test]
    fn being_deleted_is_a_race_on_windows_only_and_access_denied_never() {
        assert_eq!(raced(&being_deleted()), cfg!(windows));
        assert_eq!(delete_pending(&being_deleted()), cfg!(windows));
        assert!(!raced(&denied()), "a real refusal is not made again");
        assert!(raced(&ConfineError::NotFound), "as before");
    }

    /// A lookup the file stays "being deleted" for is made exactly
    /// [`OWN_READ_ATTEMPTS`] times, then its refusal comes back as a
    /// missing permission, as before.
    #[test]
    fn a_lasting_race_is_made_again_a_bounded_number_of_times_then_refused() {
        let mut calls = 0;
        let answer = retry_lookups(|| {
            calls += 1;
            Ok(Lookup::Again(being_deleted()))
        });
        assert_eq!(calls, OWN_READ_ATTEMPTS);
        assert!(
            matches!(
                answer,
                Err((OwnName::File, ConfineError::PermissionNeeded(_)))
            ),
            "{answer:?}"
        );
    }

    /// A real refusal comes back from the first lookup.
    #[test]
    fn a_real_refusal_is_reported_at_once() {
        let mut calls = 0;
        let answer = retry_lookups(|| {
            calls += 1;
            Err((OwnName::File, denied()))
        });
        assert_eq!(calls, 1);
        assert!(
            matches!(
                answer,
                Err((OwnName::File, ConfineError::PermissionNeeded(_)))
            ),
            "{answer:?}"
        );
    }

    /// A race that clears reads the file.
    #[test]
    fn a_race_that_clears_reads_the_file() {
        let mut calls = 0;
        let answer = retry_lookups(|| {
            calls += 1;
            Ok(if calls < 3 {
                Lookup::Again(being_deleted())
            } else {
                Lookup::Read(b"line\n".to_vec())
            })
        });
        assert_eq!(answer.ok().flatten().as_deref(), Some(&b"line\n"[..]));
    }
}
