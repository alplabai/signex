//! The Favorites panel's model (#3504): the starred components in the order
//! they were starred, the search, the hovered row and whether the group is
//! folded. The list is a user preference: starring is saved to `prefs.json`
//! and is not an undo step.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::app::CaseFold;
use crate::fonts::{FavoriteComponent, FavoritesStore, is_same_row};
use crate::library::state::ComponentsPanelRowKey;

#[derive(Debug, Clone, Default)]
pub struct Favorites {
    /// The starred components, oldest first.
    pub list: Vec<FavoriteComponent>,
    /// The search under the panel title.
    pub query: String,
    /// The row under the pointer: it shows Place.
    pub hovered: Option<ComponentsPanelRowKey>,
    /// The Components group is folded.
    pub folded: bool,
    /// Where starring is saved.
    pub store: FavoritesStore,
    /// The identity rule (`Signex::identity_fold_for`) of each open
    /// library's path, for the views; set by `Signex::note_favorite_folds`.
    pub library_folds: HashMap<PathBuf, CaseFold>,
}

impl Favorites {
    /// The model an app boots with: the saved list, the boot store.
    pub fn from_saved(list: Vec<FavoriteComponent>) -> Self {
        Self {
            list,
            ..Self::default()
        }
    }

    /// The identity rule of the open library at `library`; the undecided
    /// answer while none is noted.
    pub fn fold_of(&self, library: &Path) -> CaseFold {
        (self.library_folds.get(library).copied())
            .unwrap_or_else(crate::app::undecided_identity_fold)
    }

    /// Whether `key`'s row is starred, under any spelling of its library's
    /// path its volume's identity rule makes the same file (#3549).
    pub fn is_starred(&self, key: &ComponentsPanelRowKey) -> bool {
        let fold = self.fold_of(&key.library_path);
        self.list.iter().any(|f| is_same_row(&f.key, key, fold))
    }

    /// Star `favorite`, or unstar it when its row is starred already;
    /// `fold` is the identity rule of its library's path.
    pub fn toggle(&mut self, favorite: FavoriteComponent, fold: CaseFold) {
        if !self.remove(&favorite.key, fold) {
            self.list.push(favorite);
        }
    }

    /// Unstar `key`, its library's path matched under `fold`; whether it
    /// was starred.
    pub fn remove(&mut self, key: &ComponentsPanelRowKey, fold: CaseFold) -> bool {
        let before = self.list.len();
        self.list.retain(|f| !is_same_row(&f.key, key, fold));
        if (self.hovered.as_ref()).is_some_and(|h| is_same_row(h, key, fold)) {
            self.hovered = None;
        }
        self.list.len() != before
    }
}
