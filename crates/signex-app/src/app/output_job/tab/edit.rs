//! The tab's edits of its job (mockup row 114): each message becomes one
//! form edit of the core (`state/commands/job_form.rs`) on the profile the
//! tab shows. Each edit changes the draft and marks the job dirty; nothing is
//! written until Save. An edit the job does not take is refused and named in
//! Messages.

use std::path::PathBuf;

use iced::Task;
use signex_types::output_job::OnErrors;

use super::{JobTabMsg, NamingMode};
use crate::app::output_job::commands::edit_held_job;
use crate::app::state::commands::job_form::{JobFormEdit, apply_form_edit};
use crate::app::{Message, Signex};

impl Signex {
    /// Apply an edit message to its job's draft.
    pub(super) fn edit_job_from_tab(&mut self, msg: JobTabMsg) -> Task<Message> {
        edit_job_from_tab(self, msg)
    }
}

/// What an edit message of the tab asks for.
enum Asked {
    Edit(JobFormEdit),
    /// The profile name being typed is confirmed.
    Naming,
}

fn edit_job_from_tab(app: &mut Signex, msg: JobTabMsg) -> Task<Message> {
    let Some((job, asked)) = asked(msg) else {
        return Task::none();
    };
    let shown = app.shown_profile_name(&job);
    // The name a confirmed naming gives the shown profile.
    let mut named = None;
    let edit = match asked {
        Asked::Edit(edit) => Ok(edit),
        Asked::Naming => {
            let naming = (app.output_jobs().tabs.get(&job)).and_then(|ui| ui.naming.clone());
            named = (naming.as_ref()).map(|(_, typed)| typed.trim().to_string());
            naming
                .map(|(mode, typed)| match mode {
                    NamingMode::SaveAs => JobFormEdit::ProfileSavedAs(typed),
                    NamingMode::Rename => JobFormEdit::ProfileRenamed(typed),
                })
                .ok_or_else(|| "no profile name is being typed".to_string())
        }
    };
    let edited = edit_held_job(app, &job, |draft| {
        apply_form_edit(draft, edit?, shown.as_deref())
    });
    let (added, changed) = match edited {
        Ok(Ok(edited)) => (edited.answer, edited.is_changed),
        Ok(Err(_)) | Err(_) => (None, false),
    };
    if let Some(ui) = app.output_jobs_mut().tabs.get_mut(&job) {
        ui.add_menu = false;
        if let Some(name) = added {
            ui.selected = Some(name);
        }
        if let Some(name) = named.filter(|_| changed) {
            ui.profile = Some(name);
            ui.naming = None;
        }
    }
    Task::none()
}

/// The job an edit message is about and what it asks for; `None` for a
/// message that edits no job.
fn asked(msg: JobTabMsg) -> Option<(PathBuf, Asked)> {
    use JobFormEdit as E;
    use JobTabMsg as M;
    let (job, edit) = match msg {
        M::ProfileNamingConfirmed { job } => return Some((job, Asked::Naming)),
        M::OutputEnabledToggled { job, name } => (job, E::OutputEnabledToggled(name)),
        M::OutputTicked { job, name } => (job, E::OutputTicked(name)),
        M::OutputAdded { job, kind } => (job, E::OutputAdded(kind)),
        M::OutputRemoved { job, name } => (job, E::OutputRemoved(name)),
        M::OutputFileEdited { job, name, text } => (job, E::OutputFileEdited { name, text }),
        M::OutputDpiEdited { job, name, text } => (job, E::OutputDpiEdited { name, text }),
        M::OdbFolderToggled { job, name } => (job, E::OdbFolderToggled(name)),
        M::GerberEdited { job, name, edit } => (job, E::GerberEdited { name, edit }),
        M::ProfileDuplicated { job } => (job, E::ProfileDuplicated),
        M::ProfileDeleted { job } => (job, E::ProfileDeleted),
        M::ProfileMadeDefault { job } => (job, E::ProfileMadeDefault),
        M::VariantPicked { job, variant } => (job, E::VariantPicked(variant)),
        M::FolderEdited { job, text } => (job, E::FolderEdited(text)),
        M::NamingEdited { job, text } => (job, E::NamingEdited(text)),
        M::PackagingToggled { job, switch } => (job, E::PackagingToggled(switch)),
        M::OnErrorsPicked { job, policy } => (job, E::OnErrorsPicked(policy)),
        M::AskNextTimePressed { job } => (job, E::OnErrorsPicked(OnErrors::Ask)),
        M::OnWarningsPicked { job, policy } => (job, E::OnWarningsPicked(policy)),
        M::TriggerEdited { job, edit } => (job, E::TriggerEdited(edit)),
        _ => return None,
    };
    Some((job, Asked::Edit(edit)))
}
