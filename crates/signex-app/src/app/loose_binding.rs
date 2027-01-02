//! The folders of sheets in no open project, bound as store roots while a
//! person has such a sheet open (write-ledger.md, B7 and shared piece S3).
//! The person opening or showing the sheet is the grant: an agent's open
//! behind the person's tab binds nothing until the person shows it. The
//! binds follow the open documents at the end of every update, so no open or
//! close path has to remember them. A headless run binds its roots at its
//! start and adds none here.

use std::collections::BTreeSet;
use std::path::Path;

use iced::Task;
use signex_io::StoreKey;

use super::root_binding::{folder_key, release_owed_before_binding, run_effect, run_release};
use crate::app::core::ports::admission::{BindCompletion, BindHolder};
use crate::app::core::ports::effect::EffectResult;
use crate::app::state::document_kinds::document_kind_shown;
use crate::app::{Message, ProjectMsg, Signex};

impl Signex {
    /// Bind the folders the person's loose sheets lie in, and release those
    /// none lies in any more.
    pub(crate) fn sync_loose_folder_binds(&mut self) -> Task<Message> {
        sync_loose_folder_binds(self)
    }

    /// The bind of the loose `folder` finished: record it, or say why it was
    /// refused; the saves that waited for it run now.
    pub(crate) fn handle_loose_folder_bound(
        &mut self,
        folder: StoreKey,
        result: Result<BindCompletion, String>,
    ) -> Task<Message> {
        handle_loose_folder_bound(self, folder, result)
    }
}

/// The key of the folder `path` lies in.
pub(crate) fn loose_folder_key(path: &Path) -> Option<StoreKey> {
    path.parent().and_then(folder_key)
}

fn sync_loose_folder_binds(app: &mut Signex) -> Task<Message> {
    if app.effect_ports.is_none() || app.document_state.admission.confines_a_person() {
        return Task::none();
    }
    note_shown_loose_sheets(app);
    drop_closed_loose_sheets(app);
    let wanted: BTreeSet<StoreKey> = (app.document_state.person_loose_documents.iter())
        .filter_map(|path| loose_folder_key(path))
        .collect();
    let admission = &app.document_state.admission;
    let unwanted: Vec<StoreKey> = (admission.loose_folders())
        .filter(|folder| !wanted.contains(*folder))
        .cloned()
        .collect();
    let missing: Vec<StoreKey> = (wanted.into_iter())
        .filter(|folder| !admission.loose_folders().any(|held| held == folder))
        .collect();
    if unwanted.is_empty() && missing.is_empty() {
        return Task::none();
    }
    let mut tasks = Vec::with_capacity(unwanted.len() + missing.len());
    for folder in unwanted {
        let subject = app.window_subject();
        let owed = (app.document_state).close_loose_folder(&subject, &folder);
        tasks.extend(owed.map(|owed| run_release(app, owed)));
    }
    for folder in missing {
        tasks.push(bind_loose_folder(app, folder));
    }
    Task::batch(tasks)
}

/// Tell the core which sheets the person sees now, in the main window or one
/// of its own; it notes the loose ones.
fn note_shown_loose_sheets(app: &mut Signex) {
    let docs = &app.document_state;
    let undocked = app.undocked_sheet_paths();
    let shown: Vec<&Path> = (docs.tabs.iter().enumerate())
        .filter(|(at, tab)| *at == docs.active_tab || undocked.contains(&tab.path))
        .filter(|(_, tab)| {
            document_kind_shown(&tab.kind).is_some_and(|kind| kind.grants_loose_folder(&tab.kind))
        })
        .map(|(_, tab)| tab.path.as_path())
        .collect();
    let shown = docs.newly_shown_loose(&app.command_subject().origin(), &shown);
    app.document_state.note_loose_documents(shown);
}

/// Forget the loose sheets the core finds closed.
fn drop_closed_loose_sheets(app: &mut Signex) {
    let copying_into = app.ui_state.save_project_as.as_deref();
    let copying_into = copying_into
        .and_then(|state| state.saving.as_deref())
        .and_then(|project_file| project_file.parent()?.parent());
    let undocked = app.undocked_sheet_paths();
    let closed = (app.document_state).closed_loose_documents(&undocked, copying_into);
    app.document_state.forget_loose_documents(&closed);
}

fn bind_loose_folder(app: &mut Signex, folder: StoreKey) -> Task<Message> {
    let owed = match release_owed_before_binding(app, &folder) {
        Ok(owed) => owed,
        Err(owed) => {
            return Task::batch([owed, loose_bind_not_issued(app, folder)]);
        }
    };
    let issued = app.document_state.admission.issue_bind(
        &app.window_subject(),
        folder.clone(),
        BindHolder::Loose,
    );
    let issued = match issued {
        Ok(issued) => issued,
        Err(refused) => {
            crate::diagnostics::log_warning(format!("{folder} was not bound: {refused}"));
            return Task::batch([owed, loose_bind_not_issued(app, folder)]);
        }
    };
    app.document_state.loose_bind_started(folder.clone());
    let ports = app.effect_ports.clone();
    let bind = Task::perform(run_effect(ports, issued), move |result| {
        let result = result.and_then(|done| match done {
            EffectResult::RootBound(completion) => Ok(completion),
            _ => Err("the root store answered something else".to_string()),
        });
        Message::Project(ProjectMsg::LooseFolderBound { folder, result })
    });
    owed.chain(bind)
}

/// The bind of the loose `folder` never ran, so no completion comes: the
/// saves that wait for it end now, each with its card.
fn loose_bind_not_issued(app: &mut Signex, folder: StoreKey) -> Task<Message> {
    app.document_state.loose_bind_failed(folder);
    app.saves_after_bind()
}

fn handle_loose_folder_bound(
    app: &mut Signex,
    folder: StoreKey,
    result: Result<BindCompletion, String>,
) -> Task<Message> {
    let recorded = match result {
        Ok(completion) => {
            if let Some(refusal) = completion.refusal() {
                crate::diagnostics::log_warning(format!(
                    "{folder} cannot be bound as a store root: {refusal}. Saves of its documents \
                     are refused; the card of a refused save offers Save As to another folder."
                ));
            }
            let subject = app.window_subject();
            let stale = app.document_state.record_loose_bind(&subject, &completion);
            stale.map_or_else(Task::none, |owed| run_release(app, owed))
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!("{folder} was not bound: {why}"));
            if app.document_state.admission.is_loose_bind_running(&folder) {
                app.document_state.loose_bind_failed(folder);
            }
            Task::none()
        }
    };
    Task::batch([recorded, app.saves_after_bind()])
}
