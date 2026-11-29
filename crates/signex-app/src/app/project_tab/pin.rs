//! Pinning a project's Project tab (mockup row 5): a pinned tab stays first
//! on the document tab strip, before every unpinned tab. The pin is a field
//! of the project's [`ProjectTabState`], so it outlives a closed tab and a
//! reopened tab comes back first.

use std::collections::HashMap;

use super::ProjectTabState;
use crate::app::{ProjectId, Signex, TabInfo};

/// Whether `tab` is a pinned Project tab, read from `project_tabs`.
pub(crate) fn is_pinned_in(
    project_tabs: &HashMap<ProjectId, ProjectTabState>,
    tab: &TabInfo,
) -> bool {
    tab.kind
        .as_project()
        .and_then(|id| project_tabs.get(&id))
        .is_some_and(|state| state.pinned)
}

/// Move the tabs `is_pinned` picks to the front, each group keeping its
/// order, and return where the tab at `active` went. Tabs already in that
/// order are left alone.
pub(crate) fn keep_pinned_first(
    tabs: &mut Vec<TabInfo>,
    active: usize,
    is_pinned: impl Fn(&TabInfo) -> bool,
) -> usize {
    let pinned: Vec<bool> = tabs.iter().map(&is_pinned).collect();
    if pinned.windows(2).all(|pair| pair[0] || !pair[1]) {
        return active;
    }
    let order: Vec<usize> = (0..tabs.len())
        .filter(|&i| pinned[i])
        .chain((0..tabs.len()).filter(|&i| !pinned[i]))
        .collect();
    let new_active = order.iter().position(|&i| i == active).unwrap_or(active);
    let mut old: Vec<Option<TabInfo>> = std::mem::take(tabs).into_iter().map(Some).collect();
    *tabs = order.iter().filter_map(|&i| old[i].take()).collect();
    new_active
}

impl Signex {
    /// Whether `tab` is a pinned Project tab.
    pub(crate) fn is_pinned_tab(&self, tab: &TabInfo) -> bool {
        is_pinned_in(&self.document_view.project_tabs, tab)
    }

    /// Put the pinned Project tabs first on the strip; the active tab stays
    /// the same document.
    pub(crate) fn keep_pinned_tabs_first(&mut self) {
        let project_tabs = &self.document_view.project_tabs;
        let is_pinned = |tab: &TabInfo| is_pinned_in(project_tabs, tab);
        let tabs = &mut self.document_state.tabs;
        let active = keep_pinned_first(tabs, self.document_state.active_tab, is_pinned);
        self.document_state.active_tab = active;
    }

    /// Pin Tab / Unpin Tab on the tab at `idx`. Only a Project tab pins;
    /// any other tab is left as it is. A pinned tab moves first; an unpinned
    /// one stays where it is.
    pub(crate) fn toggle_tab_pin(&mut self, idx: usize) {
        let Some(id) = self
            .document_state
            .tabs
            .get(idx)
            .and_then(|tab| tab.kind.as_project())
        else {
            return;
        };
        let state = self.document_view.project_tabs.entry(id).or_default();
        state.pinned = !state.pinned;
        self.keep_pinned_tabs_first();
    }
}
