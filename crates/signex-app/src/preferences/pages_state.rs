//! The Preferences dialog's page state beside its setting drafts: the
//! language draft and its preview, the pages with unsaved drafts, and the
//! view state of the Appearance, Editing, Keyboard shortcuts and Component
//! Classes pages. `UiState` holds it boxed, so a closed dialog costs one
//! pointer (#2412).

use std::sync::Arc;

use signex_i18n::{I18n, LanguagePref, Translatable};

use super::{
    CheckCores, ClassesViewState, KeymapReloadState, KeymapViewState, PagesViewState, PrefNav,
};

pub struct PreferencesPagesState {
    /// Draft of the interface language (mockup row 144a); Save applies it through
    /// `Signex::set_language`. Equals `i18n.pref()` when clean.
    pub draft_language: LanguagePref,
    /// The drafted language's catalog for the Language page's preview,
    /// built in `update` when the dialog opens and on each draft.
    pub language_preview: Option<Arc<I18n>>,
    /// Name of the language "Follow the system" resolves to, read when
    /// Preferences opens.
    pub system_language_name: String,
    /// The pages with unsaved drafts, for the nav's dots; kept with
    /// `preferences_dirty` by `recompute_preferences_dirty`.
    pub dirty_pages: Vec<PrefNav>,
    /// View state of the Appearance and Editing pages. Reset on open.
    pub pages_view: PagesViewState,
    /// View state of the Keyboard shortcuts page. Reset on open.
    pub keymap_view: KeymapViewState,
    /// Reload from disk on the Keyboard shortcuts page (#3325). Reset when
    /// the page is reseeded (open, Discard).
    pub keymap_reload: KeymapReloadState,
    /// Why the page's last save left the file as it was (#3325): a write
    /// that failed, a save refused (no config folder, no copy aside) or a
    /// file changed on disk. `Some` shows the banner with Reload from disk.
    /// Cleared by a save that lands, a reload that loads, and a reseed.
    pub keymap_not_saved: Option<Translatable>,
    /// A save's write failed after the Preferences window was destroyed
    /// outside the guarded paths, or a quit waited for the write and it did
    /// not save (#3325): the next open keeps the page's draft and the banner
    /// instead of reseeding them, then clears this. Set while Preferences is
    /// open (the quit case), it is cleared by a save that lands, Discard &
    /// Close and a reload that loads.
    pub keymap_draft_kept: bool,
    /// View state of the Component Classes page. Reset on open.
    pub classes_view: ClassesViewState,
    /// Draft of the agent permission mode of the project in view (#2274);
    /// `None` while no project is. Seeded when the dialog opens.
    pub agent_mode: Option<crate::app::agent::AgentModeDraft>,
    /// How many cores checks use (#4138); drafted from `saved` on open.
    pub check_cores: CheckCores,
    /// Whether the "Allow agent connections?" confirm an extension asked
    /// for is open (#4039). Only its Turn on turns them on.
    pub(crate) agent_connections_ask_open: bool,
    /// On for a short time after the confirm opens: Turn on takes no click
    /// (#4039, the approval line's guard of #3320).
    pub(crate) agent_connections_ask_guard: crate::app::answer_guard::AnswerGuard,
    /// The person pressed Cancel (or Esc) on the confirm this session, after
    /// its answer guard ran out: a later ask from any extension opens
    /// nothing and only says in Messages where the setting is. Turning agent
    /// connections on clears it.
    pub(crate) agent_connections_ask_cancelled: bool,
}

impl PreferencesPagesState {
    /// The state of a dialog not opened yet, its language draft at `language`
    /// and `check_cores` as saved.
    pub fn new(language: LanguagePref, check_cores: Option<usize>) -> Self {
        Self {
            draft_language: language,
            language_preview: None,
            system_language_name: String::new(),
            dirty_pages: Vec::new(),
            pages_view: PagesViewState::default(),
            keymap_view: KeymapViewState::default(),
            keymap_reload: KeymapReloadState::default(),
            keymap_not_saved: None,
            keymap_draft_kept: false,
            classes_view: ClassesViewState::default(),
            agent_mode: None,
            check_cores: CheckCores {
                saved: check_cores,
                draft: check_cores,
            },
            agent_connections_ask_open: false,
            agent_connections_ask_guard: Default::default(),
            agent_connections_ask_cancelled: false,
        }
    }
}
