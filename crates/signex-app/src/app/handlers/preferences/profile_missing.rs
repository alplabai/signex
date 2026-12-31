//! The changes a library profile's file lacks (#4220): a failed edit stays
//! listed on the Rule Profiles page, and its profile stays marked not saved,
//! until the person applies it again or drops it. The core keeps the list
//! (`core/checks/missing_profile_changes.rs`); every runner of a write ends
//! it through the same `ProfileWriteOrder::end`.

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, ids};

use super::super::super::state::rule_profile_ui::QueuedWrite;
use super::super::super::*;
use crate::rule_profiles::ProfileKind;

impl Signex {
    /// Apply again the missing change `seq`: the same edit, queued for its
    /// profile's file as a new write. It stays listed until that write lands.
    pub(super) fn apply_missing_change_again(&mut self, seq: u64) -> Task<Message> {
        apply_missing_change_again(self, seq)
    }

    /// Drop the missing change `seq`: nothing is written, and the page reads
    /// the library again so it shows what the file holds.
    pub(super) fn drop_missing_change(&mut self, seq: u64) -> Task<Message> {
        drop_missing_change(self, seq)
    }

    /// The profile `old` was renamed to `new`, or deleted (`new` is `None`):
    /// its missing changes follow it, or go with it.
    pub(super) fn missing_changes_follow_profile(&mut self, old: &str, new: Option<&str>) {
        missing_changes_follow_profile(self, old, new)
    }
}

fn missing_changes_follow_profile(app: &mut Signex, old: &str, new: Option<&str>) {
    app.document_state.missing_profile_changes_follow(old, new)
}

fn apply_missing_change_again(app: &mut Signex, seq: u64) -> Task<Message> {
    let Some(change) = app
        .document_state
        .missing_profile_changes()
        .get(seq)
        .cloned()
    else {
        return Task::none();
    };
    let manager = &mut app.ui_state.profile_manager;
    if manager.busy {
        manager.status = Some((
            true,
            "A profile is being created, renamed or deleted; try again in a moment.".into(),
        ));
        return Task::none();
    }
    // The profile as the page lists it: a change is never written to a
    // profile that is gone.
    let listed = (manager.listing.profiles.iter_mut())
        .find(|l| l.kind == ProfileKind::User && l.profile.name.to_lowercase() == change.key);
    let Some(listed) = listed else {
        manager.status = Some((
            true,
            format!(
                "The profile \"{}\" is not in the library; the change was not applied.",
                change.name
            ),
        ));
        return Task::none();
    };
    change.edit.apply(&mut listed.profile.erc);
    let name = listed.profile.name.clone();
    let write = QueuedWrite::ProfileEdit {
        name: name.clone(),
        edit: change.edit,
    };
    app.submit_profile_write(&name, write)
}

fn drop_missing_change(app: &mut Signex, seq: u64) -> Task<Message> {
    let Some(change) = app.document_state.drop_missing_profile_change(seq) else {
        return Task::none();
    };
    let line = Translatable::new(ids::PREFERENCES_PROFILES_MISSING_DROPPED_LOG)
        .arg("name", change.name)
        .render_en_us();
    crate::diagnostics::log_info(line);
    // The page may still show the dropped edit in memory; the file is what
    // stays. A listing read while writes are pending waits for them.
    Signex::list_profiles_task()
}
