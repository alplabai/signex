//! The names of setup profiles removed this session, as a core operation of
//! [`DocumentState`].

use super::DocumentState;

impl DocumentState {
    /// A removed profile `id` is back: it is no longer a removed one.
    pub(crate) fn note_setup_profile_restored(&mut self, id: &str) {
        self.removed_profile_names.remove(id);
    }
}
