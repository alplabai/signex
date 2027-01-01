//! Why an extension point refused an addition.

use std::fmt;

/// Why an extension point refused an addition: the one refusal type of every
/// point, catalog commands included. Each variant names the id as the
/// extension gave it. A refused addition is recorded too, and
/// [`ExtensionHost::install`](crate::extension::ExtensionHost::install) then
/// refuses the whole set, so a binary never runs with half an extension.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RegisterError {
    /// The id is not under the owner's `ext.<name>.` prefix.
    NotOwned(String),
    /// The owner already added this id.
    Duplicate(String),
    /// The id is under the owner's prefix but is not an extension id:
    /// `ext.<name>.` and exactly one snake_case segment.
    InvalidId(String),
    /// The id is the owner's but was never added: a preference saved under
    /// a key `Preferences::add` did not add, or a menu or Active Bar row
    /// that runs a command `CatalogCommands::add` did not add.
    NotRegistered(String),
    /// A command id is a built-in command id.
    ShadowsBuiltIn(String),
    /// A command row's flags do not say whether it runs headless: exactly
    /// one of `gui_only` and `runs_headless` is set.
    HeadlessUndecided(String),
    /// A command row has operands; an extension command takes none in this
    /// version.
    TakesOperands(String),
    /// A command row mutates a document; an extension command cannot in this
    /// version.
    MutatesDocument(String),
    /// A query is said to take the operands of its row, and the row lists
    /// none: its input was never declared.
    QueryInputUndeclared(String),
    /// A query is said to take no operand, and its row lists some.
    QueryInputNotEmpty(String),
    /// A query's row lists a document operand; an extension query cannot
    /// read a document in this version.
    QueryTakesDocument(String),
    /// A query's row lists an operand of item ids; an extension query cannot
    /// look items up in this version.
    QueryTakesTargets(String),
    /// A query's row does not run headless, where queries are asked.
    QueryNotHeadless(String),
    /// A query's row reaches the network; an extension query cannot in this
    /// version.
    QueryNeedsNetwork(String),
    /// A query's row writes or exports: a query only reads.
    QueryNotARead(String),
    /// A message file does not parse; the reason.
    InvalidMessages(String),
    /// A preference's label or help is not one of the owner's own messages
    /// (`ext-<name>-…`); the message id.
    ForeignMessage(String),
    /// The extension already filled a slot that takes one entry per
    /// extension (the title bar item, the top-of-Home row); the key of that
    /// entry.
    SlotTaken(String),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOwned(id) => write!(f, "{id:?} is not under the extension's own prefix"),
            Self::Duplicate(id) => write!(f, "{id:?} was added twice"),
            Self::SlotTaken(id) => {
                write!(f, "the extension already filled this slot with {id:?}")
            }
            Self::InvalidId(id) => write!(
                f,
                "{id:?} is not an extension id (`ext.<name>.<snake_case>`)"
            ),
            Self::NotRegistered(id) => write!(f, "{id:?} was never added by the extension"),
            Self::ShadowsBuiltIn(id) => write!(f, "{id:?} shadows a built-in command"),
            Self::HeadlessUndecided(id) => write!(
                f,
                "{id:?} must set exactly one of `gui_only` and `runs_headless`"
            ),
            Self::TakesOperands(id) => {
                write!(f, "{id:?} has operands; an extension command takes none")
            }
            Self::MutatesDocument(id) => {
                write!(f, "{id:?} mutates a document; an extension command cannot")
            }
            Self::QueryInputUndeclared(id) => write!(
                f,
                "the query {id:?} does not declare its input: list operands in its row, \
                 or declare that it takes none with `QueryInput::Empty`"
            ),
            Self::QueryInputNotEmpty(id) => write!(
                f,
                "the query {id:?} is declared to take no input, but its row lists operands"
            ),
            Self::QueryTakesDocument(id) => write!(
                f,
                "the query {id:?} has a document operand; an extension query cannot read a document"
            ),
            Self::QueryTakesTargets(id) => write!(
                f,
                "the query {id:?} has an operand of item ids; an extension query cannot look items up"
            ),
            Self::QueryNotHeadless(id) => {
                write!(f, "the query {id:?} must run headless (`runs_headless`)")
            }
            Self::QueryNeedsNetwork(id) => write!(
                f,
                "the query {id:?} reaches the network; an extension query cannot"
            ),
            Self::QueryNotARead(id) => write!(
                f,
                "the query {id:?} writes or exports; an extension query only reads"
            ),
            Self::InvalidMessages(why) => f.write_str(why),
            Self::ForeignMessage(id) => {
                write!(f, "{id:?} is not one of the extension's own messages")
            }
        }
    }
}

impl std::error::Error for RegisterError {}
