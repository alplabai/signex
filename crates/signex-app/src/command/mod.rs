//! Command surfaces that do not belong to one input path: the catalog as the
//! app reads it, shared by the keymap, the menus, the palette, the agent
//! socket and the command-line tool.

pub mod catalog;

/// Why `resolve` answers an id as unknown (#4067). The command-line tool
/// answers an id of a document outside its folders with the same words, so
/// the two cannot be told apart.
pub const UNKNOWN_ID_REASON: &str =
    "no open document, and no sheet of an open project, has an object or a document with this id";
