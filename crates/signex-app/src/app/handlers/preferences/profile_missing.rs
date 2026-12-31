//! The changes a library profile's file lacks (#4220): a failed edit stays
//! listed on the Rule Profiles page, and its profile stays marked not saved,
//! until the person applies it again or drops it. The core keeps the list
//! (`core/checks/missing_profile_changes.rs`); every runner of a write ends
//! it through the same `ProfileWriteOrder::end`.

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, ids};

use super::super::super::state::rule_profile_ui::QueuedWrite;
use super::super::super::*;
use crate::app::core::checks::missing_profile_changes::MissingChange;
use crate::app::rule_profile_ui::ProfileManager;
use crate::rule_profiles::{ProfileKind, RuleEdit};

impl Signex {
    /// Apply again the missing change `seq`: the same edit, queued for its
    /// profile's file as a new write. It stays listed until that write lands.
    pub(super) fn apply_missing_change_again(&mut self, seq: u64) -> Task<Message> {
        apply_missing_change_again(self, seq)
    }

    /// The person confirmed Apply again over a newer saved change.
    pub(super) fn confirm_missing_change_again(&mut self) -> Task<Message> {
        confirm_missing_change_again(self)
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

/// Apply again asked for `seq`. A reset asks first, as the Reset button
/// does; so does a change a newer saved change came after, since it goes
/// back over that one. Any other is written at once.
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
    let Some(name) = listed_name(manager, &change) else {
        return Task::none();
    };
    if change.edit == RuleEdit::ResetToShipped {
        manager.selected = Some(name.clone());
        manager.confirm_reset = Some(name);
        return Task::none();
    }
    if change.overtaken {
        manager.confirm_apply_again = Some(seq);
        return Task::none();
    }
    write_missing_change(app, &change)
}

/// The asked Apply again was confirmed: the change is written over the
/// newer one.
fn confirm_missing_change_again(app: &mut Signex) -> Task<Message> {
    let Some(seq) = app.ui_state.profile_manager.confirm_apply_again.take() else {
        return Task::none();
    };
    let change = app
        .document_state
        .missing_profile_changes()
        .get(seq)
        .cloned();
    match change {
        Some(change) if listed_name(&mut app.ui_state.profile_manager, &change).is_some() => {
            write_missing_change(app, &change)
        }
        _ => Task::none(),
    }
}

/// The name of the listed profile `change` belongs to, when a change may be
/// written to it now; otherwise the status says why not. A change is never
/// written to a profile that is gone.
fn listed_name(manager: &mut ProfileManager, change: &MissingChange) -> Option<String> {
    if manager.busy {
        let why = Translatable::new(ids::PREFERENCES_PROFILES_MISSING_BUSY).render_en_us();
        manager.status = Some((true, why));
        return None;
    }
    let listed = (manager.listing.profiles.iter())
        .find(|l| l.kind == ProfileKind::User && l.profile.name.to_lowercase() == change.key);
    if listed.is_none() {
        let why = Translatable::new(ids::PREFERENCES_PROFILES_MISSING_GONE)
            .arg("name", change.name.clone())
            .render_en_us();
        manager.status = Some((true, why));
    }
    listed.map(|l| l.profile.name.clone())
}

/// Queue `change` again for its listed profile, shown at once on the page.
fn write_missing_change(app: &mut Signex, change: &MissingChange) -> Task<Message> {
    let manager = &mut app.ui_state.profile_manager;
    let listed = (manager.listing.profiles.iter_mut())
        .find(|l| l.kind == ProfileKind::User && l.profile.name.to_lowercase() == change.key);
    let Some(listed) = listed else {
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
