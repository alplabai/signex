//! The canvases of the main window's unfocused document panes (#2249), one
//! per pane: two or three views of one document each keep their own pan and
//! zoom (#3251). A change to a document reaches every canvas that draws it
//! ([`PaneCanvases::all_mut`]).

use std::path::{Path, PathBuf};

use crate::document_panes::PaneId;

/// One canvas per unfocused pane, by the document it draws and the split's
/// id of the pane. Under plain tiling a document shows once and the id is
/// `None`.
pub struct PaneCanvases<T> {
    entries: Vec<PaneCanvas<T>>,
}

struct PaneCanvas<T> {
    path: PathBuf,
    pane: Option<PaneId>,
    canvas: T,
}

impl<T> Default for PaneCanvases<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T> PaneCanvases<T> {
    /// Whether no pane holds a canvas.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The one canvas that draws `path`; panics unless exactly one does.
    /// Tests only: app code names the pane ([`Self::of`]) or reaches every
    /// view of the document ([`Self::all`]).
    #[cfg(test)]
    pub fn only(&self, path: &Path) -> &T {
        let index = self.only_index(path);
        &self.entries[index].canvas
    }

    /// The one canvas that draws `path`, to change; as [`Self::only`].
    #[cfg(test)]
    pub fn only_mut(&mut self, path: &Path) -> &mut T {
        let index = self.only_index(path);
        &mut self.entries[index].canvas
    }

    #[cfg(test)]
    fn only_index(&self, path: &Path) -> usize {
        let mut found = (0..self.entries.len()).filter(|&n| self.entries[n].path == path);
        let index = found
            .next()
            .unwrap_or_else(|| panic!("no pane canvas draws {}", path.display()));
        assert!(found.next().is_none(), "two panes draw {}", path.display());
        index
    }

    /// The canvas of pane `pane` drawing `path`.
    pub fn of(&self, path: &Path, pane: Option<PaneId>) -> Option<&T> {
        self.entries
            .iter()
            .find(|e| e.path == path && e.pane == pane)
            .map(|e| &e.canvas)
    }

    /// The canvas of pane `pane` drawing `path`.
    pub fn of_mut(&mut self, path: &Path, pane: Option<PaneId>) -> Option<&mut T> {
        self.entries
            .iter_mut()
            .find(|e| e.path == path && e.pane == pane)
            .map(|e| &mut e.canvas)
    }

    pub fn contains_key(&self, path: &Path) -> bool {
        self.entries.iter().any(|e| e.path == path)
    }

    pub fn contains(&self, path: &Path, pane: Option<PaneId>) -> bool {
        self.of(path, pane).is_some()
    }

    /// Every canvas that draws `path`.
    pub fn all<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = &'a T> + 'a {
        self.entries
            .iter()
            .filter(move |e| e.path == path)
            .map(|e| &e.canvas)
    }

    /// Every canvas that draws `path`.
    pub fn all_mut<'a>(&'a mut self, path: &'a Path) -> impl Iterator<Item = &'a mut T> + 'a {
        self.entries
            .iter_mut()
            .filter(move |e| e.path == path)
            .map(|e| &mut e.canvas)
    }

    /// The documents drawn, each once.
    pub fn keys(&self) -> impl Iterator<Item = &PathBuf> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(n, e)| !self.entries[..*n].iter().any(|o| o.path == e.path))
            .map(|(_, e)| &e.path)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.entries.iter_mut().map(|e| &mut e.canvas)
    }

    /// A split gave way to plain tiling, or plain tiling to a split: hand a
    /// document's lone canvas to the one pane of `shown` that draws it, so
    /// the view keeps its pan and zoom across the change of pane ids. Within
    /// one split the ids hold, and the focus hand-over owns the views.
    pub fn follow_tiling_change(&mut self, shown: &[(PathBuf, Option<PaneId>)]) {
        for (path, pane) in shown {
            if shown.iter().filter(|(p, _)| p == path).count() != 1 {
                continue;
            }
            let mut held = self.entries.iter_mut().filter(|e| &e.path == path);
            let (Some(entry), None) = (held.next(), held.next()) else {
                continue;
            };
            if entry.pane.is_some() != pane.is_some() {
                entry.pane = *pane;
            }
        }
    }

    /// Keep the canvases whose document and pane `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(&Path, Option<PaneId>) -> bool) {
        self.entries.retain(|e| keep(&e.path, e.pane));
    }

    /// The canvas of `path` shown once, under plain tiling.
    pub fn insert(&mut self, path: PathBuf, canvas: T) {
        self.insert_for(path, None, canvas);
    }

    /// The canvas of pane `pane` drawing `path`, replacing the one it had.
    pub fn insert_for(&mut self, path: PathBuf, pane: Option<PaneId>, canvas: T) {
        match self.of_mut(&path, pane) {
            Some(slot) => *slot = canvas,
            None => self.entries.push(PaneCanvas { path, pane, canvas }),
        }
    }
}

/// The first canvas that draws `path`, as the map this type replaced read
/// it; panics when none does. Under plain tiling a document has one. Test
/// builds only, like [`PaneCanvases::only`]: app code names the pane.
#[cfg(any(test, feature = "__internal_tests"))]
impl<T> std::ops::Index<&Path> for PaneCanvases<T> {
    type Output = T;

    fn index(&self, path: &Path) -> &T {
        self.entries
            .iter()
            .find(|entry| entry.path == path)
            .map(|entry| &entry.canvas)
            .unwrap_or_else(|| panic!("no pane canvas draws {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three views of one document: each pane keeps its own canvas, and a
    /// document change reaches all of them.
    #[test]
    fn each_pane_of_one_document_keeps_its_own_canvas() {
        let path = PathBuf::from("/w/a.snxsch");
        let mut canvases = PaneCanvases::default();
        canvases.insert_for(path.clone(), Some(PaneId(1)), 1);
        canvases.insert_for(path.clone(), Some(PaneId(2)), 2);
        canvases.insert_for(path.clone(), Some(PaneId(2)), 3);
        assert_eq!(canvases.of(&path, Some(PaneId(1))), Some(&1));
        assert_eq!(canvases.of(&path, Some(PaneId(2))), Some(&3), "replaced");
        assert_eq!(canvases.keys().count(), 1, "one document");
        for canvas in canvases.all_mut(&path) {
            *canvas += 10;
        }
        assert_eq!(canvases.of(&path, Some(PaneId(1))), Some(&11));
        assert_eq!(canvases.of(&path, Some(PaneId(2))), Some(&13));
        canvases.retain(|_, pane| pane == Some(PaneId(2)));
        assert_eq!(canvases.of(&path, Some(PaneId(1))), None);
        assert_eq!(*canvases.only(&path), 13);
    }

    /// A split giving way to plain tiling and back: a document shown once
    /// keeps its canvas across the change of pane ids, while a document two
    /// panes draw is not guessed at (#3251).
    #[test]
    fn a_lone_canvas_follows_its_document_across_a_tiling_change() {
        let (a, b) = (PathBuf::from("/w/a.snxsch"), PathBuf::from("/w/b.snxsch"));
        let mut canvases = PaneCanvases::default();
        canvases.insert_for(a.clone(), Some(PaneId(1)), 1);
        canvases.follow_tiling_change(&[(a.clone(), None)]);
        assert_eq!(canvases.of(&a, None), Some(&1), "to plain tiling");
        canvases.follow_tiling_change(&[(a.clone(), Some(PaneId(4)))]);
        assert_eq!(canvases.of(&a, Some(PaneId(4))), Some(&1), "to a split");
        canvases.follow_tiling_change(&[(a.clone(), Some(PaneId(5)))]);
        assert_eq!(canvases.of(&a, Some(PaneId(4))), Some(&1), "same split");

        canvases.insert_for(b.clone(), Some(PaneId(1)), 2);
        canvases.insert_for(b.clone(), Some(PaneId(2)), 3);
        canvases.follow_tiling_change(&[(b.clone(), None)]);
        assert_eq!(canvases.of(&b, None), None, "two views, no guess");
    }

    /// No lookup by document alone picks one of several views: `only` refuses
    /// when two panes draw the document (#3251).
    #[test]
    #[should_panic(expected = "two panes draw")]
    fn only_refuses_a_document_two_panes_draw() {
        let path = PathBuf::from("/w/a.snxsch");
        let mut canvases = PaneCanvases::default();
        canvases.insert_for(path.clone(), Some(PaneId(1)), 1);
        canvases.insert_for(path.clone(), Some(PaneId(2)), 2);
        let _ = canvases.only(&path);
    }
}
