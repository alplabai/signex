//! The two native side effects a command can ask for, behind one port each
//! (#1931): a file picker and an opener (browser, file viewer, file manager).
//!
//! The GUI uses the native adapters in [`native`], the only module allowed to
//! name `rfd` or `webbrowser` or start a launcher process (rule io-launch of
//! `scripts/check_io_census.sh`). A headless run takes picker answers from
//! plain arguments and refuses every launch, reporting why. Delete moves files
//! to the OS bin through a third port, [`RecycleBin`] (#2652). Pure work
//! runs off the UI thread through the shell's effect runner, [`worker`]
//! (#3522). A new file, or a move to a new name, never replaces what is
//! there ([`new_file`], #3750); a folder path is made level by level,
//! reporting the levels it made (#3581). A program the person listed under
//! Tools ▸ External Tools runs through [`run_external_tool`].

mod capped_read;
mod clock;
mod external_tool;
mod native;
mod new_file;
mod picker;
mod recycle_bin;
mod saved_project;
pub(crate) mod worker;

pub(crate) use capped_read::{FileHead, LocalRegularFiles, RegularFileRead, read_capped};
pub use clock::Clock;
pub(crate) use external_tool::run_external_tool;
pub(crate) use new_file::{
    create_folders, create_noclobber, move_no_replace, move_to_free_slot, write_new,
};
pub(crate) use picker::replace_refusal;
pub use picker::{FileDialog, HeadlessAnswers, Picker};
#[cfg(any(test, feature = "__internal_tests"))]
pub use recycle_bin::FakeBin;
pub use recycle_bin::{BinRefusal, RecycleBin, bin_name, bin_name_for};
pub(crate) use saved_project::LocalSavedProject;

use std::path::Path;

/// Ask a two-answer question in a native dialog; `true` when `yes` is
/// pressed. Not an `IoPorts` port: the only caller is the one-time macOS
/// shortcut prompt, which `Signex::boot` alone builds, so a headless boot
/// (`boot_headless`) never asks.
pub(crate) async fn ask_two(title: &str, description: &str, yes: &str, no: &str) -> bool {
    native::ask_two(title, description, yes, no).await
}

/// Put `text` on the clipboard: the shell's clipboard, a task iced runs
/// (ADR-0006: dialogs and clipboard are shell-own). The notebook's Copy as
/// SVG (#3522) goes through it.
pub(crate) fn copy_text<T: Send + 'static>(text: String) -> iced::Task<T> {
    iced::clipboard::write(text).discard()
}

/// The ports `update` hands to the tasks it returns.
#[derive(Debug, Clone, Default)]
pub struct IoPorts {
    pub picker: Picker,
    pub opener: Opener,
    pub git: GitCommits,
    /// The wall clock the runtime reads and its timers wait on
    /// (`Clock::System` but in a test).
    pub clock: Clock,
    /// Where Delete moves files: the OS bin, a fake one in a test build.
    pub bin: RecycleBin,
}

impl IoPorts {
    /// A headless run: dialogs answered from `answers` (replaced per command,
    /// see [`HeadlessAnswers::replace_all`]), launches refused, no git. A
    /// delete still goes to the bin, never permanently.
    pub fn headless(answers: HeadlessAnswers) -> Self {
        Self {
            picker: Picker::Headless(answers),
            opener: Opener::Refuse,
            git: GitCommits::Skip,
            clock: Clock::System,
            bin: RecycleBin::default(),
        }
    }
}

/// Whether a save of a project with git enabled commits to its repository.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitCommits {
    /// The project's own repository: opened, created if missing, committed to.
    #[default]
    Native,
    /// A headless run never opens, creates or commits to a repository: where
    /// a repository is (a `gitdir:` file, a link, config includes) is the
    /// project folder's say, not the caller's, and the commit would write
    /// outside it.
    Skip,
}

/// Where a browser or viewer launch goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Opener {
    /// The platform's browser, viewer and file manager.
    #[default]
    Native,
    /// A headless run: nothing is launched and the caller reports why.
    Refuse,
}

/// Why a launch did not happen.
#[derive(Debug)]
pub enum OpenError {
    /// A headless run launches nothing.
    Refused,
    /// The launcher failed to start or reported a failure.
    Failed(std::io::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused => f.write_str("a headless run does not launch browsers or viewers"),
            Self::Failed(error) => write!(f, "{error}"),
        }
    }
}

impl Opener {
    /// Open `url` in the default browser. Blocks on the launcher.
    pub fn browse(self, url: &str) -> Result<(), OpenError> {
        self.launch(|| native::browse(url))
    }

    /// Open `path` in its default viewer. Blocks on the launcher.
    pub fn view(self, path: &Path) -> Result<(), OpenError> {
        self.launch(|| native::view(path))
    }

    /// Show `path` in the file manager.
    pub fn reveal(self, path: &Path) -> Result<(), OpenError> {
        self.launch(|| native::reveal(path))
    }

    fn launch(self, native: impl FnOnce() -> std::io::Result<()>) -> Result<(), OpenError> {
        match self {
            Self::Native => native().map_err(OpenError::Failed),
            Self::Refuse => Err(OpenError::Refused),
        }
    }
}

#[cfg(test)]
mod headless_tests;
