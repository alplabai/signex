//! The file-picker port: one builder for every open, save and folder dialog.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::native;

/// The answer naming the file or folder a dialog picks.
pub const PATH_ARG: &str = "path";
/// The answer naming the files a multi-select dialog picks, one per line.
pub const PATHS_ARG: &str = "paths";
/// `true` lets a save dialog's answer replace an existing file.
pub const OVERWRITE_ARG: &str = "overwrite";

/// Where dialogs get their answer.
#[derive(Debug, Clone, Default)]
pub enum Picker {
    /// The OS file dialogs.
    #[default]
    Native,
    /// A headless run: answers from plain arguments, refused when missing.
    Headless(HeadlessAnswers),
}

/// The plain arguments a headless run answers dialogs with. Each command's
/// answers replace the last command's ([`Self::replace_all`], fed from
/// `CommandArgs` by #1933), so a command that opens no dialog cannot leave an
/// answer behind. A dialog takes every answer there is, whatever it uses and
/// whether it is refused, so a later dialog never inherits an earlier path or
/// `overwrite`.
///
/// A path answer must be absolute but is not normalised (`..` stays): code
/// that confines paths must resolve it, never prefix-match the raw text.
#[derive(Debug, Clone, Default)]
pub struct HeadlessAnswers(Arc<Mutex<BTreeMap<String, String>>>, Arc<AtomicU64>);

impl HeadlessAnswers {
    /// How many dialogs have been refused (no usable answer) since these
    /// answers were made. A caller that must not report such a command as
    /// done compares it before and after.
    pub fn refusals(&self) -> u64 {
        self.1.load(Ordering::Relaxed)
    }

    /// The answers of the command about to run (`path`, `paths`,
    /// `overwrite`); whatever an earlier command left is dropped. Call it
    /// before every command, with no answers when it has none.
    pub fn replace_all(&self, answers: impl IntoIterator<Item = (String, String)>) {
        *self.lock() = answers.into_iter().collect();
    }

    /// The answer named `name` of the command about to run, left in place.
    pub(crate) fn peek(&self, name: &str) -> Option<String> {
        self.lock().get(name).cloned()
    }

    /// Add one answer to the current command's set.
    #[cfg(test)]
    pub(crate) fn set(&self, name: &str, value: impl Into<String>) {
        self.lock().insert(name.to_string(), value.into());
    }

    fn take_all(&self) -> BTreeMap<String, String> {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Why a save to `path` is refused without `overwrite=true`: the file is
/// there. `symlink_metadata`, not `exists`: a dangling link is still replaced.
/// The headless dialog and `new_document path=..` apply this one check.
pub(crate) fn replace_refusal(path: &Path, may_replace: bool) -> Option<String> {
    (std::fs::symlink_metadata(path).is_ok() && !may_replace).then(|| {
        format!(
            "{} exists; give `{OVERWRITE_ARG}=true` to replace it",
            path.display()
        )
    })
}

/// The file a save dialog was answered with, made by
/// [`FileDialog::save_file`] and, for its own dialog, by
/// [`Self::from_notebook_pdf_field`]. The grant of a picked file needs one
/// (write-ledger.md, "A picked file").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePick {
    path: PathBuf,
    /// Set by [`Self::from_notebook_pdf_field`] alone.
    makes_folder: bool,
}

impl SavePick {
    /// The answer of a save dialog, which names a file in a folder that is
    /// there.
    fn answered(path: PathBuf) -> Self {
        Self {
            path,
            makes_folder: false,
        }
    }

    pub fn into_path(self) -> PathBuf {
        self.path
    }

    /// Whether the write of this file makes its folder when it is missing.
    pub(crate) fn makes_folder(&self) -> bool {
        self.makes_folder
    }

    /// The pick with `extension` when its name was given without one.
    #[must_use]
    pub(crate) fn with_default_extension(mut self, extension: &str) -> Self {
        if self.path.extension().is_none() {
            self.path.set_extension(extension);
        }
        self
    }

    /// The Save to field of Export Design Notebook PDF, where the person
    /// types the file or browses for it: that dialog is the save dialog.
    /// Its default names a folder the project may not have yet, so the write
    /// makes a missing one. Only its Export calls this.
    pub(crate) fn from_notebook_pdf_field(path: PathBuf) -> Self {
        Self {
            path,
            makes_folder: true,
        }
    }

    /// A dialog's answer, for tests.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn for_test(path: impl Into<PathBuf>) -> Self {
        Self::answered(path.into())
    }
}

impl std::ops::Deref for SavePick {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

/// The folder a folder dialog was answered with, made by
/// [`FileDialog::pick_folder`] and, for its own dialog, by
/// [`Self::from_fab_folder_field`]. The grant of a picked folder needs one
/// (write-ledger.md, "A picked folder").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPick(PathBuf);

impl FolderPick {
    pub fn into_path(self) -> PathBuf {
        self.0
    }

    /// The Folder field of Fabrication Outputs, where the person types the
    /// folder or browses for it: that dialog is the folder dialog. Only its
    /// Generate calls this.
    pub(crate) fn from_fab_folder_field(path: PathBuf) -> Self {
        Self(path)
    }

    /// A dialog's answer, for tests.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn for_test(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }
}

impl std::ops::Deref for FolderPick {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Picker {
    /// A dialog with no title, filter, folder or name yet.
    pub fn dialog(&self) -> FileDialog {
        FileDialog {
            picker: self.clone(),
            title: String::new(),
            log_title: None,
            filters: Vec::new(),
            directory: None,
            file_name: None,
        }
    }
}

/// One dialog, built the way the native async file dialog is.
#[derive(Debug, Clone)]
pub struct FileDialog {
    picker: Picker,
    pub(super) title: String,
    /// The en-US title for log lines, which stay locale-invariant; `None`
    /// when the title was not set from the catalog.
    log_title: Option<String>,
    pub(super) filters: Vec<(String, Vec<String>)>,
    pub(super) directory: Option<PathBuf>,
    pub(super) file_name: Option<String>,
}

impl FileDialog {
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self.log_title = None;
        self
    }

    pub fn add_filter(mut self, name: impl Into<String>, extensions: &[impl ToString]) -> Self {
        let extensions = extensions.iter().map(ToString::to_string).collect();
        self.filters.push((name.into(), extensions));
        self
    }

    /// The window title from the catalog, in `i18n`'s language (#2058). Plain
    /// text: the OS draws it.
    pub fn title_in(self, i18n: &signex_i18n::I18n, id: signex_i18n::MessageId) -> Self {
        let mut dialog = self.set_title(i18n.message_plain(id, &[]));
        dialog.log_title = Some(signex_i18n::I18n::en_us().message_plain(id, &[]));
        dialog
    }

    /// A filter named from the catalog, in `i18n`'s language (#2058).
    pub fn filter_in(
        self,
        i18n: &signex_i18n::I18n,
        id: signex_i18n::MessageId,
        extensions: &[impl ToString],
    ) -> Self {
        self.add_filter(i18n.message_plain(id, &[]), extensions)
    }

    /// The window title and the filters as set (tests).
    #[cfg(test)]
    pub fn shown_for_test(&self) -> (&str, &[(String, Vec<String>)]) {
        (&self.title, &self.filters)
    }

    pub fn set_directory(mut self, dir: impl AsRef<Path>) -> Self {
        self.directory = Some(dir.as_ref().to_path_buf());
        self
    }

    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// The file picked to open; `None` when cancelled or refused.
    pub async fn pick_file(self) -> Option<PathBuf> {
        match &self.picker {
            Picker::Native => native::pick_file(&self).await,
            Picker::Headless(answers) => self.headless_path(&mut answers.take_all()),
        }
    }

    /// The files picked to open; `None` when cancelled or refused.
    pub async fn pick_files(self) -> Option<Vec<PathBuf>> {
        match &self.picker {
            Picker::Native => native::pick_files(&self).await,
            Picker::Headless(answers) => {
                let list = answers.take_all().remove(PATHS_ARG).unwrap_or_default();
                let lines: Vec<&str> = list.lines().filter(|line| !line.is_empty()).collect();
                // The native dialog never returns an empty pick.
                if lines.is_empty() {
                    return self.refuse(&format!("give the `{PATHS_ARG}` argument"));
                }
                lines
                    .into_iter()
                    .map(|line| self.absolute(PathBuf::from(line)))
                    .collect()
            }
        }
    }

    /// The folder picked; `None` when cancelled or refused.
    pub async fn pick_folder(self) -> Option<FolderPick> {
        match &self.picker {
            Picker::Native => native::pick_folder(&self).await,
            Picker::Headless(answers) => self.headless_path(&mut answers.take_all()),
        }
        .map(FolderPick)
    }

    /// The file to save to; `None` when cancelled or refused. Headless, an
    /// existing file is replaced only with `overwrite=true`, where the OS
    /// dialog would ask.
    pub async fn save_file(self) -> Option<SavePick> {
        let answers = match &self.picker {
            Picker::Native => return native::save_file(&self).await.map(SavePick::answered),
            Picker::Headless(answers) => answers,
        };
        let mut taken = answers.take_all();
        let may_replace = taken.remove(OVERWRITE_ARG).as_deref() == Some("true");
        let path = self.headless_path(&mut taken)?;
        // `symlink_metadata`, not `exists`: a dangling link is still replaced.
        if let Some(advice) = replace_refusal(&path, may_replace) {
            return self.refuse(&advice);
        }
        Some(SavePick::answered(path))
    }

    fn headless_path(&self, taken: &mut BTreeMap<String, String>) -> Option<PathBuf> {
        match taken.remove(PATH_ARG) {
            Some(path) => self.absolute(PathBuf::from(path)),
            None => self.refuse(&format!("give the `{PATH_ARG}` argument")),
        }
    }

    /// A relative answer would depend on the process's working folder.
    fn absolute(&self, path: PathBuf) -> Option<PathBuf> {
        if path.is_absolute() {
            Some(path)
        } else {
            self.refuse(&format!("{} is not an absolute path", path.display()))
        }
    }

    fn refuse<T>(&self, advice: &str) -> Option<T> {
        if let Picker::Headless(answers) = &self.picker {
            answers.1.fetch_add(1, Ordering::Relaxed);
        }
        crate::diagnostics::log_warning(format!(
            "{}: refused in a headless run; {advice}",
            self.title_or_default()
        ));
        None
    }

    fn title_or_default(&self) -> &str {
        if let Some(english) = &self.log_title {
            english
        } else if self.title.is_empty() {
            "File dialog"
        } else {
            &self.title
        }
    }
}
