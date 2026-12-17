//! Install Python runtime… (DECISIONS 2026-11-27, Q61): the runtime this
//! build pins, downloaded with its signature, checked and installed by
//! `signex_cell_runtime::install_from_archive` off the UI thread, into the
//! person's own data folder. The normal installer stays slim.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_cell_runtime::{RuntimePin, install_from_archive, published_pin};
use signex_i18n::{Translatable, ids};

use super::jobs::runtime_data_dir;
use super::{NotebookCellsMsg, RuntimeState};
use crate::app::{Message, Signex};

/// The most a signature download may be.
const SIGNATURE_BYTES: u64 = 4096;

impl Signex {
    pub(super) fn install_python_runtime(&mut self) -> Task<Message> {
        let shared = &mut self.ui_state.notebook_tabs.cells;
        if shared.installing {
            return Task::none();
        }
        let Some(pin) = published_pin() else {
            shared.install_error = Some(Translatable::new(ids::NOTEBOOK_CELLS_NOT_PUBLISHED));
            return Task::none();
        };
        shared.installing = true;
        shared.install_error = None;
        let data_dir = runtime_data_dir();
        Task::perform(download_and_install(pin, data_dir), |result| {
            Message::from(NotebookCellsMsg::InstallFinished {
                result: Arc::new(result),
            })
        })
    }

    pub(super) fn python_runtime_installed(
        &mut self,
        result: &Result<RuntimeState, String>,
    ) -> Task<Message> {
        let shared = &mut self.ui_state.notebook_tabs.cells;
        shared.installing = false;
        match result {
            Ok(state) => self.set_cells_runtime(state.clone()),
            Err(why) => {
                shared.install_error = Some(
                    Translatable::new(ids::NOTEBOOK_CELLS_INSTALL_FAILED).arg("why", why.clone()),
                );
                Task::none()
            }
        }
    }
}

async fn download_and_install(
    pin: &'static RuntimePin<'static>,
    data_dir: Option<PathBuf>,
) -> Result<RuntimeState, String> {
    let data_dir = data_dir.ok_or("there is no data folder to install into")?;
    let client = reqwest::Client::new();
    let archive = fetch(&client, pin.url, pin.bytes.saturating_add(pin.bytes / 10)).await?;
    let signature = fetch(&client, pin.signature_url, SIGNATURE_BYTES).await?;
    crate::io_ports::worker::run_job(move || {
        install_from_archive(&archive, &signature, pin, &data_dir)
            .map(|runtime| RuntimeState::Ready(Arc::new(runtime)))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// `url`'s body, refused past `cap` bytes.
async fn fetch(client: &reqwest::Client, url: &str, cap: u64) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > cap {
            return Err(format!(
                "{url} is larger than the runtime this build expects"
            ));
        }
    }
    Ok(bytes)
}
