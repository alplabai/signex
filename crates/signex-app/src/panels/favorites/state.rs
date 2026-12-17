//! The Favorites panel's model (#3504): the starred components in the order
//! they were starred, the search, the hovered row and whether the group is
//! folded. The list is a user preference: starring is saved to `prefs.json`
//! and is not an undo step.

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
}

impl Favorites {
    /// The model an app boots with: the saved list, the boot store.
    pub fn from_saved(list: Vec<FavoriteComponent>) -> Self {
        Self {
            list,
            ..Self::default()
        }
    }

    /// Whether `key`'s row is starred, under any spelling of its library's
    /// path (#3549).
    pub fn is_starred(&self, key: &ComponentsPanelRowKey) -> bool {
        self.list.iter().any(|f| is_same_row(&f.key, key))
    }

    /// Star `favorite`, or unstar it when its row is starred already.
    pub fn toggle(&mut self, favorite: FavoriteComponent) {
        if !self.remove(&favorite.key) {
            self.list.push(favorite);
        }
    }

    /// Unstar `key`; whether it was starred.
    pub fn remove(&mut self, key: &ComponentsPanelRowKey) -> bool {
        let before = self.list.len();
        self.list.retain(|f| !is_same_row(&f.key, key));
        if self.hovered.as_ref().is_some_and(|h| is_same_row(h, key)) {
            self.hovered = None;
        }
        self.list.len() != before
    }
}
