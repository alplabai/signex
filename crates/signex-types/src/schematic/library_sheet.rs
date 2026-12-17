//! A device sheet symbol's link to its library device schematic (#3511). A
//! device sheet is a `.snxsch` file under the `devices/` folder of an open
//! library: read-only, reused across projects, and the source of the sheet
//! symbol's ports. The link rides on `ChildSheet::library_sheet` in
//! `[extras.sheet] child_sheets` and needs `snxsch/1.13`
//! (`docs/FORMAT_VERSIONS.md`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Where a device sheet symbol's child sheet lives in a library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibrarySheetLink {
    /// The name of the library holding the device schematic.
    pub library: String,
    /// The schematic's path inside the library: relative, `/`-separated,
    /// under `devices/` (`devices/buck/buck.snxsch`).
    pub path: String,
    /// The `schematic_id` of the device schematic, so a moved or replaced
    /// file is caught.
    pub sheet_uuid: Uuid,
}
