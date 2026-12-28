//! What a standalone command-line run starts with of the person's own
//! records (ADR-0006 N11, #4205; Hakan, 2026-12-28): the record of the
//! notebook results of the one project it opened, read once and read-only
//! from the person's data folder and put into the run's own store, which
//! lives in memory and ends with the run. The run reaches nothing else of
//! the person's data folder and writes nothing there.

use std::path::Path;

use iced::futures::executor::block_on;
use signex_io::Expect;

use crate::app::Signex;
use crate::app::core::ports::effect::InstalledPorts;
use crate::app::notebook_cells::{RecordUse, ResultRecord, result_record};
use crate::configure::PortSet;
use crate::configure::native::person_records_port;

impl Signex {
    /// Start a headless run with the person's record of the results of the
    /// project it opened, if it opened one: call it once, before the run's
    /// first command. Blocking. A record that could not be read is kept as
    /// that, and an export then says why it trusts no saved result.
    pub fn seed_result_record(&mut self) {
        seed_from(self, person_records_port());
    }
}

/// [`Signex::seed_result_record`] with the person's store in `person`.
pub(super) fn seed_from(app: &mut Signex, person: PortSet) {
    let Some(project) = app.document_state.projects.first() else {
        return;
    };
    let dir = project.dir().to_path_buf();
    if let Err(why) = copy_record(app, person, &dir) {
        app.ui_state.notebook_tabs.cells.unread_record = Some((dir, why));
    }
}

/// Both ends name the project by the same folder.
fn copy_record(app: &Signex, person: PortSet, dir: &Path) -> Result<(), String> {
    let asker = app.agent_subject();
    let person = InstalledPorts::install(person).map_err(|missing| missing.to_string())?;
    let theirs = ResultRecord::on_ports(app, person, &asker, dir);
    let ours = result_record(app, &asker, dir, RecordUse::Save);
    block_on(async {
        match theirs.stored().await? {
            Some(stored) => ours.put(stored.bytes, Expect::Absent).await,
            None => Ok(()),
        }
    })
}
