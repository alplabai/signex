//! The net highlight a canvas draws: what stays bright while everything else
//! dims (#1271), and the part a cross-probe from the notebook keeps bright
//! (#3092). The Model owns both; each slot holds the part for the sheet it
//! shows.

use std::collections::HashSet;
use std::sync::Arc;

use super::CanvasSlot;
use crate::schematic_runtime::FocusSet;

impl CanvasSlot {
    /// Set what stays bright on this canvas' sheet; `None` for no highlight.
    /// Drops the drawn content only when it changed.
    pub fn set_net_highlight(&mut self, bright: Option<Arc<HashSet<uuid::Uuid>>>) {
        let same = match (&self.net_highlight, &bright) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        };
        if same {
            return;
        }
        self.net_highlight = bright;
        self.clear_content_cache();
    }

    /// The elements the net highlight keeps bright, when one is active.
    #[must_use]
    pub fn net_highlight(&self) -> Option<&HashSet<uuid::Uuid>> {
        self.net_highlight.as_deref()
    }

    /// Set what a cross-probe from the notebook keeps bright while the rest
    /// of the sheet dims by `dim_percent`, the PCB "dim others" amount
    /// (#3092, #3217); `None` for none. Drops the drawn content only when
    /// the set or, while one is set, the amount changed.
    pub fn set_probe_focus(&mut self, bright: Option<Arc<HashSet<uuid::Uuid>>>, dim_percent: u8) {
        let dim_percent = dim_percent.min(100);
        let same_dim = bright.is_none() || self.probe_dim_percent == dim_percent;
        self.probe_dim_percent = dim_percent;
        if same_dim && same_bright(self.probe_focus.as_ref(), bright.as_ref()) {
            return;
        }
        self.probe_focus = bright;
        self.clear_content_cache();
    }

    /// The elements a cross-probe from the notebook keeps bright.
    #[must_use]
    pub fn probe_focus(&self) -> Option<&HashSet<uuid::Uuid>> {
        self.probe_focus.as_deref()
    }

    /// How much a cross-probe from the notebook dims the rest, percent.
    #[must_use]
    pub fn probe_dim_percent(&self) -> u8 {
        self.probe_dim_percent
    }

    /// What the canvas keeps bright: the selection under AutoFocus, the net
    /// highlight and a cross-probe, the rest at the fixed focus dim; while
    /// a cross-probe dims, the rest is at its amount instead (#3217).
    pub(crate) fn focus_set(&self, auto_focus: bool) -> Option<FocusSet> {
        let mut set = auto_focus.then(|| self.selected.iter().map(|item| item.uuid).collect());
        if let Some(bright) = self.net_highlight() {
            set.get_or_insert_with(HashSet::new)
                .extend(bright.iter().copied());
        }
        let probe = self.probe_focus();
        if let Some(bright) = probe {
            set.get_or_insert_with(HashSet::new)
                .extend(bright.iter().copied());
        }
        let focus = FocusSet::new(set?);
        Some(match probe {
            Some(_) => focus.dimmed_by_percent(self.probe_dim_percent),
            None => focus,
        })
    }
}

/// Whether two bright sets are the same.
fn same_bright(a: Option<&Arc<HashSet<uuid::Uuid>>>, b: Option<&Arc<HashSet<uuid::Uuid>>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        _ => false,
    }
}
