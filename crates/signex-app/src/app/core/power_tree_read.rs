//! The result of one power tree run: what `query_power_tree` answers and what
//! `export_block_diagram` prints on its power tree and budget pages. Pure
//! data; the run itself is `app::power_tree`.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_net::SheetKey;
use signex_net::power_tree::{PowerTopology, PowerTree};

/// One power tree run: the parts on the power nets and the tree built from
/// them, for one variant.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerTreeRead {
    /// The variant read; `None` is Base.
    pub variant: Option<String>,
    pub topology: PowerTopology,
    pub tree: PowerTree,
    /// What the run could not read, in its own words.
    pub warnings: Vec<String>,
    /// Each sheet's file, where a click on a part goes.
    pub sheet_paths: HashMap<SheetKey, PathBuf>,
}
