//! A sheet symbol whose child file does not exist, shown in the Projects tree
//! as a `<file>  (missing)` row under its parent (#1618).
//!
//! Activating the row is the Create Sheet entry point (#1275), the same one
//! the Navigator's missing rows take. The sheet is never read: there is no
//! file, so the usual open path would only report a read error.

use super::*;
use crate::app::sheet_in_view::engine_in_view;

/// The sheet symbol behind a missing nested row.
pub(super) struct MissingChildSheet {
    /// The sheet carrying the symbol.
    pub(super) parent: std::path::PathBuf,
    /// Where the symbol's file should be.
    pub(super) child: std::path::PathBuf,
    /// The parent's row, to open it when it is not the focused sheet.
    parent_tree_path: Vec<usize>,
    parent_label: String,
}

impl Signex {
    /// The missing child the row at `tree_path` stands for, or `None` for any
    /// other row — including a *listed* page whose file is gone, which keeps
    /// reporting through the normal open.
    pub(super) fn missing_child_sheet_at(&self, tree_path: &[usize]) -> Option<MissingChildSheet> {
        missing_child_sheet_at(self, tree_path)
    }

    /// Say why Remove or Rename does nothing on a missing symbol row: there is
    /// no file to act on, and the symbol belongs to its parent sheet.
    /// A `.snxprj` page can still be excluded (`listed_ok`).
    pub(super) fn refuse_on_missing_child(
        &self,
        tree_path: &[usize],
        action: &str,
        listed_ok: bool,
    ) -> bool {
        refuse_on_missing_child(self, tree_path, action, listed_ok)
    }

    /// Open the Create Sheet dialog (#1275) for the symbol on `missing.parent`
    /// that names `missing.child`.
    ///
    /// The dialog acts on the focused sheet, so a parent that is not focused
    /// is opened first, on a worker like any tree open; the dialog follows
    /// when it lands ([`Self::resume_create_sheet`]). The file is not looked
    /// for here: the dialog refuses a name that exists, and its write never
    /// overwrites.
    pub(super) fn offer_create_child_sheet(
        &mut self,
        missing: &MissingChildSheet,
    ) -> iced::Task<Message> {
        offer_create_child_sheet(self, missing)
    }

    /// The parent sheet a Create Sheet request waits for was opened (or its
    /// open ended: `settled`). Opens the dialog if it is now focused.
    pub(crate) fn resume_create_sheet(&mut self, opened: &std::path::Path, settled: bool) {
        resume_create_sheet(self, opened, settled)
    }

    /// The sheet symbol on the focused sheet whose file is `child`.
    fn symbol_placing(&self, child: &std::path::Path) -> Option<uuid::Uuid> {
        symbol_placing(self, child)
    }
}

fn missing_child_sheet_at(app: &Signex, tree_path: &[usize]) -> Option<MissingChildSheet> {
    let row = app.sheet_info_at(tree_path)?;
    if !(row.is_child_reference && row.missing) {
        return None;
    }
    let parent_path = tree_path.split_last()?.1;
    let parent_label = signex_widgets::tree_view::get_node(
        app.document_view.panel_ctx.project_tree.as_slice(),
        parent_path,
    )?
    .label
    .clone();
    Some(MissingChildSheet {
        parent: app.tree_path_to_file_path(parent_path)?,
        child: app.tree_path_to_file_path(tree_path)?,
        parent_tree_path: parent_path.to_vec(),
        parent_label,
    })
}

fn refuse_on_missing_child(
    app: &Signex,
    tree_path: &[usize],
    action: &str,
    listed_ok: bool,
) -> bool {
    let refused = app.missing_child_sheet_at(tree_path).is_some()
        && !(listed_ok
            && app
                .sheet_info_at(tree_path)
                .is_some_and(|r| r.in_project_list));
    if refused {
        crate::diagnostics::log_warning(format!(
            "{action} cancelled: the sheet does not exist yet. Create it from this row, \
                 or change the sheet symbol on its parent."
        ));
    }
    refused
}

fn offer_create_child_sheet(app: &mut Signex, missing: &MissingChildSheet) -> iced::Task<Message> {
    app.ui_state.pending_create_sheet = Some((missing.parent.clone(), missing.child.clone()));
    let opening =
        app.open_project_tree_document(&missing.parent_tree_path, missing.parent_label.clone());
    match opening {
        Ok(task) => {
            // Focusing a tab that is already open needs no read.
            app.resume_create_sheet(&missing.parent, false);
            // Nothing focused and nothing reading: no open will ever
            // resume it, and a later unrelated open must not.
            if task.units() == 0 {
                app.ui_state.pending_create_sheet = None;
            }
            task
        }
        Err(error) => {
            app.ui_state.pending_create_sheet = None;
            crate::diagnostics::log_error("Failed to open the parent sheet", &error);
            iced::Task::none()
        }
    }
}

fn resume_create_sheet(app: &mut Signex, opened: &std::path::Path, settled: bool) {
    let Some((parent, child)) = app.ui_state.pending_create_sheet.clone() else {
        return;
    };
    let fold =
        crate::app::state::project_case::fold_of(app.document_state.document_project(&parent));
    let same = |a: &std::path::Path, b: &std::path::Path| {
        crate::app::state::scope::path_key_with(a, fold)
            == crate::app::state::scope::path_key_with(b, fold)
    };
    if !same(&parent, opened) {
        return;
    }
    let focused = app
        .active_tab_path()
        .is_some_and(|active| same(&active, &parent));
    if !focused && !settled {
        return;
    }
    app.ui_state.pending_create_sheet = None;
    let symbol = focused.then(|| app.symbol_placing(&child)).flatten();
    match symbol {
        Some(symbol) => app.open_create_child_sheet_dialog(symbol, true),
        None => crate::diagnostics::log_warning(format!(
            "Sheet {} cannot be created from the tree: {} could not be opened or no longer \
                 has a sheet symbol for it",
            child.display(),
            parent.display()
        )),
    }
}

fn symbol_placing(app: &Signex, child: &std::path::Path) -> Option<uuid::Uuid> {
    let engine = engine_in_view(app)?;
    let parent = app.active_tab_path()?;
    let dir = parent.parent()?;
    let wanted = crate::app::project_sheets::lexically_normalize(child);
    engine
        .document()
        .child_sheets
        .iter()
        .find(|c| {
            crate::app::project_sheets::resolve_child_reference(dir, &c.filename)
                .is_some_and(|p| p == wanted)
        })
        .map(|c| c.uuid)
}
