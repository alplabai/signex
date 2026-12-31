//! A rich note's links (#1114, #3248): Ctrl+click on the sheet or in the
//! preview, or `open_rich_note_link`, opens an `http(s)` page in the browser
//! or a document of the project in its viewer, in a task. A file opens only
//! when it is a document or picture by its name (never a program, a
//! shortcut or a bundle), is not a link to another file, really sits under
//! the project folder and is a regular file; those checks read the disk, so
//! they run in the task, just before the viewer is asked.

use std::path::{Component, Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_notebook::note::PlacedNote;

use super::RichNoteMsg;
use crate::app::{Message, Signex};

/// The file name extensions a note's link opens in a viewer: documents and
/// pictures. Anything else (a program, a script, a shortcut, an `.app`
/// bundle, a web page) is refused.
pub const VIEWABLE_EXTENSIONS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "txt", "md", "csv",
];

/// What a note's link opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An `http(s)` page, in the browser.
    Web(String),
    /// A file inside the project folder, in its viewer.
    ProjectFile(PathBuf),
}

/// Why a link is not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// Neither an `http(s)` address nor a relative path.
    NotALink,
    /// An absolute path or a `..`.
    LeavesProject,
    /// Not a document or picture by its extension.
    NotViewable,
    /// Nothing is there.
    Missing,
    /// A link to another file or folder.
    Symlink,
    /// Resolves outside the project folder.
    OutsideProject,
    /// A folder or a device, not a regular file.
    NotAFile,
    /// A file marked executable.
    Executable,
    /// A PDF or picture by its name whose first bytes are something else.
    NotItsType,
}

impl LinkRefusal {
    /// The reason, naming `target` as the note writes it.
    #[must_use]
    pub fn reason(self, target: &str) -> Translatable {
        let id = match self {
            Self::NotALink => ids::OVERLAY_RICH_NOTE_LINK_NOT_A_LINK,
            Self::LeavesProject => ids::OVERLAY_RICH_NOTE_LINK_LEAVES_PROJECT,
            Self::NotViewable => ids::OVERLAY_RICH_NOTE_LINK_NOT_VIEWABLE,
            Self::Missing => ids::OVERLAY_RICH_NOTE_LINK_MISSING,
            Self::Symlink => ids::OVERLAY_RICH_NOTE_LINK_SYMLINK,
            Self::OutsideProject => ids::OVERLAY_RICH_NOTE_LINK_OUTSIDE_PROJECT,
            Self::NotAFile => ids::OVERLAY_RICH_NOTE_LINK_NOT_A_FILE,
            Self::Executable => ids::OVERLAY_RICH_NOTE_LINK_EXECUTABLE,
            Self::NotItsType => ids::OVERLAY_RICH_NOTE_LINK_NOT_ITS_TYPE,
        };
        Translatable::new(id)
            .arg("target", target.to_string())
            .arg("extensions", VIEWABLE_EXTENSIONS.join(", "))
    }
}

/// Why a launch did not happen: the link was refused, or the browser or
/// viewer failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkFailure {
    Refused(LinkRefusal),
    Launch(String),
}

fn is_viewable(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        VIEWABLE_EXTENSIONS
            .iter()
            .any(|v| e.eq_ignore_ascii_case(v))
    })
}

/// What `target`, as written in a note, opens: an `http(s)` address, or a
/// relative path inside `folder` (the project's) to a document or picture.
/// Pure: [`checked_project_file`] reads the disk before a file opens.
pub fn resolve_link(target: &str, folder: &Path) -> Result<LinkTarget, LinkRefusal> {
    let target = target.trim();
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Ok(LinkTarget::Web(target.to_string()));
    }
    if target.is_empty() || target.contains(':') {
        return Err(LinkRefusal::NotALink);
    }
    let relative = Path::new(target);
    let inside = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(LinkRefusal::LeavesProject);
    }
    if !is_viewable(relative) {
        return Err(LinkRefusal::NotViewable);
    }
    Ok(LinkTarget::ProjectFile(folder.join(relative)))
}

/// Whether the first bytes of a file named with extension `ext` are what
/// that name says, for the binary types. A launcher may pick the viewer by
/// content rather than name (`xdg-open`), so a `.pdf` holding a web page
/// would open in the browser. Text types (txt, md, csv) are not checked.
fn starts_as_named(ext: &str, head: &[u8]) -> bool {
    let tiff = |h: &[u8]| h.starts_with(b"II*\0") || h.starts_with(b"MM\0*");
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => head.starts_with(b"%PDF-"),
        "png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => head.starts_with(b"\xFF\xD8\xFF"),
        "gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()),
        "bmp" => head.starts_with(b"BM"),
        "tif" | "tiff" => tiff(head),
        _ => true,
    }
}

/// The first bytes of the file at `path`.
fn head_of(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    let mut head = Vec::with_capacity(12);
    std::fs::File::open(path)?.take(12).read_to_end(&mut head)?;
    Ok(head)
}

/// Whether `path` may open in a viewer: it is not a link, it resolves under
/// `folder` (both canonical), it is a regular file with a viewable name and
/// a PDF or picture starts as one. Gives the canonical path checked, which
/// the viewer opens, so no folder on the way can be swapped for a link
/// between the check and the launch. Blocking: reads the disk.
pub fn checked_project_file(path: &Path, folder: &Path) -> Result<PathBuf, LinkRefusal> {
    let link = std::fs::symlink_metadata(path).map_err(|_| LinkRefusal::Missing)?;
    if link.file_type().is_symlink() {
        return Err(LinkRefusal::Symlink);
    }
    let real = path.canonicalize().map_err(|_| LinkRefusal::Missing)?;
    let root = folder.canonicalize().map_err(|_| LinkRefusal::Missing)?;
    if !real.starts_with(&root) {
        return Err(LinkRefusal::OutsideProject);
    }
    if !is_viewable(&real) {
        return Err(LinkRefusal::NotViewable);
    }
    let file = std::fs::metadata(&real).map_err(|_| LinkRefusal::Missing)?;
    if !file.is_file() {
        return Err(LinkRefusal::NotAFile);
    }
    if is_executable(&file) {
        return Err(LinkRefusal::Executable);
    }
    let ext = real
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let head = head_of(&real).map_err(|_| LinkRefusal::Missing)?;
    if !starts_as_named(ext, &head) {
        return Err(LinkRefusal::NotItsType);
    }
    // Windows spells a canonical path `\\?\C:\…`; a viewer wants `C:\…`.
    Ok(crate::recent_projects::strip_verbatim_prefix(real))
}

/// A file marked as a program: refused whatever its name, as a launcher
/// may judge it by its content rather than its name.
#[cfg(unix)]
fn is_executable(file: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    file.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_file: &std::fs::Metadata) -> bool {
    false
}

/// Open `link` with `opener`: a file only once [`checked_project_file`]
/// passes. Blocking: run it on a worker.
fn open_link(
    link: LinkTarget,
    folder: &Path,
    opener: crate::io_ports::Opener,
) -> Result<(), LinkFailure> {
    let launched = match link {
        LinkTarget::Web(url) => opener.browse(&url),
        LinkTarget::ProjectFile(path) => {
            let real = checked_project_file(&path, folder).map_err(LinkFailure::Refused)?;
            // The leaf itself can still be replaced between the check and
            // the launch by someone writing to the project folder, which a
            // cloned repository does not do.
            opener.view(&real)
        }
    };
    launched.map_err(|error| LinkFailure::Launch(error.to_string()))
}

/// The refusal of a link with no sheet to read it on.
fn no_sheet_in_view() -> Translatable {
    crate::app::notebook_project::because("no sheet is in view")
}

impl Signex {
    /// Ctrl+click on the sheet: the link of a rich note under `(x, y)` mm,
    /// opened. `None` when no link is there, so the click selects as usual.
    /// A link a Fixed box clips is not drawn, so it does not take the click.
    pub(crate) fn rich_note_link_at(&mut self, x: f64, y: f64) -> Option<Task<Message>> {
        let sheet = self.sheet_in_view()?;
        let engine = self.document_state.engines.get(sheet)?;
        let renders = &self.ui_state.rich_notes.renders;
        let target = engine.document().text_notes.iter().find_map(|note| {
            let drawing = renders.drawing_of(note)?;
            let placed = PlacedNote::of(note, Some(drawing));
            let local = placed.sheet_to_text([x, y]);
            drawing
                .links
                .iter()
                .filter(|link| placed.keeps(link.rect))
                .find(|link| link.contains(local[0], local[1]))
                .map(|link| link.target.clone())
        })?;
        Some(self.open_note_link(&target))
    }

    /// The folder the file links of a note on `sheet` are read in: the
    /// project's of the sheet, else the sheet's own.
    pub(super) fn link_folder(&self, sheet: &Path) -> Option<PathBuf> {
        match self.document_state.document_project(sheet) {
            Some(project) => project.path.parent().map(Path::to_path_buf),
            None => sheet.parent().map(Path::to_path_buf),
        }
    }

    /// Open `target`, a link of a note on the sheet in view, in a task; a
    /// refusal goes to Messages.
    pub(crate) fn open_note_link(&mut self, target: &str) -> Task<Message> {
        let launched = self
            .sheet_in_view()
            .ok_or_else(no_sheet_in_view)
            .and_then(|sheet| self.launch_note_link(sheet, target));
        match launched {
            Ok(task) => task,
            Err(why) => {
                crate::diagnostics::log_warning(why.render(&*self.ui_state.i18n));
                Task::none()
            }
        }
    }

    /// The task that opens `target`, a link of a note on `sheet`, or why it
    /// may not be opened.
    pub(crate) fn launch_note_link(
        &self,
        sheet: &Path,
        target: &str,
    ) -> Result<Task<Message>, Translatable> {
        let folder = self.link_folder(sheet).ok_or_else(no_sheet_in_view)?;
        let link = resolve_link(target, &folder).map_err(|refusal| refusal.reason(target))?;
        let opener = self.ui_state.io.opener;
        let shown = target.to_string();
        Ok(Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || open_link(link, &folder, opener)).await
            },
            move |result| {
                let failure = match result {
                    Ok(Ok(())) => None,
                    Ok(Err(failure)) => Some(failure),
                    Err(error) => Some(LinkFailure::Launch(error.to_string())),
                };
                Message::from(RichNoteMsg::LinkOpened {
                    target: shown,
                    failure,
                })
            },
        ))
    }

    /// A link's launch finished: a refusal or a failure goes to Messages.
    pub(super) fn note_link_opened(&self, target: &str, failure: Option<LinkFailure>) {
        let why = match failure {
            None => return,
            Some(LinkFailure::Refused(refusal)) => {
                refusal.reason(target).render(&*self.ui_state.i18n)
            }
            Some(LinkFailure::Launch(why)) => why,
        };
        let line = self.ui_state.i18n.message_plain(
            ids::OVERLAY_RICH_NOTE_LINK_FAILED,
            &[
                ("target", signex_i18n::Arg::from(target.to_string())),
                ("why", signex_i18n::Arg::from(why)),
            ],
        );
        crate::diagnostics::log_warning(line);
    }
}
