//! The pictures of the placed images the canvas draws (#1116), by file and
//! content hash. A file is read and checked in a `Task`; `view` and `update`
//! only look entries up. The renderer decodes a handle once and keeps it, so
//! an entry is the decoded image for every sheet that shows it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::advanced::{image, svg};
use signex_i18n::{ids, t};
use signex_types::image_asset::{ImageFormat, ImageReadError};
use signex_types::schematic::{SchDrawing, SchImage};

use super::ImagesMsg;
use crate::app::{Message, Signex};

/// Which picture an image shows: its file, the content it placed and, for a
/// picture of a part placed mirrored (#4367), that it is flipped. A picture
/// the Symbol Editor reads from a library carries that library's folder
/// (`library`), so a file missing in a project never reads as missing in
/// the library, nor the other way round; a sheet's picture has none.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub file: String,
    pub hash: String,
    pub mirrored: bool,
    pub library: Option<PathBuf>,
}

impl ImageKey {
    pub(crate) fn of(image: &SchImage) -> Self {
        Self::shown(image, false)
    }

    /// The picture of `image`, flipped left to right when `mirrored`.
    pub(crate) fn shown(image: &SchImage, mirrored: bool) -> Self {
        Self {
            file: image.file.clone(),
            hash: image.hash.clone(),
            mirrored,
            library: None,
        }
    }

    /// The picture of `image` as the library in `root` holds it, upright.
    pub(crate) fn in_library(image: &SchImage, root: &Path) -> Self {
        Self {
            library: Some(root.to_path_buf()),
            ..Self::of(image)
        }
    }
}

/// What the Symbol Editor canvas draws a symbol's pictures from (#4367): the
/// pictures read so far, the ink of a missing one's placeholder and the
/// library folder they are read from ([`ImageKey::in_library`]).
#[derive(Debug, Clone, Copy)]
pub struct EditorPictures<'a> {
    pub cache: &'a ImageCache,
    pub warn: iced::Color,
    pub library: &'a Path,
}

/// The library folder a symbol file at `path` reads its pictures from: a
/// symbol file sits in its library's `symbols/` folder.
pub(crate) fn symbol_library_root(path: &Path) -> &Path {
    (path.parent().and_then(Path::parent)).unwrap_or(Path::new(""))
}

/// What the canvas has for one picture.
#[derive(Debug, Clone)]
pub enum ImageEntry {
    /// Being read; nothing is drawn but the image's border.
    Loading,
    Raster(image::Handle),
    Vector(svg::Handle),
    /// Missing, refused or changed: the placeholder.
    Missing,
}

impl ImageEntry {
    /// The handle for `bytes` of `format`; the renderer decodes it once.
    pub(crate) fn of(format: ImageFormat, bytes: &Arc<[u8]>) -> Self {
        if format.is_vector() {
            Self::Vector(svg::Handle::from_memory(bytes.to_vec()))
        } else {
            Self::Raster(image::Handle::from_bytes(bytes.to_vec()))
        }
    }
}

/// The UI state of images: the pictures read so far, the project asset
/// scans (`assets`) and the Place Image dialog while it is open.
#[derive(Debug, Default)]
pub struct ImageCache {
    entries: HashMap<ImageKey, ImageEntry>,
    /// Sheets whose missing images Messages already named.
    warned: HashSet<PathBuf>,
    pub(crate) assets: super::assets::AssetIndex,
    pub(crate) dialog: Option<Box<super::dialog::PlaceDialog>>,
}

impl ImageCache {
    pub(crate) fn entry(&self, key: &ImageKey) -> Option<&ImageEntry> {
        self.entries.get(key)
    }

    /// Keep the picture of `bytes` for `key`.
    fn put(&mut self, key: ImageKey, format: ImageFormat, bytes: &Arc<[u8]>) {
        self.entries.insert(key, ImageEntry::of(format, bytes));
    }

    /// Messages named a missing image of `sheet` outside a canvas read (a
    /// pasted part's picture no project gives, #4367).
    pub(crate) fn note_warned(&mut self, sheet: &Path) {
        self.warned.insert(sheet.to_path_buf());
    }

    /// Whether Messages already named the missing images of `sheet`.
    #[cfg(test)]
    pub(crate) fn has_warned(&self, sheet: &Path) -> bool {
        self.warned.contains(sheet)
    }

    /// Forget the missing pictures, so the next look reads their files again
    /// (a copy into the project landed, or a file was put back).
    pub(crate) fn retry_missing(&mut self) {
        self.entries
            .retain(|_, entry| !matches!(entry, ImageEntry::Missing));
        self.warned.clear();
        self.assets.invalidate();
    }
}

impl Signex {
    /// The folder a sheet's image paths are relative to: its project's, or
    /// for a sheet in no project, its own.
    pub(crate) fn image_root(&self, sheet: &Path) -> PathBuf {
        root_in(self.document_state.document_project(sheet), sheet)
    }

    /// [`Self::image_root`] of every open sheet, from one read of the
    /// ownership index: a read per sheet made a scan O(sheets²) (#3749).
    pub(crate) fn image_roots(&self) -> HashMap<PathBuf, PathBuf> {
        image_roots(self)
    }

    /// What `finish_update` starts for images: the pictures the canvas lacks,
    /// the reads of pasted parts' pictures and, when it is owed, a scan of
    /// the active sheet's assets.
    pub(crate) fn request_image_loads(&mut self) -> Task<Message> {
        request_image_loads(self)
    }

    /// Start reading the pictures of the active sheet's images the cache does
    /// not have. A picture still waiting to be copied into the project is
    /// taken from the pick, with no read.
    fn request_picture_loads(&mut self) -> Task<Message> {
        request_picture_loads(self)
    }

    /// A picture was read: keep it, or keep the placeholder and say once per
    /// sheet that its file is missing. A read for an entry that is no longer
    /// waiting is dropped.
    pub(super) fn picture_read(
        &mut self,
        key: ImageKey,
        sheet: &Path,
        read: Result<(ImageFormat, Arc<[u8]>), ImageReadError>,
    ) {
        picture_read(self, key, sheet, read)
    }

    /// A picture was read but could not be decoded (to flip it for a
    /// mirrored part): keep the placeholder and say so, never "missing".
    pub(super) fn picture_undecodable(&mut self, key: ImageKey, sheet: &Path, error: &str) {
        picture_undecodable(self, key, sheet, error)
    }
}

fn image_roots(app: &Signex) -> HashMap<PathBuf, PathBuf> {
    let docs = &app.document_state;
    let index = docs.ownership_index();
    (docs.engines.keys())
        .map(|path| {
            (
                path.clone(),
                root_in(index.owner(&docs.projects, path), path),
            )
        })
        .collect()
}

fn request_image_loads(app: &mut Signex) -> Task<Message> {
    let pictures = app.request_picture_loads();
    let editor = request_editor_picture_loads(app);
    let pasted = app.request_pasted_picture_reads();
    Task::batch([pictures, editor, pasted, app.request_asset_scan()])
}

/// Start reading the pictures of the active Symbol Editor tab's symbol
/// (#4367) the cache does not have, from its library's `assets/images/`:
/// a symbol file sits in its library's `symbols/` folder.
fn request_editor_picture_loads(app: &mut Signex) -> Task<Message> {
    let docs = &app.document_state;
    let Some(path) = (docs.tabs.get(docs.active_tab))
        .and_then(|tab| tab.kind.as_symbol_editor())
        .cloned()
    else {
        return Task::none();
    };
    let Some(editor) = docs.symbol_editors.get(&path) else {
        return Task::none();
    };
    let cache = &app.ui_state.image_cache;
    let root = symbol_library_root(&path);
    let mut seen = HashSet::new();
    let wanted: Vec<ImageKey> = (editor.primitive().images())
        .map(|image| ImageKey::in_library(image, root))
        .filter(|key| cache.entry(key).is_none())
        .filter(|key| seen.insert(key.clone()))
        .collect();
    if wanted.is_empty() {
        return Task::none();
    }
    let mut tasks = Vec::new();
    for key in wanted {
        app.ui_state
            .image_cache
            .entries
            .insert(key.clone(), ImageEntry::Loading);
        tasks.push(read_picture(root.to_path_buf(), path.clone(), key, None));
    }
    Task::batch(tasks)
}

fn request_picture_loads(app: &mut Signex) -> Task<Message> {
    let Some(sheet) = app.document_state.active_path.clone() else {
        return Task::none();
    };
    let Some(engine) = app.document_state.engines.get(&sheet) else {
        return Task::none();
    };
    let document = engine.document();
    let drawn = document.drawings.iter().filter_map(|d| match d {
        SchDrawing::Image(image) => Some(ImageKey::of(image)),
        _ => None,
    });
    // The pictures of the placed parts (#4367), flipped for a mirrored part.
    let parts = (document.placed_symbol_images().into_iter())
        .map(|placed| ImageKey::shown(placed.image, placed.mirrored));
    let mut seen = HashSet::new();
    let wanted: Vec<ImageKey> = drawn
        .chain(parts)
        .filter(|key| app.ui_state.image_cache.entry(key).is_none())
        .filter(|key| seen.insert(key.clone()))
        .collect();
    if wanted.is_empty() {
        return Task::none();
    }
    let root = app.image_root(&sheet);
    let mut tasks = Vec::new();
    for key in wanted {
        let pending = app
            .document_state
            .image_copies
            .iter()
            .find(|copy| copy.file == key.file && copy.hash == key.hash)
            .map(|copy| Arc::clone(&copy.bytes));
        if key.mirrored {
            // Flipping decodes the picture: never on the UI thread.
            app.ui_state
                .image_cache
                .entries
                .insert(key.clone(), ImageEntry::Loading);
            tasks.push(read_picture(root.clone(), sheet.clone(), key, pending));
            continue;
        }
        if let Some(bytes) = pending {
            let format = signex_types::image_asset::sniff_format(&bytes);
            match format {
                Some(format) => app.ui_state.image_cache.put(key, format, &bytes),
                None => {
                    app.ui_state
                        .image_cache
                        .entries
                        .insert(key, ImageEntry::Missing);
                }
            }
            continue;
        }
        app.ui_state
            .image_cache
            .entries
            .insert(key.clone(), ImageEntry::Loading);
        tasks.push(read_picture(root.clone(), sheet.clone(), key, None));
    }
    Task::batch(tasks)
}

/// Read the picture of `key` under `root` for `sheet` in a worker, or take
/// `pending`, the bytes of a copy not yet in the project; flip it when the
/// key is mirrored. The one read of a placed picture's file: a paste's read
/// takes it too (`paste_pictures.rs`).
pub(super) fn read_picture(
    root: PathBuf,
    sheet: PathBuf,
    key: ImageKey,
    pending: Option<Arc<[u8]>>,
) -> Task<Message> {
    Task::perform(
        async move {
            let (file, hash, mirrored) = (key.file.clone(), key.hash.clone(), key.mirrored);
            let load = crate::io_ports::worker::run_job(move || {
                let read = match pending {
                    Some(bytes) => signex_types::image_asset::sniff_format(&bytes)
                        .map(|format| (format, bytes))
                        .ok_or(ImageReadError::Refused(
                            signex_types::image_asset::ImageRefusal::UnknownFormat,
                        )),
                    None => super::read::read_placed_image(&root, &file, &hash),
                };
                match read {
                    Ok((format, bytes)) if mirrored => {
                        match super::mirror::mirrored(format, &bytes) {
                            Ok(flipped) => PictureLoad::Read(Ok(flipped)),
                            Err(error) => PictureLoad::Undecodable(undecodable_reason(error)),
                        }
                    }
                    read => PictureLoad::Read(read),
                }
            })
            .await
            .unwrap_or_else(|error| {
                PictureLoad::Read(Err(ImageReadError::Unreadable(error.to_string())))
            });
            (key, sheet, load)
        },
        |(key, sheet, load)| match load {
            PictureLoad::Read(read) => ImagesMsg::PictureRead { key, sheet, read }.into(),
            PictureLoad::Undecodable(error) => {
                ImagesMsg::PictureUndecodable { key, sheet, error }.into()
            }
        },
    )
}

/// What a picture read for the canvas came to.
enum PictureLoad {
    Read(Result<(ImageFormat, Arc<[u8]>), ImageReadError>),
    /// The file was read but its picture could not be decoded to flip it.
    Undecodable(String),
}

/// The decoder's words for a picture the mirror could not flip.
fn undecodable_reason(error: ImageReadError) -> String {
    match error {
        ImageReadError::Unreadable(why) => why,
        other => format!("{other:?}"),
    }
}

fn picture_read(
    app: &mut Signex,
    key: ImageKey,
    sheet: &Path,
    read: Result<(ImageFormat, Arc<[u8]>), ImageReadError>,
) {
    let cache = &mut app.ui_state.image_cache;
    if !matches!(cache.entries.get(&key), Some(ImageEntry::Loading)) {
        return;
    }
    match read {
        Ok((format, bytes)) => cache.put(key, format, &bytes),
        Err(_) => {
            let first = cache.warned.insert(sheet.to_path_buf());
            cache.entries.insert(key.clone(), ImageEntry::Missing);
            if first {
                let i18n = &app.ui_state.i18n;
                let name = sheet.file_name().map_or_else(
                    || sheet.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                crate::diagnostics::log_warning(
                    t!(i18n, ids::IMAGES_MISSING, "sheet" => name, "file" => key.file)
                        .into_string(),
                );
            }
        }
    }
}

fn picture_undecodable(app: &mut Signex, key: ImageKey, sheet: &Path, error: &str) {
    let cache = &mut app.ui_state.image_cache;
    if !matches!(cache.entries.get(&key), Some(ImageEntry::Loading)) {
        return;
    }
    cache.entries.insert(key.clone(), ImageEntry::Missing);
    let name = sheet.file_name().map_or_else(
        || sheet.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let i18n = &app.ui_state.i18n;
    crate::diagnostics::log_warning(
        t!(i18n, ids::IMAGES_UNDECODABLE, "sheet" => name, "file" => key.file, "error" => error)
            .into_string(),
    );
}

/// The folder `sheet`'s image paths are relative to, `project` owning it.
fn root_in(project: Option<&crate::app::state::LoadedProject>, sheet: &Path) -> PathBuf {
    match project {
        Some(project) => project.dir().to_path_buf(),
        None => sheet.parent().map(Path::to_path_buf).unwrap_or_default(),
    }
}
