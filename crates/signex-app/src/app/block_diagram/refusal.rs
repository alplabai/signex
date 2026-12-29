//! The tab's side of a block diagram [`Refusal`]: its line in the log, and
//! its way to and from a save's error.

use signex_i18n::I18n;

pub(crate) use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::handlers::document_files::UnboundSave;

impl Refusal {
    /// The message in en-US, for the log.
    pub(crate) fn english(&self) -> String {
        self.translatable().render(&I18n::en_us())
    }

    /// The refusal of a save the document store's route did not begin.
    pub(crate) fn of_save(error: anyhow::Error) -> Self {
        match UnboundSave::find(&error) {
            Some(unbound) => Self::Unbound(Box::new(unbound.clone())),
            None => Self::NotSaved {
                line: format!("{error:#}"),
            },
        }
    }

    /// The refusal as a save's error; an unbound folder keeps its type, so
    /// the card offers the way out.
    pub(crate) fn into_save_error(self) -> anyhow::Error {
        match self {
            Self::Unbound(unbound) => anyhow::Error::new(*unbound),
            other => anyhow::anyhow!(other.english()),
        }
    }
}
