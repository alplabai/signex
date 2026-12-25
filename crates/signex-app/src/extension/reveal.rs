//! Moving the view to objects an extension names (#3896): the document is
//! opened or focused, and its canvas framed on the objects as Jump to frames
//! one (`fit_rect`). An object the document no longer holds is reported and
//! the view stays where it was. A GUI adapter: it stays out of `app/core/`
//! (ADR-0006). Rules: `docs/EXTENSION_API.md`, "Revealing objects".

use std::fmt;
use std::path::{Path, PathBuf};

use iced::Task;
use pcb_geom::nm_to_mm;
use signex_types::document_id::DocumentId;
use uuid::Uuid;

use super::writes::Asker;
use super::{DocumentKind, ExtensionId, ExtensionMsg};
use crate::app::document_ids::{DocumentEntry, DocumentTarget};
use crate::app::{Message, Signex, fit_rect};

/// A box in document mm: `[min_x, min_y, max_x, max_y]`.
type WorldBox = [f64; 4];

/// Why a reveal did not frame its objects. The view did not move to them.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RevealRefused {
    /// No open or listed document has the id.
    UnknownDocument,
    /// The document is not a sheet or a board, so it has no canvas to move.
    NotACanvas(DocumentKind),
    /// The request named no object.
    NoObjects,
    /// The document does not hold these objects (any more), in the order
    /// the request named them. The view was not moved.
    Gone(Vec<Uuid>),
    /// The document could not be shown; the text says why.
    NotShown(String),
}

impl fmt::Display for RevealRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDocument => f.write_str("no document has that id"),
            Self::NotACanvas(kind) => {
                write!(f, "a {} document has no canvas to reveal", kind.as_str())
            }
            Self::NoObjects => f.write_str("no object was named"),
            Self::Gone(ids) => write!(f, "{} object(s) are no longer in the document", ids.len()),
            Self::NotShown(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for RevealRefused {}

/// The reply to [`reveal_objects`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ObjectsRevealed {
    /// The document the request named.
    pub document: DocumentId,
    /// The objects the request named.
    pub objects: Vec<Uuid>,
    /// The view is on the objects, or why it is not.
    pub result: Result<(), RevealRefused>,
}

/// The message that shows `objects` of `document` (a sheet or a board, by
/// the id `DocumentReader` reads it by): the document is focused, or opened
/// when an open project only lists it, and its canvas is framed so every
/// object is in view by its outline, one sheet object as Jump to frames
/// it. A document parked with unsaved edits gets its tab back. The selection is
/// left as it is. When the document does not hold one of the objects, the
/// reply names it and the view is not moved. The owner's `update` receives
/// an [`ObjectsRevealed`].
pub fn reveal_objects(owner: &ExtensionId, document: DocumentId, objects: Vec<Uuid>) -> Message {
    let ask = RevealAsk::Reveal(Target { document, objects });
    Message::Extension(ExtensionMsg::new(owner.clone(), ask))
}

/// What a reveal names.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    document: DocumentId,
    objects: Vec<Uuid>,
}

/// A reveal, or its step once the document it opened is read. Not public:
/// an extension asks only through [`reveal_objects`].
#[derive(Debug, Clone)]
pub(crate) enum RevealAsk {
    Reveal(Target),
    /// The open a reveal started has run: frame now if the document shows.
    Opened(Target),
}

impl Signex {
    /// Run the reveal `message` asks for, if it is one (#3896): the task
    /// that answers the extension, else `None` and the message goes to its
    /// extension as any other.
    pub(crate) fn run_extension_reveal(&mut self, message: &ExtensionMsg) -> Option<Task<Message>> {
        run_extension_reveal(self, message)
    }
}

fn run_extension_reveal(app: &mut Signex, message: &ExtensionMsg) -> Option<Task<Message>> {
    let ask = message.payload::<RevealAsk>()?.clone();
    let requester = super::requester::effective(message.requester(), app.extensions.agent_origin);
    let asker = Asker {
        owner: message.extension().clone(),
        requester,
    };
    Some(match ask {
        RevealAsk::Reveal(target) => reveal(app, &asker, target, true),
        RevealAsk::Opened(target) => reveal(app, &asker, target, false),
    })
}

/// Frame `target` when its document is held; else open it (only when
/// `may_open`) and frame it once the open has run.
fn reveal(app: &mut Signex, asker: &Asker, target: Target, may_open: bool) -> Task<Message> {
    let located = locate(app, &target);
    let result = match located {
        Ok((entry, path)) if !is_held(&entry) => {
            if may_open {
                return open_then_reveal(app, asker, target, path);
            }
            Err(RevealRefused::NotShown(format!(
                "{} did not open in time; ask again once it shows",
                path.display()
            )))
        }
        Ok((entry, path)) => frame(app, entry.kind, &path, &target.objects),
        Err(refused) => Err(refused),
    };
    asker.reply(ObjectsRevealed {
        document: target.document,
        objects: target.objects,
        result,
    })
}

/// The sheet or board `target` names, and its path.
fn locate(app: &Signex, target: &Target) -> Result<(DocumentEntry, PathBuf), RevealRefused> {
    if target.objects.is_empty() {
        return Err(RevealRefused::NoObjects);
    }
    let named = DocumentTarget::Id(target.document);
    let entry = app
        .entry_named(app.all_document_entries(), &named)
        .ok_or(RevealRefused::UnknownDocument)?;
    if !matches!(entry.kind, DocumentKind::Schematic | DocumentKind::Pcb) {
        return Err(RevealRefused::NotACanvas(entry.kind));
    }
    let path = entry.path.clone().ok_or(RevealRefused::UnknownDocument)?;
    Ok((entry, path))
}

/// Is the document in memory, so its objects can be looked up now?
fn is_held(entry: &DocumentEntry) -> bool {
    entry.key.is_some() && entry.loaded
}

/// Open the listed document at `path`, then run the reveal's next step.
fn open_then_reveal(
    app: &mut Signex,
    asker: &Asker,
    target: Target,
    path: PathBuf,
) -> Task<Message> {
    match app.open_document_path(path) {
        Ok(open) => open.chain(asker.reply(RevealAsk::Opened(target))),
        Err(error) => asker.reply(ObjectsRevealed {
            document: target.document,
            objects: target.objects,
            result: Err(RevealRefused::NotShown(error.to_string())),
        }),
    }
}

/// Look every object up first, so a gone one moves nothing; then focus the
/// document and queue the fit.
fn frame(
    app: &mut Signex,
    kind: DocumentKind,
    path: &Path,
    objects: &[Uuid],
) -> Result<(), RevealRefused> {
    let world = match kind {
        DocumentKind::Schematic => sheet_extent(app, path, objects)?,
        _ => board_extent(app, path, objects)?,
    };
    let focused = match kind {
        DocumentKind::Schematic => app.focus_open_sheet(path),
        _ => focus_board(app, path),
    };
    if !focused {
        return Err(RevealRefused::NotShown(format!(
            "{} cannot be shown in the main window now",
            path.display()
        )));
    }
    let rect = fit_rect(world);
    match kind {
        DocumentKind::Schematic => app.interaction_state.canvas.pending_fit.set(Some(rect)),
        _ => app.interaction_state.pcb_canvas.pending_fit.set(Some(rect)),
    }
    Ok(())
}

/// Bring the board's tab to the front. A board parked when its dirty tab
/// closed gets its tab back with its unsaved edits, as a sheet does.
fn focus_board(app: &mut Signex, path: &Path) -> bool {
    if app.activate_tab_for_path(path) {
        return true;
    }
    let title = path.file_stem().map_or_else(
        || "Board".to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    app.attach_parked_pcb_tab(path.to_path_buf(), title)
}

/// The box that frames the sheet objects: one object's anchor, the point
/// Jump to centres on, else every object's outline as the selection draws
/// it. An object with only one of the two is framed by that one.
fn sheet_extent(app: &Signex, path: &Path, objects: &[Uuid]) -> Result<WorldBox, RevealRefused> {
    let engine = (app.document_state.engines.get(path)).ok_or_else(|| not_held(path))?;
    let items = found(objects, |id| engine.item_by_uuid(id))?;
    let sheet = engine.document();
    let outlines = crate::schematic_runtime::selection::selection_boxes(
        sheet,
        &items,
        &crate::schematic_runtime::Designators::new(),
        crate::schematic_runtime::WireWidths::default(),
    );
    let single = items.len() == 1;
    let boxes = items.iter().zip(outlines).filter_map(|(item, outline)| {
        let outline = outline.map(|b| [b.min_x, b.min_y, b.max_x, b.max_y]);
        let anchor = sheet.item_anchor(item).map(|at| [at.x, at.y, at.x, at.y]);
        if single {
            anchor.or(outline)
        } else {
            outline.or(anchor)
        }
    });
    union(boxes)
        .ok_or_else(|| RevealRefused::NotShown("the objects have no extent to frame".to_string()))
}

/// The box around the board items, as their marks outline them.
fn board_extent(app: &Signex, path: &Path, objects: &[Uuid]) -> Result<WorldBox, RevealRefused> {
    let board = (app.document_state.pcb_board(path)).ok_or_else(|| not_held(path))?;
    extent(objects, |id| {
        let rect = pcb_geom::item_box(board, id)?;
        Some([
            nm_to_mm(rect.min.x),
            nm_to_mm(rect.min.y),
            nm_to_mm(rect.max.x),
            nm_to_mm(rect.max.y),
        ])
    })
}

fn not_held(path: &Path) -> RevealRefused {
    RevealRefused::NotShown(format!("{} is not loaded", path.display()))
}

/// The union of every object's box; the objects `box_of` does not find, in
/// order, when there are any.
fn extent(
    objects: &[Uuid],
    box_of: impl Fn(Uuid) -> Option<WorldBox>,
) -> Result<WorldBox, RevealRefused> {
    union(found(objects, box_of)?).ok_or(RevealRefused::NoObjects)
}

/// What `find` finds for every object, in order; the objects it does not
/// find, in order, when there are any.
fn found<T>(objects: &[Uuid], find: impl Fn(Uuid) -> Option<T>) -> Result<Vec<T>, RevealRefused> {
    let mut gone = Vec::new();
    let mut hits = Vec::with_capacity(objects.len());
    for &id in objects {
        match find(id) {
            Some(hit) => hits.push(hit),
            None => gone.push(id),
        }
    }
    if gone.is_empty() {
        Ok(hits)
    } else {
        Err(RevealRefused::Gone(gone))
    }
}

/// The box around every box; `None` for none.
fn union(boxes: impl IntoIterator<Item = WorldBox>) -> Option<WorldBox> {
    boxes
        .into_iter()
        .reduce(|[a0, b0, a1, b1], [x0, y0, x1, y1]| {
            [a0.min(x0), b0.min(y0), a1.max(x1), b1.max(y1)]
        })
}

#[cfg(test)]
#[path = "reveal_tests.rs"]
mod tests;
