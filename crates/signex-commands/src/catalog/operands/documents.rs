//! Document operands: file dialogs' answers, new projects and sheets, the
//! document a command acts on, finding documents, and agent edit steps.

use super::{Operand, OperandKind, optional, required};

/// An open dialog's answer; `behind` loads the sheet or board with its tab
/// behind the person's tab (#4147).
pub const OPEN_PATH: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("behind", OperandKind::Bool),
];
/// A folder, zip or file to read, or none (#2896: the Gerber Viewer).
pub const OPTIONAL_PATH: &[Operand] = &[optional("path", OperandKind::Path)];
/// A save dialog's answer; `overwrite` lets it replace an existing file.
pub const SAVE_PATH: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("overwrite", OperandKind::Bool),
];

/// A new project from the dialog's choices (#2232): where, which profile
/// and `key=value` overrides, and a project `template` of the library
/// (#1283).
pub const NEW_PROJECT: &[Operand] = &[
    required("name", OperandKind::Text),
    required("location", OperandKind::Path),
    optional("make_folder", OperandKind::Bool),
    optional("profile", OperandKind::Text),
    optional("overrides", OperandKind::Text),
    optional("template", OperandKind::Text),
];

/// New Schematic without the dialog (#2232): `profile` as for `NEW_PCB`;
/// `name` is the file stem in the project folder (default `Sheet<n>`);
/// `template` a sheet template kept in `scope` (#1283).
pub const NEW_SCHEMATIC: &[Operand] = &[
    optional("profile", OperandKind::Text),
    optional("name", OperandKind::Text),
    optional("template", OperandKind::Text),
    optional("scope", OperandKind::Text),
];
/// The document a command acts on, by id or path. A headless or CLI run names
/// it every time and never falls back to the active one (#2172).
pub const DOCUMENT: &[Operand] = &[required("document", OperandKind::Document)];
/// A sheet edit that takes nothing but the sheet: the one in view, or the one
/// `document` names (a CLI or an agent's edit list).
pub const OPTIONAL_DOCUMENT: &[Operand] = &[optional("document", OperandKind::Document)];
/// A dock panel by its layout key (`messages`, `properties`, ...) and what
/// to do with it: `open`, `close`, `collapse` or `expand` (#2470).
pub const DOCK_PANEL: &[Operand] = &[
    required("panel", OperandKind::Text),
    required("state", OperandKind::Text),
];
/// A save dialog's answer for the named document.
pub const SAVE_DOCUMENT_AS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("overwrite", OperandKind::Bool),
];
/// `resolve`: the uuid to say what it is.
pub const RESOLVE: &[Operand] = &[required("id", OperandKind::Text)];
/// Which documents: the filters `list_documents` and `find` share.
pub const DOCUMENT_FILTERS: &[Operand] = &[
    optional("kind", OperandKind::Text),
    optional("project", OperandKind::Text),
    optional("name", OperandKind::Text),
    optional("dirty", OperandKind::Bool),
];
/// `find`: documents by the shared filters, or elements by what a person
/// reads on them, in one document or a whole project.
pub const FIND: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("kind", OperandKind::Text),
    optional("project", OperandKind::Text),
    optional("name", OperandKind::Text),
    optional("dirty", OperandKind::Bool),
    optional("designator", OperandKind::Text),
    optional("value", OperandKind::Text),
    optional("net", OperandKind::Text),
    optional("text", OperandKind::Text),
];

/// `apply_edits` (#2178): a JSON list of catalog edit commands, applied to the
/// named document as one undo step if its revision is still `expect_revision`.
/// An edit that names another sheet of the project makes the call one group on
/// every sheet it touches; `expect_revisions` then holds each such sheet's
/// revision (a JSON object, document to revision).
pub const APPLY_EDITS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("expect_revision", OperandKind::Text),
    required("edits", OperandKind::Text),
    optional("summary", OperandKind::Text),
    optional("expect_revisions", OperandKind::Text),
];
/// `revert` (#2178): take back the agent step `group` of the named document,
/// while it is that document's newest step. With `allow_older` (#3895) an
/// older step no later step depends on is taken back as a new step. `group`
/// may be a JSON list (#3918): with `allow_older`, those groups are taken
/// back together as one new step. `edits` (#4132), a JSON list of the
/// `step_id`s an `apply_edits` answered, takes back only those edits of the
/// one `group`, as a new step; `with_dependents` takes back too the later
/// edits of the call that use what they made. A group that changed a
/// project's net classes or design rules (#4078) names that project file in
/// `group_documents`: `document` or `documents` names it with the group's
/// sheets and boards, and the group goes back only while it is the newest
/// step there; the older-step, list and `edits` forms refuse it.
pub const REVERT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("group", OperandKind::Text),
    optional("documents", OperandKind::Text),
    optional("allow_older", OperandKind::Bool),
    optional("edits", OperandKind::Text),
    optional("with_dependents", OperandKind::Bool),
];
/// `restore_revisions` (#3894): put the documents of `revisions` (a JSON
/// object, document to revision) back to those revisions as one undo step;
/// `document` is one of them. A document with unsaved changes needs
/// `allow_dirty`. `expect_revisions` (#3931, keyed like `revisions`) holds
/// the revision the caller last saw of any of them; one that moved since
/// refuses the call.
pub const RESTORE_REVISIONS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("revisions", OperandKind::Text),
    optional("allow_dirty", OperandKind::Bool),
    optional("expect_revisions", OperandKind::Text),
];
