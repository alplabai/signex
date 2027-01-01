//! The ERC findings in each view that shows them (#4198): a canvas is filled
//! from the sheet it draws, the main window's from its tab and an undocked
//! window's from its own; the Harness panel follows the main window's sheet.
//! See docs/architecture/erc-results.md.

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::app::state::WindowKind;

impl Signex {
    /// After the findings changed (a kept run, a live check, a Clear, a
    /// project close): every canvas's markers from the sheet it draws, and
    /// the Harness panel in the main slot. Runs in the main context only,
    /// never inside a `run_in_window` swap.
    pub(crate) fn refresh_erc_views(&mut self) {
        refresh_erc_views(self)
    }

    /// The markers of the findings shown on the sheet at `path`
    /// ([`Self::erc_findings_shown_on`]) that sit in that sheet's own space.
    pub(crate) fn erc_markers_on(&self, path: &Path) -> Vec<crate::canvas::ErcMarker> {
        erc_markers_on(self, path)
    }
}

fn refresh_erc_views(app: &mut Signex) {
    // The main slot draws the sheet in view: the main window's, or inside a
    // window's swap that window's.
    let in_slot = app.sheet_in_view().map(Path::to_path_buf);
    app.refresh_active_erc_from_cache(in_slot.as_ref());
    let windows: Vec<(iced::window::Id, PathBuf)> = (app.ui_state.windows.iter())
        .filter_map(|(id, kind)| match kind {
            WindowKind::UndockedTab { path, .. } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    for (window, path) in windows {
        let markers = app.erc_markers_on(&path);
        if let Some(canvas) = app.interaction_state.canvases.get_mut(&window) {
            canvas.erc_markers = markers;
            canvas.clear_overlay_cache();
        }
    }
    app.refresh_harness_panel();
}

fn erc_markers_on(app: &Signex, path: &Path) -> Vec<crate::canvas::ErcMarker> {
    // Only a point in THIS sheet's own coordinates may be drawn here; a
    // child-space or unplaced one would land on empty canvas (#956).
    // A net-level finding is drawn at its net's representative pin with the
    // distinct net marker; a No-ERC directive never reaches it.
    (app.erc_findings_shown_on(path).into_iter())
        .filter(|v| {
            matches!(
                v.location_space,
                signex_erc::LocationSpace::ThisSheet | signex_erc::LocationSpace::Net
            )
        })
        .map(|v| crate::canvas::ErcMarker {
            x: v.location.x,
            y: v.location.y,
            net_level: v.location_space == signex_erc::LocationSpace::Net,
            severity: match v.severity {
                signex_erc::Severity::Error => crate::canvas::ErcMarkerSeverity::Error,
                signex_erc::Severity::Warning => crate::canvas::ErcMarkerSeverity::Warning,
                _ => crate::canvas::ErcMarkerSeverity::Info,
            },
            caption: app.erc_marker_caption(v),
            harness_entry: Signex::erc_marker_harness_entry(v),
            sheet_entry: Signex::erc_marker_sheet_entry(v),
        })
        .collect()
}
