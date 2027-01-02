//! `place_graphic path=<image> at=x,y [width=<mm>] [document=..]` and
//! `relink_image path=<image> (file=<asset> | id=..) [document=..]` (#1116):
//! an image file placed on a sheet, and the placed images that name one file
//! (or one image) pointed at another. The file was read and checked before the
//! command ran (`command/edit_reads.rs`); one from outside the project is
//! copied in when a sheet that names it is saved. Place ▸ Graphic… and the
//! Properties buttons (`images/place.rs`, `images/relink.rs`) use the same
//! copy and the same relink. Rules: docs/SCHEMATIC_IMAGES.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use signex_engine::{Command, CopiedSelection, Engine};
use signex_i18n_ids::{Translatable, ids};
use signex_types::image_asset::{ImageReadError, ImageRefusal, PendingImageCopy, PickedImage};
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    Point, SchDrawing, SchImage, SchematicSheet, first_size_mm, free_area_mm,
};
use uuid::Uuid;

use super::edit_sheet::plan_as_on_edit_sheet;
use super::images::image_id;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadSheet, RunShown, SheetAnswer, SheetPlan,
    path_operand, text,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// Which images a relink points at the new file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelinkScope {
    /// Every image naming this project-relative file, on every sheet of the
    /// project (Relink…).
    File(String),
    /// One image of the sheet the edit acts on (Replace…).
    Image(Uuid),
}

impl RelinkScope {
    fn takes(&self, image: &SchImage) -> bool {
        match self {
            Self::File(file) => image.file == *file,
            Self::Image(id) => image.uuid == *id,
        }
    }
}

/// The sheets of a project by path, closed ones as read from disk.
pub type ProjectSheets = HashMap<PathBuf, SchematicSheet>;

/// Images pointed at another file, as one undo step over the sheets that
/// hold them.
#[derive(Debug)]
pub(crate) struct RelinkPlan {
    /// The sheet the edit acts on.
    pub(crate) target: PathBuf,
    pub(crate) scope: RelinkScope,
    pub(crate) picked: Arc<PickedImage>,
    /// The sheets that change.
    pub(crate) sheets: Vec<PathBuf>,
    /// Those of them that are closed, as read.
    pub(crate) loaded: ProjectSheets,
    pub(crate) answer: Value,
}

/// The commands that point the images `scope` takes on `sheet` at `picked`.
pub(crate) fn relink_commands(
    sheet: &SchematicSheet,
    scope: &RelinkScope,
    picked: &PickedImage,
) -> Vec<Command> {
    let px = [picked.facts.width_px, picked.facts.height_px];
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::Image(image) if scope.takes(image) => Some(Command::UpdateSchDrawing {
                drawing: SchDrawing::Image(image.relinked(&picked.file, &picked.facts.hash, px)),
            }),
            _ => None,
        })
        .collect()
}

/// `picked` as content to place on `sheet`: an image `width` mm wide, else
/// its first size on that sheet (mockup row 204), the height following the
/// file's aspect ratio. Anchored at its centre on a grid of `grid_mm`.
pub(crate) fn image_copy(
    picked: &PickedImage,
    width: Option<f64>,
    sheet: Option<&SchematicSheet>,
    grid_mm: f64,
    ids: &mut dyn IdSource,
) -> Result<CopiedSelection, String> {
    let natural = picked.facts.natural_size_mm();
    let size = match width {
        Some(width) => (width, width * natural.1 / natural.0),
        None => first_size_mm(natural, sheet.map_or(natural, free_area_mm)),
    };
    let mut image = SchImage::new(
        ids.next_id(),
        Point::new(0.0, 0.0),
        size,
        picked.file.clone(),
        picked.facts.hash.clone(),
    );
    image.source_px = Some([picked.facts.width_px, picked.facts.height_px]);
    CopiedSelection::from_drawings(vec![SchDrawing::Image(image)], grid_mm, ids)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| picked.file.clone())
}

/// Why an image file was not used.
pub(crate) fn read_refusal(error: &ImageReadError) -> Translatable {
    match error {
        ImageReadError::Refused(refusal) => broken_rule(refusal),
        ImageReadError::Unreadable(why) => {
            Translatable::new(ids::IMAGES_REFUSAL_UNREADABLE).arg("error", why.as_str())
        }
        ImageReadError::Changed => Translatable::new(ids::IMAGES_REFUSAL_CHANGED),
    }
}

/// The rule of the image checks a file breaks.
pub(crate) fn broken_rule(refusal: &ImageRefusal) -> Translatable {
    match refusal {
        ImageRefusal::EmptyPath => Translatable::new(ids::IMAGES_REFUSAL_EMPTY_PATH),
        ImageRefusal::AbsolutePath(_) => Translatable::new(ids::IMAGES_REFUSAL_ABSOLUTE),
        ImageRefusal::LeavesProject(_) => Translatable::new(ids::IMAGES_REFUSAL_LEAVES_PROJECT),
        ImageRefusal::TooLarge { bytes, limit } => Translatable::new(ids::IMAGES_REFUSAL_TOO_LARGE)
            .arg("bytes", *bytes)
            .arg("limit", *limit),
        ImageRefusal::UnknownFormat => Translatable::new(ids::IMAGES_REFUSAL_UNKNOWN_FORMAT),
        ImageRefusal::NoSize => Translatable::new(ids::IMAGES_REFUSAL_NO_SIZE),
        ImageRefusal::TooManyPixels { width, height } => {
            Translatable::new(ids::IMAGES_REFUSAL_TOO_MANY_PIXELS)
                .arg("width", *width)
                .arg("height", *height)
        }
        ImageRefusal::ExternalReference(reference) => {
            Translatable::new(ids::IMAGES_REFUSAL_EXTERNAL).arg("reference", reference.as_str())
        }
        ImageRefusal::NotARegularFile => Translatable::new(ids::IMAGES_REFUSAL_NOT_A_FILE),
        ImageRefusal::UnsupportedJpegColour => Translatable::new(ids::IMAGES_REFUSAL_JPEG_COLOUR),
    }
}

/// The optional `width` operand: a length in mm above zero.
fn width_operand(operands: &OperandValues) -> Result<Option<f64>, String> {
    if operands.get("width").is_none() {
        return Ok(None);
    }
    let raw = text(operands, "width")?;
    let width: f64 = raw
        .trim()
        .trim_end_matches("mm")
        .trim()
        .parse()
        .map_err(|_| format!("`width` must be a length in mm, got `{raw}`"))?;
    if !(width.is_finite() && width > 0.0) {
        return Err(format!("`width` must be above zero, got `{raw}`"));
    }
    Ok(Some(width))
}

/// The images `relink_image` acts on: `file` or `id`, exactly one.
fn relink_scope(operands: &OperandValues) -> Result<RelinkScope, String> {
    match (operands.get("file"), operands.get("id")) {
        (Some(_), Some(_)) => Err("`relink_image` takes `file` or `id`, not both".to_string()),
        (Some(_), None) => {
            let file = text(operands, "file")?;
            let file = signex_types::image_asset::checked_asset_path(file)
                .map_err(|refusal| refusal.to_string())?;
            Ok(RelinkScope::File(file))
        }
        (None, Some(_)) => image_id(operands).map(RelinkScope::Image),
        (None, None) => Err(
            "`relink_image` needs `file` (every image naming it) or `id` (one image)".to_string(),
        ),
    }
}

fn images_on(sheet: &SchematicSheet) -> impl Iterator<Item = &SchImage> {
    sheet.drawings.iter().filter_map(|drawing| match drawing {
        SchDrawing::Image(image) => Some(image),
        _ => None,
    })
}

/// The image on `sheet` that was not there `before`, as `place_graphic`
/// answers it.
fn placed_answer(sheet: &SchematicSheet, before: &HashSet<Uuid>, picked: &PickedImage) -> Value {
    let Some(image) = images_on(sheet).find(|image| !before.contains(&image.uuid)) else {
        return json!({ "placed": 0 });
    };
    json!({
        "placed": 1,
        "id": image.uuid.to_string(),
        "file": image.file,
        "hash": image.hash,
        "format": picked.facts.format.as_str(),
        "width_px": picked.facts.width_px,
        "height_px": picked.facts.height_px,
        "size": [image.width, image.height],
        "copied_on_save": picked.needs_copy,
    })
}

impl DocumentState {
    pub(super) fn plan_place_graphic(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_as_on_edit_sheet(call, operands, |sheet| {
            let path = path_operand(operands)?;
            let at = self.grid_point(call, sheet, operands, "at")?;
            let width = width_operand(operands)?;
            let picked = self.picked_image(path)?;
            let document = self.engines.get(sheet).map(Engine::document);
            let grid_mm = call.view_grid_mm;
            let copied = image_copy(&picked, width, document, grid_mm, &mut &call.ids)?;
            let before: HashSet<Uuid> = (document.into_iter().flat_map(images_on))
                .map(|image| image.uuid)
                .collect();
            let commands = (copied.payload)
                .place_commands(at, &mut &call.ids)
                .map_err(|error| format!("It could not be placed: {error}"))?;
            let answered = Arc::clone(&picked);
            let read = ReadSheet(Box::new(move |sheet, _, _| {
                placed_answer(sheet, &before, &answered)
            }));
            let plan = SheetPlan {
                sheet: sheet.to_path_buf(),
                commands,
                answer: SheetAnswer::Read(read),
                shown: RunShown::PLACED_BATCH_FONTS_CHECKED,
                asked: AskedAs::Operands,
                notices: Vec::new(),
            };
            Ok(CommandPlan::SheetWithImage { plan, picked })
        })
    }

    pub(super) fn plan_relink_image(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_as_on_edit_sheet(call, operands, |sheet| {
            let path = path_operand(operands)?;
            let scope = relink_scope(operands)?;
            let picked = self.picked_image(path)?;
            let in_project = self.document_project(sheet).is_some();
            let project = match &scope {
                RelinkScope::File(_) if in_project => Some(self.edit_project_set(sheet)?.sheets),
                _ => None,
            };
            let plan = self.plan_relink(sheet, scope, picked, project.as_ref())?;
            Ok(CommandPlan::RelinkImages(plan))
        })
    }

    /// The image file at `path` an edit places, as read and checked.
    fn picked_image(&self, path: &Path) -> Result<Arc<PickedImage>, PlanRefusal> {
        (self.prefetched_image(path)?).map_err(|error| PlanRefusal::Named(read_refusal(error)))
    }

    /// The images `scope` names pointed at `picked`, over the sheets that hold
    /// them. `target` is the sheet the edit acts on; `project` its project's
    /// sheets (closed ones as read), `None` for a loose sheet.
    pub(crate) fn plan_relink(
        &self,
        target: &Path,
        scope: RelinkScope,
        picked: Arc<PickedImage>,
        project: Option<&ProjectSheets>,
    ) -> Result<RelinkPlan, String> {
        let live = |path: &Path| self.engines.get(path).map(Engine::document);
        let mut candidates: Vec<(&Path, &SchematicSheet)> = Vec::new();
        match (&scope, project) {
            (RelinkScope::File(_), Some(sheets)) => {
                for (path, read) in sheets {
                    candidates.push((path.as_path(), live(path).unwrap_or(read)));
                }
                if !sheets.contains_key(target)
                    && let Some(sheet) = live(target)
                {
                    candidates.push((target, sheet));
                }
            }
            _ => candidates.push((target, live(target).ok_or("no schematic is open")?)),
        }
        candidates.sort_unstable_by_key(|(path, _)| *path);
        let mut sheets = Vec::new();
        let mut loaded = ProjectSheets::new();
        let mut images = 0;
        for (path, sheet) in candidates {
            let count = images_on(sheet).filter(|image| scope.takes(image)).count();
            if count == 0 {
                continue;
            }
            images += count;
            if !self.engines.contains_key(path) {
                loaded.insert(path.to_path_buf(), sheet.clone());
            }
            sheets.push(path.to_path_buf());
        }
        if sheets.is_empty() {
            return Err(match scope {
                RelinkScope::File(file) => format!("no image names {file}"),
                RelinkScope::Image(id) => format!("no image {id} on this sheet"),
            });
        }
        let answer = json!({
            "relinked": images,
            "sheets": &sheets,
            "file": picked.file,
            "hash": picked.facts.hash,
            "format": picked.facts.format.as_str(),
            "width_px": picked.facts.width_px,
            "height_px": picked.facts.height_px,
            "copied_on_save": picked.needs_copy,
        });
        Ok(RelinkPlan {
            target: target.to_path_buf(),
            scope,
            picked,
            sheets,
            loaded,
            answer,
        })
    }

    /// Remember that saving any sheet that places `picked` copies it into
    /// its project; a pick already in the project needs no copy. The copy is
    /// keyed by what it writes, not by the sheet it was picked on (#3249).
    pub(crate) fn note_image_copy(&mut self, picked: &PickedImage) {
        if !picked.needs_copy {
            return;
        }
        self.owe_image_copy(PendingImageCopy {
            root: picked.root.clone(),
            file: picked.file.clone(),
            hash: picked.facts.hash.clone(),
            bytes: Arc::clone(&picked.bytes),
        });
    }
}
