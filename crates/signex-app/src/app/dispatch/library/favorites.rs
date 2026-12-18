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
        handle_favorites(self, msg)
    }

    /// Note the identity rule (`identity_fold_for`) of every open library's
    /// path for the Favorites views, which cannot ask it (#3549).
    pub(crate) fn note_favorite_folds(&mut self) {
        note_favorite_folds(self)
    }

    /// The favorite for `key` with its part number and library name now,
    /// while a loaded library lists the row.
    fn favorite_of_listed_row(&self, key: ComponentsPanelRowKey) -> Option<FavoriteComponent> {
        favorite_of_listed_row(self, key)
    }

    /// Merge one star or unstar into the app's store off the UI thread, so
    /// the stars another running Signex saved stay (#3549).
    fn save_favorite_edit(&self, edit: FavoriteEdit) -> Task<Message> {
        save_favorite_edit(self, edit)
    }
}

fn handle_favorites(app: &mut Signex, msg: FavoritesMsg) -> Task<Message> {
    match msg {
        FavoritesMsg::StarToggled(key) => {
            let fold = app.identity_fold_for(&key.library_path);
            let favorites = &mut app.library.components_panel.favorites;
            if favorites.remove(&key, fold) {
                return app.save_favorite_edit(FavoriteEdit::Unstarred { key, fold });
            }
            // Only a row a loaded library lists can be starred.
            let Some(favorite) = app.favorite_of_listed_row(key) else {
                return Task::none();
            };
            app.library
                .components_panel
                .favorites
                .toggle(favorite.clone(), fold);
            app.save_favorite_edit(FavoriteEdit::Starred { favorite, fold })
        }
        FavoritesMsg::RemoveClicked(key) => {
            let fold = app.identity_fold_for(&key.library_path);
            let favorites = &mut app.library.components_panel.favorites;
            if favorites.remove(&key, fold) {
                app.save_favorite_edit(FavoriteEdit::Unstarred { key, fold })
            } else {
                Task::none()
            }
        }
        FavoritesMsg::QueryChanged(query) => {
            app.library.components_panel.favorites.query = query;
            Task::none()
        }
        FavoritesMsg::GroupToggled => {
            let favorites = &mut app.library.components_panel.favorites;
            favorites.folded = !favorites.folded;
            Task::none()
        }
        FavoritesMsg::RowEntered(key) => {
            app.library.components_panel.favorites.hovered = Some(key);
            Task::none()
        }
        FavoritesMsg::RowExited(key) => {
            let favorites = &mut app.library.components_panel.favorites;
            if favorites.hovered.as_ref() == Some(&key) {
                favorites.hovered = None;
            }
            Task::none()
        }
    }
}

fn note_favorite_folds(app: &mut Signex) {
    let folds = (app.library.open_libraries.iter())
        .map(|lib| (lib.root.clone(), app.identity_fold_for(&lib.root)))
        .collect();
    app.library.components_panel.favorites.library_folds = folds;
}

fn favorite_of_listed_row(app: &Signex, key: ComponentsPanelRowKey) -> Option<FavoriteComponent> {
    let library = app.library.library_at(&key.library_path)?;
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

fn save_favorite_edit(app: &Signex, edit: FavoriteEdit) -> Task<Message> {
    let store = app.library.components_panel.favorites.store.clone();
    crate::fonts::save_favorite_edit(store, edit)
}

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod tests;
