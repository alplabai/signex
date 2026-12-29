//! Place ▸ Graphic… (#1116): the file dialog, the read off the UI thread,
//! and the image on the cursor. The operand form shares
//! [`Signex::image_fragment`] and [`Signex::note_image_copy`]
//! (`command/image_operands.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::CopiedSelection;
use signex_i18n::{ids, t};
use signex_types::image_asset::{IMAGE_ASSET_DIR, ImageReadError, PendingImageCopy, PickedImage};
use signex_types::schematic::{Point, SchDrawing, SchImage, first_size_mm, free_area_mm};

use super::ImagesMsg;
use crate::app::handlers::dock::row_edit::refuse_early;
use crate::app::{Message, Signex};

/// The file kinds the dialog offers.
pub(super) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "svg"];

impl Signex {
    /// The sheet a picked image lands on: the active schematic, when it
    /// takes an edit. Says why not in the Messages panel.
    pub(super) fn image_target(&mut self) -> Option<PathBuf> {
        image_target(self)
    }

    /// Ask for the image file to place.
    pub(super) fn place_image_dialog(&mut self) -> Task<Message> {
        place_image_dialog(self)
    }

    /// The names, with their hashes, that picks not saved yet took under
    /// the images folder of `root`.
    pub(crate) fn pending_image_names(&self, root: &Path) -> Vec<(String, String)> {
        pending_image_names(self, root)
    }

    /// Read and check the picked file off the UI thread.
    pub(super) fn read_picked_file(&mut self, path: Option<PathBuf>) -> Task<Message> {
        read_picked_file(self, path)
    }

    /// The picked file was read: put the image on the cursor, or say why not.
    /// A read that lands after Esc, a tool change or a sheet switch is
    /// dropped.
    pub(super) fn picked_file_read(
        &mut self,
        path: &Path,
        target: &Path,
        epoch: u64,
        read: Result<Arc<PickedImage>, ImageReadError>,
    ) {
        picked_file_read(self, path, target, epoch, read)
    }

    /// `picked` as cursor content for the sheet `target`: an image `width`
    /// mm wide, else its first size on that sheet (mockup row 204), the
    /// height following the file's aspect ratio. Anchored at its centre.
    pub(crate) fn image_fragment(
        &self,
        picked: &PickedImage,
        width: Option<f64>,
        target: &Path,
    ) -> Result<CopiedSelection, String> {
        image_fragment(self, picked, width, target)
    }

    /// Remember that saving any sheet that places `picked` copies it into
    /// its project; a pick already in the project needs no copy. The copy is
    /// keyed by what it writes, not by the sheet it was picked on (#3249).
    pub(crate) fn note_image_copy(&mut self, picked: &PickedImage) {
        note_image_copy(self, picked)
    }
}

fn image_target(app: &mut Signex) -> Option<PathBuf> {
    if !app.has_active_schematic() {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::IMAGES_NOT_ON_SHEET).into_string(),
        );
        return None;
    }
    if let Some(reason) = refuse_early(app) {
        crate::diagnostics::log_warning(reason);
        return None;
    }
    app.document_state.active_path.clone()
}

fn place_image_dialog(app: &mut Signex) -> Task<Message> {
    if app.image_target().is_none() {
        return Task::none();
    }
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::IMAGES_DIALOG_TITLE)
        .filter_in(i18n, ids::IMAGES_FILTER, IMAGE_EXTENSIONS)
        .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
    Task::perform(dialog.pick_file(), |path| {
        ImagesMsg::FilePicked(path).into()
    })
}

fn pending_image_names(app: &Signex, root: &Path) -> Vec<(String, String)> {
    app.document_state
        .image_copies
        .iter()
        .filter(|copy| copy.root == root)
        .filter_map(|copy| {
            let name = copy.file.strip_prefix(IMAGE_ASSET_DIR)?.strip_prefix('/')?;
            Some((name.to_string(), copy.hash.clone()))
        })
        .collect()
}

fn read_picked_file(app: &mut Signex, path: Option<PathBuf>) -> Task<Message> {
    let Some(path) = path else {
        return Task::none();
    };
    let Some(target) = app.image_target() else {
        return Task::none();
    };
    let epoch = app.interaction_state.placement_epoch;
    let root = app.image_root(&target);
    let pending = app.pending_image_names(&root);
    Task::perform(
        async move {
            let read_path = path.clone();
            let read = crate::io_ports::worker::run_job(move || {
                super::read::read_picked_image(&read_path, &root, &pending).map(Arc::new)
            })
            .await
            .unwrap_or_else(|error| Err(ImageReadError::Unreadable(error.to_string())));
            (path, read)
        },
        move |(path, read)| {
            ImagesMsg::FileRead {
                path,
                target,
                epoch,
                read,
            }
            .into()
        },
    )
}

fn picked_file_read(
    app: &mut Signex,
    path: &Path,
    target: &Path,
    epoch: u64,
    read: Result<Arc<PickedImage>, ImageReadError>,
) {
    // Add image file… of the Place Image dialog: the file joins its list.
    let picked_name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    if app.dialog_took_pick(target, &read, picked_name) {
        return;
    }
    let current = epoch == app.interaction_state.placement_epoch
        && app.document_state.active_path.as_deref() == Some(target);
    if !current {
        crate::diagnostics::log_info(t!(app.ui_state.i18n, ids::IMAGES_CANCELLED).into_string());
        return;
    }
    let placed = read
        .map_err(|error| super::read_error_text(&app.ui_state.i18n, &error))
        .and_then(|picked| {
            let copied = app.image_fragment(&picked, None, target)?;
            Ok((picked, copied))
        });
    match placed {
        Ok((picked, copied)) => {
            app.note_image_copy(&picked);
            app.arm_fragment(copied, target);
        }
        Err(reason) => {
            let file = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            crate::diagnostics::log_warning(
                t!(app.ui_state.i18n, ids::IMAGES_REFUSED, "file" => file, "reason" => reason)
                    .into_string(),
            );
        }
    }
}

fn image_fragment(
    app: &Signex,
    picked: &PickedImage,
    width: Option<f64>,
    target: &Path,
) -> Result<CopiedSelection, String> {
    let natural = picked.facts.natural_size_mm();
    let size = match width {
        Some(width) => (width, width * natural.1 / natural.0),
        None => {
            let free = app
                .document_state
                .engines
                .get(target)
                .map_or(natural, |engine| free_area_mm(engine.document()));
            first_size_mm(natural, free)
        }
    };
    let mut image = SchImage::new(
        uuid::Uuid::now_v7(),
        Point::new(0.0, 0.0),
        size,
        picked.file.clone(),
        picked.facts.hash.clone(),
    );
    image.source_px = Some([picked.facts.width_px, picked.facts.height_px]);
    CopiedSelection::from_drawings(
        vec![SchDrawing::Image(image)],
        app.fragment_grid_mm(),
        &mut crate::app::engine_ids::app_ids(),
    )
    .map_err(|error| error.to_string())?
    .ok_or_else(|| picked.file.clone())
}

fn note_image_copy(app: &mut Signex, picked: &PickedImage) {
    if !picked.needs_copy {
        return;
    }
    queue_image_copy(
        app,
        PendingImageCopy {
            root: picked.root.clone(),
            file: picked.file.clone(),
            hash: picked.facts.hash.clone(),
            bytes: Arc::clone(&picked.bytes),
        },
    );
}

/// Wait `copy` for the next save, unless the same file is already waiting.
pub(super) fn queue_image_copy(app: &mut Signex, copy: PendingImageCopy) {
    let copies = &mut app.document_state.image_copies;
    if !copies
        .iter()
        .any(|known| known.writes(&copy.root, &copy.file, &copy.hash))
    {
        copies.push(copy);
    }
}
