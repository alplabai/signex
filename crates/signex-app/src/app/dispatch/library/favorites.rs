//! The Favorites panel and the star on a Components panel row (#3504):
//! applies a message and writes a changed list off the UI thread through
//! the ordered prefs write. Starring is a user preference, not an edit of
//! a document, so it is not an undo step (Caner, 2026-12-03).

use super::*;

use crate::fonts::FavoriteComponent;
use crate::library::messages::FavoritesMsg;
use crate::library::state::ComponentsPanelRowKey;

impl Signex {
    pub(super) fn handle_favorites(&mut self, msg: FavoritesMsg) -> Task<Message> {
        let favorites = &mut self.library.components_panel.favorites;
        match msg {
            FavoritesMsg::StarToggled(key) => {
                if favorites.remove(&key) {
                    return self.save_favorites();
                }
                // Only a row a loaded library lists can be starred.
                let Some(favorite) = self.favorite_of_listed_row(key) else {
                    return Task::none();
                };
                self.library.components_panel.favorites.toggle(favorite);
                self.save_favorites()
            }
            FavoritesMsg::RemoveClicked(key) => {
                if favorites.remove(&key) {
                    self.save_favorites()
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

    /// Write the list to the app's store off the UI thread.
    fn save_favorites(&self) -> Task<Message> {
        let favorites = &self.library.components_panel.favorites;
        crate::fonts::save_favorites(favorites.store.clone(), favorites.list.clone())
    }
}

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod tests;
