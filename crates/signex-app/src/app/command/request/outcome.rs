//! What one command request came to, read the same way on every surface
//! (#2495): [`RequestOutcome`] is the typed reading of a [`CommandOutcome`].
//! The agent reply prints it through `agent::reply::outcome_verdict`,
//! and `signex-cli` through [`RequestOutcome::after_notice`] then
//! [`RequestOutcome::into_verdict`]; nothing unknown is ever read as ran.

use serde_json::Value;
use signex_i18n::RenderTranslatable;

use crate::app::Signex;
use crate::app::agent::Status;
use crate::app::command::CommandOutcome;
use crate::command::catalog::InstalledCatalog;

/// Why a request was refused. Nothing ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefusalCause {
    /// The id is in no catalog, or has no dispatch arm yet.
    NoSuchCommand,
    /// The app said no: nothing to act on, or operands or a document that do
    /// not suit the command.
    NotAvailable,
    /// The request's `if_revision` was not met: the document is at another
    /// revision, or has none to compare.
    Revision,
    /// Admission denied the request, by this rule (ADR-0008 D7).
    Denied(signex_commands::admission::RuleId),
}

/// The outcome of one command request.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RequestOutcome {
    /// The command ran and answered with `data`: what a query found, or what
    /// an edit did. `undo_group` is as for [`Self::Ran`]: an answering edit
    /// (`repour_all`, `autoplace_fields`, ...) reports its group, a query
    /// none.
    Answered {
        data: Value,
        undo_group: Option<signex_engine::UndoGroupId>,
    },
    /// The command ran. `undo_group` is the undo group its edits landed in,
    /// when it made any: undoing that group takes the whole run back as one
    /// step. `None` for a run that edited nothing (a read, a view change) and
    /// for edits that live in no grouped history; see
    /// `request/undo_group.rs` for how the group is found.
    Ran {
        undo_group: Option<signex_engine::UndoGroupId>,
    },
    /// Nothing ran, for `reason` (en-US, so a reply is locale-invariant).
    Refused { reason: String, cause: RefusalCause },
    /// The command ran and did not succeed, or never finished.
    Failed(String),
    /// The command waits on its own off-thread work (a file read); its
    /// outcome comes with the ticket's answer (`docs/AGENT_EDITS.md`).
    Waiting { ticket: u64 },
}

impl Signex {
    /// The typed reading of what the command `id` returned. An unknown id is
    /// answered with the close ids of this app's catalog.
    #[must_use]
    pub fn request_outcome(&self, id: &str, outcome: CommandOutcome) -> RequestOutcome {
        request_outcome(self, id, outcome)
    }
}

fn request_outcome(app: &Signex, id: &str, outcome: CommandOutcome) -> RequestOutcome {
    RequestOutcome::of(app.commands.catalog(), id, outcome)
}

impl RequestOutcome {
    /// The reading of what the command `id` returned. For an unknown id it
    /// names the close ones of `catalog`, the rows the app was built with.
    /// A caller outside this crate asks [`Signex::request_outcome`].
    pub(crate) fn of(catalog: &InstalledCatalog, id: &str, outcome: CommandOutcome) -> Self {
        match outcome {
            CommandOutcome::Ran => Self::ran(),
            CommandOutcome::Answered(data) => Self::answered(data),
            CommandOutcome::UnknownId => Self::Refused {
                reason: format!("unknown command `{id}`{}", catalog.did_you_mean(id)),
                cause: RefusalCause::NoSuchCommand,
            },
            CommandOutcome::NoBridgeArm => Self::Refused {
                reason: format!("not runnable headless: `{id}` has no dispatch arm yet"),
                cause: RefusalCause::NoSuchCommand,
            },
            CommandOutcome::Disabled { reason } => Self::Refused {
                reason: reason.render_en_us(),
                cause: RefusalCause::NotAvailable,
            },
            CommandOutcome::Deferred { ticket } => Self::Waiting { ticket },
            CommandOutcome::NotHeadless => Self::Failed("unexpected outcome NotHeadless".into()),
        }
    }

    /// The outcome once the request's tasks settled, with the error notice
    /// they left, if any: a `Ran` that left one failed, and so did a refusal
    /// the app explained in one (an open of a file that is not there).
    #[must_use]
    pub fn after_notice(self, notice: Option<String>) -> Self {
        match (self, notice) {
            (Self::Ran { .. }, Some(why))
            | (
                Self::Refused {
                    cause: RefusalCause::NotAvailable,
                    ..
                },
                Some(why),
            ) => Self::Failed(why),
            (outcome, _) => outcome,
        }
    }

    /// The status, reason and data a reply line carries. A request still
    /// waiting has no status yet; read as a reply it failed.
    pub fn into_verdict(self) -> (Status, Option<String>, Option<Value>) {
        match self {
            Self::Answered { data, .. } => (Status::Answered, None, Some(data)),
            Self::Ran { .. } => (Status::Ran, None, None),
            Self::Refused { reason, .. } => (Status::Refused, Some(reason), None),
            Self::Failed(why) => (Status::Failed, Some(why), None),
            Self::Waiting { ticket } => (
                Status::Failed,
                Some(format!(
                    "unexpected outcome {:?}",
                    CommandOutcome::Deferred { ticket }
                )),
                None,
            ),
        }
    }

    /// [`Self::into_verdict`] as the command channel replies (#4075): an edit
    /// that landed in an undo group names it as `group`, the whole number
    /// `apply_edits` answers and `revert` takes. A run answers
    /// `{"group": N}`; an answer gains the key unless it has its own
    /// `group`. A run that changed nothing names none.
    pub fn into_channel_verdict(self) -> (Status, Option<String>, Option<Value>) {
        let group = self.undo_group();
        let (status, reason, data) = self.into_verdict();
        let Some(group) = group else {
            return (status, reason, data);
        };
        let number = Value::from(group.get());
        let data = match data {
            None => Some(serde_json::json!({ "group": number })),
            Some(Value::Object(mut answer)) => {
                answer.entry("group").or_insert(number);
                Some(Value::Object(answer))
            }
            Some(other) => Some(other),
        };
        (status, reason, data)
    }

    /// A run that landed in no undo group.
    pub const fn ran() -> Self {
        Self::Ran { undo_group: None }
    }

    /// An answer that landed in no undo group.
    pub const fn answered(data: Value) -> Self {
        Self::Answered {
            data,
            undo_group: None,
        }
    }

    /// The undo group a run landed in, if it is a run that made one.
    pub const fn undo_group(&self) -> Option<signex_engine::UndoGroupId> {
        match self {
            Self::Ran { undo_group } | Self::Answered { undo_group, .. } => *undo_group,
            _ => None,
        }
    }

    /// A refusal for `cause`.
    pub(crate) fn refused(reason: impl Into<String>, cause: RefusalCause) -> Self {
        Self::Refused {
            reason: reason.into(),
            cause,
        }
    }
}
