//! The parts a canvas draws greyed and crossed out (#1294): marked DNP, or
//! not fitted in the project's active variant, while "Cross out not-fitted
//! parts" is on. Which parts is decided by `signex_output::PlacedFits`, the
//! PDF and SVG export's own rule: across the project's open sheets, so a
//! part whose units sit on several sheets reads as the BOM reads it. A
//! repeated sheet shows every channel at once, so a part is crossed out only
//! when no channel fits it (#2662). This file only feeds it the sheets,
//! their placements and the project.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

use signex_net::ChannelDesignators;
use signex_types::project::VariantSettings;
use signex_types::schematic::{InstancePath, SchematicSheet};

use super::super::*;
use crate::canvas::{CanvasSlot, FitSheetKey, NotFittedKey};

impl Signex {
    /// Re-resolve the not-fitted parts of every schematic canvas: the active
    /// one, the undocked windows and the unfocused tile panes. Each canvas
    /// recomputes only when what its parts depend on moved.
    pub(crate) fn refresh_all_not_fitted(&mut self) {
        refresh_all_not_fitted(self)
    }

    /// Re-resolve the active canvas's not-fitted parts, clearing its content
    /// cache only when they changed. Cheap while nothing they depend on moved.
    pub(crate) fn refresh_canvas_not_fitted(&mut self) {
        refresh_canvas_not_fitted(self)
    }

    /// Re-resolve every undocked window's and unfocused tile pane's
    /// not-fitted parts. Such a canvas is not the active one, so a variant
    /// switch or an edit of its sheet reaches it only from here.
    pub(crate) fn refresh_window_not_fitted(&mut self) {
        refresh_window_not_fitted(self)
    }

    /// The parts `key` stands for; none while the preference is off.
    fn not_fitted_of(&self, key: &NotFittedKey) -> HashSet<uuid::Uuid> {
        not_fitted_of(self, key)
    }

    /// The symbols of the sheet at `path` not fitted in its project's active
    /// variant at every placement its shown placement (the root chain when
    /// none is known) compiles to, the fit decided across `sheets`. Empty
    /// when `path` has no engine.
    fn not_fitted_across(&self, path: &Path, sheets: &[FitSheetKey]) -> HashSet<uuid::Uuid> {
        not_fitted_across(self, path, sheets)
    }

    /// The fit of every part of the open `sheets` at their placements, in the
    /// active variant of the project owning `path`, decided as the BOM does
    /// (`signex_output::PlacedFits`). A repeated sheet's channels are decided
    /// on their stamped designators. The board reads it too (#3152).
    pub(super) fn placed_fits_across(
        &self,
        path: &Path,
        sheets: &[FitSheetKey],
    ) -> signex_output::PlacedFits {
        placed_fits_across(self, path, sheets)
    }

    /// The sheet symbols (uuid, designator) of the hierarchy walk describing
    /// `path`; empty when none is known.
    fn walk_sheet_symbols(&self, path: &Path) -> Vec<(uuid::Uuid, String)> {
        walk_sheet_symbols(self, path)
    }

    /// Every placement the shown placement of `path` compiles to: each
    /// channel of a repeated sheet, else the shown placement itself.
    fn compiled_shown_placements(
        &self,
        path: &Path,
        symbols: &[(uuid::Uuid, String)],
    ) -> Vec<InstancePath> {
        compiled_shown_placements(self, path, symbols)
    }

    /// Every open sheet the walk describing `path` reaches, with the
    /// placements it compiles to (a repeated sheet's channels), in path
    /// order: the sheets a part's fit is decided across. `path` itself at
    /// its shown placement when the walk does not reach it. A sheet that is
    /// not open is not counted (#2662, see `docs/MULTI_CHANNEL.md`).
    pub(super) fn fit_sheets(&self, path: &Path) -> Vec<FitSheetKey> {
        fit_sheets(self, path)
    }

    /// What the not-fitted parts of the sheet at `path` are a function of:
    /// the designators' inputs, the sheets the fit is decided across, the
    /// active variant's name and the project's variant settings. `None`
    /// while the preference is off.
    fn not_fitted_key_for(&self, path: &Path) -> NotFittedKey {
        not_fitted_key_for(self, path)
    }

    /// Whether `stored`, computed for a canvas now showing `path`, still
    /// holds; compared without copying the variant settings.
    fn not_fitted_key_matches(&self, stored: &NotFittedKey, path: Option<&Path>) -> bool {
        not_fitted_key_matches(self, stored, path)
    }
}

fn refresh_all_not_fitted(app: &mut Signex) {
    app.refresh_canvas_not_fitted();
    app.refresh_window_not_fitted();
    app.refresh_board_not_fitted();
}

fn refresh_canvas_not_fitted(app: &mut Signex) {
    let path = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let stored = app
        .interaction_state
        .active_canvas()
        .not_fitted_key
        .as_ref();
    if stored.is_some_and(|key| app.not_fitted_key_matches(key, path.as_deref())) {
        return;
    }
    let key = path
        .as_deref()
        .and_then(|path| app.not_fitted_key_for(path));
    let not_fitted = app.not_fitted_of(&key);
    store_not_fitted(app.interaction_state.active_canvas_mut(), key, not_fitted);
}

fn refresh_window_not_fitted(app: &mut Signex) {
    let mut paths: Vec<(Option<iced::window::Id>, std::path::PathBuf)> = app
        .ui_state
        .windows
        .iter()
        .filter_map(|(id, kind)| match kind {
            crate::app::state::WindowKind::UndockedTab { path, .. } => {
                Some((Some(*id), path.clone()))
            }
            _ => None,
        })
        .collect();
    let panes = &app.interaction_state.tile_panes.schematic;
    paths.extend(panes.keys().map(|path| (None, path.clone())));
    for (window, path) in paths {
        let is_current = |canvas: &CanvasSlot| {
            (canvas.not_fitted_key.as_ref())
                .is_some_and(|key| app.not_fitted_key_matches(key, Some(&path)))
        };
        // Every pane on the sheet has its own canvas (#3251).
        let up_to_date = match window {
            Some(id) => app
                .interaction_state
                .canvases
                .get(&id)
                .is_some_and(is_current),
            None => (app.interaction_state.tile_panes.schematic.all(&path)).all(is_current),
        };
        if up_to_date {
            continue;
        }
        let key = app.not_fitted_key_for(&path);
        let not_fitted = app.not_fitted_of(&key);
        match window {
            Some(id) => {
                if let Some(canvas) = app.interaction_state.canvases.get_mut(&id) {
                    store_not_fitted(canvas, key, not_fitted);
                }
            }
            None => {
                let panes = &mut app.interaction_state.tile_panes.schematic;
                for canvas in panes.all_mut(&path) {
                    store_not_fitted(canvas, key.clone(), not_fitted.clone());
                }
            }
        }
    }
}

fn not_fitted_of(app: &Signex, key: &NotFittedKey) -> HashSet<uuid::Uuid> {
    match key {
        Some((sheet, sheets, _, _)) => app.not_fitted_across(&sheet.0, sheets),
        None => HashSet::new(),
    }
}

fn not_fitted_across(app: &Signex, path: &Path, sheets: &[FitSheetKey]) -> HashSet<uuid::Uuid> {
    let Some(engine) = app.document_state.engines.get(path) else {
        return HashSet::new();
    };
    let symbols = app.walk_sheet_symbols(path);
    let fits = app.placed_fits_across(path, sheets);
    let shown = app.compiled_shown_placements(path, &symbols);
    fits.not_fitted_in_every(engine.document(), &shown)
}

fn placed_fits_across(
    app: &Signex,
    path: &Path,
    sheets: &[FitSheetKey],
) -> signex_output::PlacedFits {
    let project = app.document_state.document_project(path);
    let sheets_only = VariantSettings::default();
    let settings = project.map_or(&sheets_only, |p| &p.data.variant_settings);
    let variant = project.map(|p| p.data.active_variant_name());
    let naming = project
        .map(|p| p.data.schematic_design.channel_naming.clone())
        .unwrap_or_default();
    let symbols = app.walk_sheet_symbols(path);
    let mut copies: Vec<(Cow<'_, SchematicSheet>, InstancePath)> = Vec::new();
    for (sheet_path, _, placements) in sheets {
        let Some(sheet) = app.document_state.engines.get(sheet_path) else {
            continue;
        };
        for placement in placements {
            let placed = symbols.iter().map(|(uuid, name)| (*uuid, name.as_str()));
            let channels = ChannelDesignators::of_placements(placement, placed, &naming);
            let copy = if channels.has_channels() {
                // Only the symbols decide a fit; the rest is not copied.
                let mut stamped = SchematicSheet {
                    symbols: sheet.document().symbols.clone(),
                    ..SchematicSheet::default()
                };
                channels.stamp(&mut stamped, placement);
                Cow::Owned(stamped)
            } else {
                Cow::Borrowed(sheet.document())
            };
            copies.push((copy, placement.clone()));
        }
    }
    let placed: Vec<(&SchematicSheet, InstancePath)> = copies
        .iter()
        .map(|(sheet, placement)| (&**sheet, placement.clone()))
        .collect();
    signex_output::PlacedFits::of(&placed, variant, settings)
}

fn walk_sheet_symbols(app: &Signex, path: &Path) -> Vec<(uuid::Uuid, String)> {
    app.hierarchy_describing(path)
        .map(|(hierarchy, _)| {
            hierarchy
                .sheet_symbols()
                .into_iter()
                .map(|(uuid, name)| (uuid, name.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn compiled_shown_placements(
    app: &Signex,
    path: &Path,
    symbols: &[(uuid::Uuid, String)],
) -> Vec<InstancePath> {
    let shown = app.shown_placement(path).unwrap_or_else(InstancePath::root);
    let placed = symbols.iter().map(|(uuid, name)| (*uuid, name.as_str()));
    ChannelDesignators::compiled_paths(&shown, placed)
}

fn fit_sheets(app: &Signex, path: &Path) -> Vec<FitSheetKey> {
    let engine_key = |at: &Path| {
        app.document_state
            .engines
            .get(at)
            .map(|engine| (engine.instance_id(), engine.revision()))
    };
    let symbols = app.walk_sheet_symbols(path);
    let mut out: Vec<FitSheetKey> = Vec::new();
    if let Some((hierarchy, _)) = app.hierarchy_describing(path) {
        for open in app.document_state.engines.keys() {
            let placements: Vec<InstancePath> = hierarchy
                .placements_of(open)
                .iter()
                .flat_map(|logical| {
                    let placed = symbols.iter().map(|(uuid, name)| (*uuid, name.as_str()));
                    ChannelDesignators::compiled_paths(logical, placed)
                })
                .collect();
            if !placements.is_empty() {
                out.push((open.clone(), engine_key(open.as_path()), placements));
            }
        }
    }
    if !out.iter().any(|(at, ..)| at == path) {
        let shown = app.compiled_shown_placements(path, &symbols);
        out.push((path.to_path_buf(), engine_key(path), shown));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn not_fitted_key_for(app: &Signex, path: &Path) -> NotFittedKey {
    if !app.document_state.settings.cross_out_not_fitted {
        return None;
    }
    let project = app.document_state.document_project(path);
    let variant = project.map_or(signex_types::project::BASE_VARIANT, |p| {
        p.data.active_variant_name()
    });
    let settings = project
        .map(|p| p.data.variant_settings.clone())
        .unwrap_or_default();
    Some((
        app.designators_key_for(path),
        app.fit_sheets(path),
        variant.to_string(),
        settings,
    ))
}

fn not_fitted_key_matches(app: &Signex, stored: &NotFittedKey, path: Option<&Path>) -> bool {
    let Some((sheet, sheets, variant, settings)) = stored else {
        return !app.document_state.settings.cross_out_not_fitted;
    };
    let Some(path) = path else {
        return false;
    };
    if !app.document_state.settings.cross_out_not_fitted
        || app.designators_key_for(path) != *sheet
        || app.fit_sheets(path) != *sheets
    {
        return false;
    }
    let project = app.document_state.document_project(path);
    let now_variant = project.map_or(signex_types::project::BASE_VARIANT, |p| {
        p.data.active_variant_name()
    });
    let sheets_only = VariantSettings::default();
    let now_settings = project.map_or(&sheets_only, |p| &p.data.variant_settings);
    variant.as_str() == now_variant && now_settings == settings
}

/// Record `key` on `canvas` and redraw it when its not-fitted parts or the
/// project's not-fitted style (#3393, in the key's variant settings)
/// changed.
fn store_not_fitted(canvas: &mut CanvasSlot, key: NotFittedKey, not_fitted: HashSet<uuid::Uuid>) {
    let style = key
        .as_ref()
        .map(|(.., settings)| settings.not_fitted_style())
        .unwrap_or_default();
    canvas.not_fitted_key = Some(key);
    if canvas.not_fitted != not_fitted || canvas.not_fitted_style != style {
        canvas.not_fitted = not_fitted;
        canvas.not_fitted_style = style;
        canvas.clear_content_cache();
    }
}
