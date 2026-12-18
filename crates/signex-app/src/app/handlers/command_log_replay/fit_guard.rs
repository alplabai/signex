//! The target check of `toggle_part_fit` (#3372). The toggle flips the
//! recorded parts' fit in the active variant, so run on its own result it
//! would take that result back. A replay runs only in the project and active
//! variant the row ran in, on the placement it showed, with the recorded
//! parts as the command found them and the variant's fit settings as the
//! command found them. Rules: `docs/COMMAND_LOG.md`, "Replay".

use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};
use signex_types::pcb::SymbolLink;
use signex_types::project::VariantSettings;
use signex_types::schematic::{InstancePath, SelectedItem};

use super::run::document_name;
use super::sheet_guard::SheetTargetGuard;
use crate::app::Signex;
use crate::panels::command_log::LogRow;

/// One fit a variant sets: the entry's designator, its placed part and the
/// fit.
type FitEntry = (String, Option<SymbolLink>, bool);

/// What a fit toggle found: its parts on the sheet, the project and variant
/// it set them in, the placement the sheet showed and the variant's fits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FitTargetGuard {
    pub(super) sheet: SheetTargetGuard,
    project: PathBuf,
    variant: String,
    shown: Option<InstancePath>,
    fits: Vec<FitEntry>,
}

impl FitTargetGuard {
    /// Whether the variant's fits and the parts are as the command found
    /// them, once the project, variant and placement are known to match.
    fn holds_as_found(
        &self,
        sheet: &signex_types::schematic::SchematicSheet,
        settings: &VariantSettings,
    ) -> bool {
        self.sheet.holds_as_found(sheet) && fits_of(settings, &self.variant) == self.fits
    }
}

/// Every fit `settings` give a part in `variant`, in the order set. An entry
/// that only sets values, not the fit, is left out.
fn fits_of(settings: &VariantSettings, variant: &str) -> Vec<FitEntry> {
    settings
        .parts
        .iter()
        .filter(|part| part.variant.eq_ignore_ascii_case(variant.trim()))
        .filter_map(|part| {
            let fitted = part.fitted?;
            Some((part.designator.clone(), part.part.clone(), fitted))
        })
        .collect()
}

impl Signex {
    /// What a fit toggle on `items` of the sheet at `document` finds before
    /// it runs; `None` when the sheet is not open or is in no project.
    pub(super) fn read_fit_guard(
        &self,
        document: &Path,
        items: &[SelectedItem],
    ) -> Option<FitTargetGuard> {
        read_fit_guard(self, document, items)
    }

    /// Why a fit toggle's replay cannot run where `document` is now: another
    /// project, another active variant or another placement shown. `None`
    /// when all three are the row's.
    pub(super) fn fit_target_moved(
        &self,
        row: &LogRow,
        guard: &FitTargetGuard,
        document: &Path,
    ) -> Option<Translatable> {
        fit_target_moved(self, row, guard, document)
    }

    /// Whether the parts and the variant's fits are as the fit toggle found
    /// them, in the project the row ran in.
    pub(super) fn fit_guard_holds(&self, guard: &FitTargetGuard, document: &Path) -> bool {
        fit_guard_holds(self, guard, document)
    }
}

fn read_fit_guard(app: &Signex, document: &Path, items: &[SelectedItem]) -> Option<FitTargetGuard> {
    let engine = app.document_state.engines.get(document)?;
    let project = app.document_state.document_project(document)?;
    let variant = project.data.active_variant_name().to_string();
    Some(FitTargetGuard {
        sheet: SheetTargetGuard::of_items(engine.document(), items),
        project: project.path.clone(),
        fits: fits_of(&project.data.variant_settings, &variant),
        variant,
        shown: app.shown_placement(document),
    })
}

fn fit_target_moved(
    app: &Signex,
    row: &LogRow,
    guard: &FitTargetGuard,
    document: &Path,
) -> Option<Translatable> {
    let said = |id: signex_i18n::MessageId| {
        Translatable::new(id)
            .arg("command", row.label.clone())
            .arg("document", document_name(document))
    };
    let project = app.document_state.document_project(document);
    let Some(project) = project.filter(|project| project.path == guard.project) else {
        return Some(said(ids::COMMAND_LOG_REPLAY_OTHER_PROJECT));
    };
    let active = project.data.active_variant_name();
    if !active.eq_ignore_ascii_case(&guard.variant) {
        return Some(
            said(ids::COMMAND_LOG_REPLAY_OTHER_VARIANT)
                .arg("variant", guard.variant.clone())
                .arg("active", active.to_string()),
        );
    }
    if app.shown_placement(document) != guard.shown {
        return Some(said(ids::COMMAND_LOG_REPLAY_OTHER_PLACEMENT));
    }
    None
}

fn fit_guard_holds(app: &Signex, guard: &FitTargetGuard, document: &Path) -> bool {
    let Some(engine) = app.document_state.engines.get(document) else {
        return false;
    };
    let project = app.document_state.document_project(document);
    project
        .filter(|project| project.path == guard.project)
        .is_some_and(|project| {
            guard.holds_as_found(engine.document(), &project.data.variant_settings)
        })
}
