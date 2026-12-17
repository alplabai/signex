//! The Favorites panel and the star on a Components panel row (#3504):
//! applies a message and merges each star or unstar into the saved list
//! off the UI thread (#3549). Starring is a user preference, not an edit of
//! a document, so it is not an undo step (Caner, 2026-12-03).

use super::*;

use crate::fonts::{FavoriteComponent, FavoriteEdit};
use crate::library::messages::FavoritesMsg;
use crate::library::state::ComponentsPanelRowKey;

impl Signex {
    pub(super) fn handle_favorites(&mut self, msg: FavoritesMsg) -> Task<Message> {
        let favorites = &mut self.library.components_panel.favorites;
        match msg {
            FavoritesMsg::StarToggled(key) => {
                if favorites.remove(&key) {
                    return self.save_favorite_edit(FavoriteEdit::Unstarred(key));
                }
                // Only a row a loaded library lists can be starred.
                let Some(favorite) = self.favorite_of_listed_row(key) else {
                    return Task::none();
                };
                self.library
                    .components_panel
                    .favorites
                    .toggle(favorite.clone());
                self.save_favorite_edit(FavoriteEdit::Starred(favorite))
            }
            FavoritesMsg::RemoveClicked(key) => {
                if favorites.remove(&key) {
                    self.save_favorite_edit(FavoriteEdit::Unstarred(key))
                } else {
                    Task::none()
                }
            }
            FavoritesMsg::QueryChanged(query) => {
                favorites.query = query;
                Task::none()
            }
            FavoritesMsg::GroupToggled => {
                favorites.folded = !favorites.folded;
                Task::none()
            }
            FavoritesMsg::RowEntered(key) => {
                favorites.hovered = Some(key);
                Task::none()
            }
            FavoritesMsg::RowExited(key) => {
                if favorites.hovered.as_ref() == Some(&key) {
                    favorites.hovered = None;
                }
                Task::none()
            }
        }
    }

    /// The favorite for `key` with its part number and library name now,
    /// while a loaded library lists the row.
    fn favorite_of_listed_row(&self, key: ComponentsPanelRowKey) -> Option<FavoriteComponent> {
        let library = self.library.library_at(&key.library_path)?;
        let row = library
            .tables
            .get(&key.table)?
            .iter()
            .find(|row| row.row_id == key.row_id.0)?;
        Some(FavoriteComponent {
            part: row.internal_pn.as_str().to_owned(),
            library: library.display_name.clone(),
            key,
        })
    }

    /// Merge one star or unstar into the app's store off the UI thread, so
    /// the stars another running Signex saved stay (#3549).
    fn save_favorite_edit(&self, edit: FavoriteEdit) -> Task<Message> {
        let store = self.library.components_panel.favorites.store.clone();
        crate::fonts::save_favorite_edit(store, edit)
    }
}

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod tests;
