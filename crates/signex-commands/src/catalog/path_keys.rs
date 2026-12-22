//! The answer keys of a command that hold file paths (#2959). A front end
//! that shows an answer outside the project folder (the CLI's scrub) reads
//! this list instead of knowing the queries' shapes itself.

/// What the value under a key is, which decides how it is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathShape {
    /// An object that names a document by its `path` (and the `project` it
    /// belongs to). The whole answer is such a document.
    Document,
    /// An object that names its document under `document`.
    Element,
    /// A list of document objects, with the answer's `count` kept in step.
    Documents,
    /// A list of document objects; the `count` beside it is not about it.
    Sheets,
    /// A list of element objects, with the answer's `count` kept in step.
    Elements,
    /// A list of path strings.
    Files,
    /// A list of library objects, each naming its library by `path` as the
    /// project stores it: judged where it resolves against the folder of the
    /// answer's `project` file, the text left as stored.
    Libraries,
    /// A list of entry objects, each naming its file by `file`: every entry
    /// stays, its `file` set to null when outside. Judged only in the answer
    /// of a command that declares it.
    EntryFiles,
    /// One path string, under a key or a dotted key into nested objects
    /// (`folders.library`): set to null when outside, the key kept. Judged
    /// only in the answer of a command that declares it.
    PathString,
    /// A list of free-text lines, each led by the folder it is about
    /// (`<folder>: <why>`): a folder outside is cut to its last name. Judged
    /// only in the answer of a command that declares it.
    FolderLines,
}

/// One answer key and what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathKey {
    pub key: &'static str,
    pub shape: PathShape,
}

impl PathKey {
    pub const fn document(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Document,
        }
    }

    pub const fn element(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Element,
        }
    }

    pub const fn documents(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Documents,
        }
    }

    pub const fn sheets(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Sheets,
        }
    }

    pub const fn elements(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Elements,
        }
    }

    pub const fn files(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Files,
        }
    }

    pub const fn libraries(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::Libraries,
        }
    }

    pub const fn entry_files(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::EntryFiles,
        }
    }

    pub const fn path_string(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::PathString,
        }
    }

    pub const fn folder_lines(key: &'static str) -> Self {
        Self {
            key,
            shape: PathShape::FolderLines,
        }
    }
}

/// The path keys of `list_documents`.
pub(super) const DOCUMENT_LIST: &[PathKey] = &[PathKey::documents("documents")];
/// `document_info`: the document's project, a project's sheets, the files
/// its save would write and the libraries it declares (each named by its
/// `path`, a `.snxlib` or a library folder, judged like a sheet's).
pub(super) const DOCUMENT_INFO: &[PathKey] = &[
    PathKey::document("project"),
    PathKey::sheets("sheets"),
    PathKey::files("save_writes"),
    PathKey::sheets("libraries"),
];
/// `resolve`: the document or the element the id points to.
pub(super) const RESOLVE: &[PathKey] =
    &[PathKey::document("document"), PathKey::element("element")];
/// `find_items`: documents or elements, and the documents not loaded.
pub(super) const FIND_ITEMS: &[PathKey] = &[
    PathKey::documents("documents"),
    PathKey::elements("elements"),
    PathKey::files("not_loaded"),
];
/// `read_document`: the document the page was read from.
pub(super) const READ_DOCUMENT: &[PathKey] = &[PathKey::document("document")];
/// The document an answer is about, when it names it as an object: the sheet
/// or board `render_view` drew (the active one when none was named, #3516),
/// the document whose undo steps `query_provenance` lists.
pub(super) const ANSWERED_DOCUMENT: &[PathKey] = &[PathKey::document("document")];
/// The sheets an answer says it changed: an edit list, a revert, an image
/// relink, a project section.
pub(super) const SHEETS: &[PathKey] = &[PathKey::sheets("sheets")];
/// `project_settings`: its Sheets section and the libraries the project
/// declares. A sheet entry carries its stored `file` name and its `path` read
/// from the project folder, judged by the run's folders (#4187). A library
/// is answered by its `path` as stored and judged where that resolves against
/// the project's folder.
pub(super) const PROJECT_SETTINGS: &[PathKey] =
    &[PathKey::sheets("sheets"), PathKey::libraries("libraries")];
/// The library rows (`query_library` and the five row writes): the answer
/// names its library as `{id, name, path}`, and the `.snxlib` path is judged
/// like a document's, so a library outside the run's folders drops the answer
/// (#3568).
pub(super) const LIBRARY_ROWS: &[PathKey] = &[PathKey::document("library")];
/// `list_snippets`: each entry's `file`, the folders read (the person's
/// library is outside every run's folders) and the lines naming a folder that
/// could not be read. Names and scopes stay.
pub(super) const SNIPPET_LIST: &[PathKey] = &[
    PathKey::entry_files("snippets"),
    PathKey::path_string("folders.project"),
    PathKey::path_string("folders.library"),
    PathKey::folder_lines("unreadable"),
];
/// `list_templates`: as [`SNIPPET_LIST`], for its `templates`.
pub(super) const TEMPLATE_LIST: &[PathKey] = &[
    PathKey::entry_files("templates"),
    PathKey::path_string("folders.project"),
    PathKey::path_string("folders.library"),
    PathKey::folder_lines("unreadable"),
];
/// `save_snippet`: the snippet's file and the sheet it was saved from.
pub(super) const SAVED_SNIPPET: &[PathKey] = &[
    PathKey::path_string("file"),
    PathKey::path_string("document"),
];
/// `place_snippet`: the snippet's file.
pub(super) const PLACED_SNIPPET: &[PathKey] = &[PathKey::path_string("file")];
