//! A BOM Studio file is of one state of its project (#4445). It is made
//! before the person names its place, from a model built still earlier, so a
//! branch switch may lie between. Then the file is not written: once the
//! project is of one state the tab's model is built again, the file is made
//! from it and goes to the place already named, all within one time limit.

use iced::Task;
use signex_i18n::{Translatable, ids};

use super::msg::{ExportKind, Prepared};
use crate::app::bom_tab::state::BomStudioTab;
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::ProjectId;
use crate::app::state::reads::ProjectTaken;
use crate::app::{Message, Signex};
use crate::io_ports::SavePick;

/// What a prepared file was made from.
#[derive(Debug, Clone)]
pub struct MadeFrom {
    project_id: ProjectId,
    kind: ExportKind,
    taken: ProjectTaken,
}

impl MadeFrom {
    /// The model `id`'s tab shows; `None` for a snapshot, which is read from
    /// its own file.
    pub(super) fn of(app: &Signex, id: ProjectId, kind: ExportKind) -> Option<Self> {
        let taken = (app.document_view.bom_studio_tabs.get(&id))?
            .build
            .taken
            .clone()?;
        Some(Self {
            project_id: id,
            kind,
            taken,
        })
    }
}

/// A file written once the build its tab waits for is there.
#[derive(Debug, Clone)]
pub struct OwedFile {
    file: StudioFile,
    hold: ReadHold,
}

/// A BOM Studio file to make again, to `pick`.
#[derive(Debug, Clone)]
struct StudioFile {
    project_id: ProjectId,
    kind: ExportKind,
    pick: SavePick,
}

impl SettledWork for StudioFile {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        // A branch switch opens the project again under another id.
        let project = hold.project(&app.document_state).map(|project| project.id);
        let id = project.unwrap_or(self.project_id);
        let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
            app.refuse_export(ids::BOM_STUDIO_EXPORT_TAB_CLOSED);
            return Task::none();
        };
        let file = StudioFile {
            project_id: id,
            ..*self
        };
        tab.owed_files.push(OwedFile { file, hold });
        app.request_bom_studio_build(id)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.refuse_export(why);
        Task::none()
    }
}

/// Write the prepared `file` to `pick`, or make it again first when its
/// project changed since.
pub(super) fn write_picked(
    app: &mut Signex,
    file: Prepared,
    made_from: Option<MadeFrom>,
    pick: SavePick,
) -> Task<Message> {
    let changed = made_from.filter(|from| !from.taken.still_holds(&app.document_state));
    let Some(from) = changed else {
        return app.write_prepared(file, pick);
    };
    let again = StudioFile {
        project_id: from.project_id,
        kind: from.kind,
        pick,
    };
    app.start_settled(from.taken.read, Box::new(again))
}

/// The build of `id`'s tab landed: write the files that waited for it, each
/// made again when the project changed once more.
pub(in crate::app::bom_tab) fn write_owed(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    let owed = std::mem::take(&mut tab.owed_files);
    let holds = (tab.build.taken.as_ref()).is_some_and(|t| t.still_holds(&app.document_state));
    let written = owed.into_iter().map(|OwedFile { file, hold }| {
        if !holds {
            return app.start_again_settled(hold, Box::new(file));
        }
        // Why it cannot be made is in Messages then.
        match app.prepare_export(id, file.kind) {
            Some(prepared) => app.write_prepared(prepared, file.pick),
            None => Task::none(),
        }
    });
    Task::batch(written.collect::<Vec<_>>())
}

/// The build the `owed` files waited for failed for `why`: none is written.
pub(in crate::app::bom_tab) fn refuse_owed(app: &mut Signex, owed: &[OwedFile], why: &str) {
    if !owed.is_empty() {
        let refused = Translatable::new(ids::BOM_STUDIO_EXPORT_NOT_MADE);
        app.refuse_export(refused.arg("why", why.to_string()));
    }
}

/// `tab` closed with its project: the files that waited for its build are not
/// written.
pub(crate) fn refuse_owed_of_closed(app: &mut Signex, tab: Option<BomStudioTab>) {
    if tab.is_some_and(|tab| !tab.owed_files.is_empty()) {
        app.refuse_export(ids::BOM_STUDIO_EXPORT_TAB_CLOSED);
    }
}
