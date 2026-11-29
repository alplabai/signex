//! Keyboard navigation of the table (mockup row 52): Up and Down move the
//! highlight over group lines and part rows, Right opens a group (or steps
//! into it), Left closes it (or steps out to its group). Pure: it reads the
//! lines the cache built and says where the highlight goes; the dispatcher
//! selects the part and scrolls.

use signex_library::components_view::GroupPath;

use super::body::{FIRST_VIEWPORT, line_height};
use super::cache::TableLine;
use super::state::ComponentsTable;
use crate::library::state::ComponentsPanelRowKey;

/// An arrow key the table takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKey {
    Up,
    Down,
    Left,
    Right,
}

/// Where a navigation key leaves the highlight.
#[derive(Debug, Clone, PartialEq)]
pub enum NavOutcome {
    Stay,
    HighlightGroup(GroupPath),
    SelectPart(ComponentsPanelRowKey),
    /// Open or close this group; the highlight rests on it.
    ToggleGroup(GroupPath),
}

fn depth_of(line: &TableLine) -> usize {
    match line {
        TableLine::Group { depth, .. } | TableLine::Row { depth, .. } => *depth,
    }
}

impl ComponentsTable {
    /// The index of the highlighted line: the cursor group, else the
    /// selected part's row.
    pub fn highlighted_line(&self, selected: Option<&ComponentsPanelRowKey>) -> Option<usize> {
        let lines = &self.cache.lines;
        if let Some(cursor) = &self.cursor
            && let Some(at) = lines
                .iter()
                .position(|l| matches!(l, TableLine::Group { path, .. } if path == cursor))
        {
            return Some(at);
        }
        let key = selected?;
        lines.iter().position(|l| match l {
            TableLine::Row { row, .. } => self.cache.base.get(*row).is_some_and(|r| r.key == *key),
            TableLine::Group { .. } => false,
        })
    }

    /// What the line at `at` is as a highlight target.
    fn outcome_at(&self, at: usize) -> NavOutcome {
        match self.cache.lines.get(at) {
            Some(TableLine::Group { path, .. }) => NavOutcome::HighlightGroup(path.clone()),
            Some(TableLine::Row { row, .. }) => self
                .cache
                .base
                .get(*row)
                .map_or(NavOutcome::Stay, |r| NavOutcome::SelectPart(r.key.clone())),
            None => NavOutcome::Stay,
        }
    }

    /// The outcome of `key` with `selected` the panel's selected part.
    pub fn navigate(&self, selected: Option<&ComponentsPanelRowKey>, key: NavKey) -> NavOutcome {
        let lines = &self.cache.lines;
        if lines.is_empty() {
            return NavOutcome::Stay;
        }
        let current = self.highlighted_line(selected);
        let last = lines.len() - 1;
        let go = |to: usize| {
            if Some(to) == current {
                NavOutcome::Stay
            } else {
                self.outcome_at(to)
            }
        };
        let Some(here) = current else {
            return match key {
                NavKey::Down | NavKey::Up => go(0),
                NavKey::Left | NavKey::Right => NavOutcome::Stay,
            };
        };
        match (key, &lines[here]) {
            (NavKey::Down, _) => go((here + 1).min(last)),
            (NavKey::Up, _) => go(here.saturating_sub(1)),
            (
                NavKey::Right,
                TableLine::Group {
                    path, open: false, ..
                },
            ) => NavOutcome::ToggleGroup(path.clone()),
            (NavKey::Right, TableLine::Group { open: true, .. }) => go((here + 1).min(last)),
            (NavKey::Right, TableLine::Row { .. }) => NavOutcome::Stay,
            (
                NavKey::Left,
                TableLine::Group {
                    path, open: true, ..
                },
            ) => NavOutcome::ToggleGroup(path.clone()),
            (NavKey::Left, line) => {
                let depth = depth_of(line);
                (0..here)
                    .rev()
                    .find(|&j| matches!(&lines[j], TableLine::Group { depth: d, .. } if *d < depth))
                    .map_or(NavOutcome::Stay, go)
            }
        }
    }
}

/// The body's new vertical offset that brings line `at` into view, or
/// `None` when it already is.
pub(crate) fn scroll_to_show(
    at: usize,
    scroll_y: f32,
    viewport_h: f32,
    previews: bool,
) -> Option<f32> {
    let height = line_height(previews);
    let viewport_h = if viewport_h > 0.0 {
        viewport_h
    } else {
        FIRST_VIEWPORT
    };
    let top = at as f32 * height;
    let bottom = top + height;
    if top < scroll_y {
        Some(top)
    } else if bottom > scroll_y + viewport_h {
        Some(bottom - viewport_h)
    } else {
        None
    }
}
