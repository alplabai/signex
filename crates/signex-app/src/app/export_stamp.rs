//! One export's stamp and the ports it is spent on. The update thread admits
//! the export; its task then asks the store, one effect after the other, and
//! each answer comes back before the next is asked (write-ledger.md, "A
//! command's export", "A picked file").

use std::sync::Arc;

use super::Signex;
use super::root_binding::run_effect;
use super::running_exports::ExportHold;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};

/// What an export admitted on the update thread may ask of the store.
pub(super) struct ExportStamp {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    /// A quit waits for this export until its stamp is gone.
    _hold: Option<ExportHold>,
}

impl ExportStamp {
    pub(super) fn new(app: &Signex, ports: Arc<InstalledPorts>, admitted: Admitted) -> Self {
        Self {
            ports,
            admitted,
            _hold: Some(app.ui_state.running_exports.hold()),
        }
    }

    /// With `None` no quit waits for this export: a stamp kept in the app's
    /// state would outlive a task that is dropped.
    pub(super) fn set_hold(&mut self, hold: Option<ExportHold>) {
        self._hold = hold;
    }

    /// Perform `effect` under this stamp and wait for its answer.
    ///
    /// # Errors
    ///
    /// Why it was not issued, or that its answer was lost.
    pub(super) async fn ask(&self, effect: Effect) -> Result<EffectResult, String> {
        let issued = effect
            .issue(&self.admitted)
            .map_err(|refused| refused.to_string())?;
        run_effect(Some(Arc::clone(&self.ports)), issued)
            .await
            .map_err(|why| {
                tracing::warn!("an export's answer was lost: {why}");
                "the store lost the write".into()
            })
    }
}

/// Why an export's effect brought back no answer of its own kind.
pub(super) fn answered_else(answer: &EffectResult) -> String {
    match answer {
        EffectResult::Unsupported(_) => "no output store is installed".into(),
        _ => "the store answered something else".into(),
    }
}
