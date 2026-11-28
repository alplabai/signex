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
    /// The canvas of the first pane that draws `path`.
    pub fn get(&self, path: &Path) -> Option<&T> {
        self.entries
            .iter()
            .find(|e| e.path == path)
            .map(|e| &e.canvas)
    }

    /// The canvas of the first pane that draws `path`. A document change
    /// goes through [`Self::all_mut`] instead.
    pub fn get_mut(&mut self, path: &Path) -> Option<&mut T> {
        self.entries
            .iter_mut()
            .find(|e| e.path == path)
            .map(|e| &mut e.canvas)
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

impl<'p, T> std::ops::Index<&'p Path> for PaneCanvases<T> {
    type Output = T;

    fn index(&self, path: &'p Path) -> &T {
        self.get(path)
            .unwrap_or_else(|| panic!("no pane canvas draws {}", path.display()))
    }
}

impl<'p, T> std::ops::Index<&'p PathBuf> for PaneCanvases<T> {
    type Output = T;

    fn index(&self, path: &'p PathBuf) -> &T {
        &self[path.as_path()]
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
        assert_eq!(canvases[&path], 11);
        canvases.retain(|_, pane| pane == Some(PaneId(2)));
        assert_eq!(canvases[&path], 13);
    }
}
