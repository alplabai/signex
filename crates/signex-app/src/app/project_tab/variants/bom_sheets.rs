//! The sheets `variant_bom` makes its parts from. It reads them here while
//! it needs the open libraries, by the rules `compare_variants` reads by
//! (`state::reads`): the walk starts at the same sheet, a sheet that is not
//! open is read from inside the project folder and up to the size limit, for
//! a person too, and its symbol bodies come from the same places.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;

use crate::app::core::project::paths::path_key_with;
use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::document_ids::{open_sheets_inside, readable_in};
use crate::app::project_bodies::read_bodies;
use crate::app::project_sheets::{
    ProjectSheetSet, assemble_loaded_sheets, open_sheets_snapshot, project_pages,
    project_root_sheet_path, read_sheet,
};
use crate::app::state::project_case::fold_of;
use crate::app::state::queries::QueryRefusal;
use crate::app::state::reads::{BodiesAt, StartPage, bodies_at, no_sheet_listed, refuse_over};
use crate::app::state::{DocumentState, LoadedProject, SheetUnreadable};
use crate::app::unread_sheets::{UnreadReason, UnreadSheet, sheets_a_whole_result_lacks};

/// Every sheet of a project, none of them left out.
pub(super) struct BomSheets {
    pub(super) start: StartPage,
    pub(super) pages: Vec<PathBuf>,
    pub(super) set: ProjectSheetSet,
}

/// Blocking: the sheets of `project`, or the refusal that names each one that
/// was not read. An open sheet counts as it is held; under `confine` only
/// while it resolves inside that folder.
pub(super) fn read_bom_sheets(
    docs: &DocumentState,
    project: &LoadedProject,
    confine: Option<&Path>,
) -> Result<BomSheets, QueryRefusal> {
    let start = StartPage::of(project).ok_or_else(no_sheet_listed)?;
    let pages = project_pages(Some(project));
    let open = open_sheets_snapshot(docs);
    let open = open_sheets_inside(&open, confine);
    let fold = fold_of(Some(project));
    // By key: a page may be spelled in another case than its tab.
    let held: HashMap<String, &SchematicSheet> = (open.iter())
        .map(|(path, sheet)| (path_key_with(path, fold), sheet))
        .collect();
    let unread = RefCell::new(HashMap::new());
    let load = |path: &Path| match held.get(&path_key_with(path, fold)) {
        Some(sheet) => Ok(Some((*sheet).clone())),
        None => read_closed(project, path, &|sheet: UnreadSheet| {
            unread.borrow_mut().insert(sheet.path.clone(), sheet);
        }),
    };
    let set = assemble_loaded_sheets(&load, &pages, &start.path, fold);
    let declared: Vec<PathBuf> = (pages.iter().cloned())
        .chain(project_root_sheet_path(project))
        .collect();
    let unread = unread.into_inner();
    let noted = |path: &Path| unread.get(path).cloned();
    refuse_over(&sheets_a_whole_result_lacks(&set, &declared, &noted))?;
    Ok(BomSheets { start, pages, set })
}

/// Blocking: the sheet at `path`, which is not open, with its symbol bodies.
/// `note` hears of one that was not read whole.
fn read_closed(
    project: &LoadedProject,
    path: &Path,
    note: &dyn Fn(UnreadSheet),
) -> Result<Option<SchematicSheet>, SheetUnreadable> {
    if let Err(why) = readable_in(project.dir(), path) {
        let reason = UnreadReason::of_refusal(&why);
        note(UnreadSheet::new(path, reason));
        if reason == UnreadReason::Missing {
            return Ok(None);
        }
        return Err(SheetUnreadable::new(
            UnreadableCause::Refused,
            why.to_string(),
        ));
    }
    let Some(text) = read_sheet(path)? else {
        return Ok(None);
    };
    let parsed = SnxSchematic::parse(&text).map_err(|error| {
        SheetUnreadable::parse_failed(&error, format!("could not be parsed ({error})"))
    })?;
    let mut sheet = parsed.sheet;
    let file = match bodies_at(project, path, &mut sheet) {
        BodiesAt::Sheet => return Ok(Some(sheet)),
        BodiesAt::File(named) => named,
        BodiesAt::Nowhere => {
            note(UnreadSheet::without_bodies(path, None));
            return Ok(Some(sheet));
        }
    };
    let read = readable_in(project.dir(), &file)
        .map_err(|why| UnreadReason::of_refusal(&why))
        .and_then(|()| read_bodies(&file));
    match read {
        Ok(bodies) => {
            if !bodies.is_some_and(|bodies| bodies.hydrate(&mut sheet)) {
                note(UnreadSheet::without_bodies(path, None));
            }
        }
        Err(reason) => note(UnreadSheet::without_bodies(path, Some((file, reason)))),
    }
    Ok(Some(sheet))
}
