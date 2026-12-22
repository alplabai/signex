//! The `code` a command client's `new_pcb_document behind=true` is refused
//! with (#4168): what a client matches on. The rules are in
//! `docs/AGENT_SOCKET.md`, "Making a board".

/// The board's name is taken: a file on disk, or a board open in this app
/// (unsaved or not). Nothing was made, replaced or reused.
pub const BOARD_NAME_TAKEN: &str = "board_name_taken";
