//! Pins that stand for several pads (#4424): a pin's `number` lists them as
//! written (`1,10`, `A6, B6`). Rules: docs/LIBRARY_FORMAT.md, 3.2, "Pins
//! with several pads".

use super::SymbolFile;

/// Written when any pin of the file lists several pads. A build that reads up
/// to v6 would take the list for one pad that no footprint has, so it refuses
/// the file by name rather than open it and leave the pads off their net.
/// Trunk's next free token; final number at merge.
pub(super) const SYMBOL_FILE_FORMAT_TOKEN_V7: &str = "snxsym/v7";

/// Whether any pin of `file` lists several pads.
pub(super) fn file_has_pad_lists(file: &SymbolFile) -> bool {
    file.symbols
        .iter()
        .flat_map(|s| &s.pins)
        .any(|pin| signex_types::schematic::pad_list(&pin.number).is_some())
}
