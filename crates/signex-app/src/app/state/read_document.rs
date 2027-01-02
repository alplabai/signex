//! What an open says of a file that is not there, and which symbol and
//! footprint files open: one that holds none does not. Rules over what a
//! worker read (`document_read.rs`, `tree_symbol_read.rs`).

use std::path::Path;

use signex_library::{FootprintFile, SymbolFile};

use crate::app::document_read::{LoadedDocument, OpenFailure, ReadJob};

impl ReadJob {
    /// What this open says of a file that is not there; `None` when it is a
    /// failed read like any other.
    pub(crate) fn missing(&self, path: &Path) -> Option<OpenFailure> {
        match self {
            Self::TreeSchematic { .. }
            | Self::TreePcb { .. }
            | Self::Footprint { from_tree: true } => Some(tree_file_missing(path)),
            Self::ChildSchematic { .. } => Some(OpenFailure::Missing(format!(
                "Child-sheet file not found: {}",
                path.display()
            ))),
            Self::DirectSymbol | Self::Footprint { from_tree: false } => None,
        }
    }
}

/// What a project tree open says of a file that is not there.
pub(crate) fn tree_file_missing(path: &Path) -> OpenFailure {
    OpenFailure::LogOnly(format!(
        "project tree file does not exist: {}",
        path.display()
    ))
}

/// The symbol container `bytes`, read from `path`, as an open document.
pub(crate) fn parse_symbol(path: &Path, bytes: &[u8]) -> Result<LoadedDocument, OpenFailure> {
    let card = |why: String| OpenFailure::Card(why);
    // v0.18.4 — auto-detect TOML vs legacy JSON.
    let (file, repairs) = SymbolFile::from_bytes_repairing(bytes)
        .map_err(|e| card(format!("could not parse {}: {e}", path.display())))?;
    // Reported, not ignored: a container that decodes but holds nothing is a
    // different problem from a corrupt one (#532).
    if file.symbols.is_empty() {
        return Err(card(format!("{} contains no symbols", path.display())));
    }
    Ok(LoadedDocument::Symbol {
        file: Box::new(file),
        repairs,
    })
}

/// The footprint container `text`, read from `path`, as an open document.
pub(crate) fn parse_footprint(path: &Path, text: &str) -> Result<LoadedDocument, OpenFailure> {
    let card = |why: String| OpenFailure::Card(why);
    let file = FootprintFile::from_toml_str(text)
        .map_err(|e| card(format!("could not parse {}: {e}", path.display())))?;
    if file.footprints.is_empty() {
        return Err(card(format!("{} contains no footprints", path.display())));
    }
    Ok(LoadedDocument::Footprint(Box::new(file)))
}

#[cfg(test)]
mod tests {
    use signex_library::{Footprint, Symbol};

    use super::*;

    /// Only a canvas descent offers to make the sheet (#1275), and only a
    /// tree row is said in the tree's words.
    #[test]
    fn a_missing_file_is_said_as_the_open_that_asked_for_it() {
        let path = Path::new("/w/a.snxsch");
        let title = || "a".to_string();
        let in_tree = Some(tree_file_missing(path));
        for job in [
            ReadJob::TreeSchematic { title: title() },
            ReadJob::TreePcb { title: title() },
            ReadJob::Footprint { from_tree: true },
        ] {
            assert_eq!(job.missing(path), in_tree, "{job:?}");
        }
        let child = ReadJob::ChildSchematic { title: title() };
        assert!(matches!(child.missing(path), Some(OpenFailure::Missing(_))));
        for job in [
            ReadJob::DirectSymbol,
            ReadJob::Footprint { from_tree: false },
        ] {
            assert_eq!(job.missing(path), None, "{job:?}");
        }
    }

    fn card(opened: Result<LoadedDocument, OpenFailure>) -> String {
        match opened {
            Err(OpenFailure::Card(why)) => why,
            other => panic!("not refused on a card: {other:?}"),
        }
    }

    /// A file that holds nothing and one that does not parse are two
    /// reasons.
    #[test]
    fn a_container_that_holds_nothing_does_not_open() {
        let path = Path::new("/w/a.snxsym");
        let mut symbols = SymbolFile::from_symbol(Symbol::empty("A"));
        let text = symbols.to_toml_string().expect("writes");
        assert!(parse_symbol(path, text.as_bytes()).is_ok());
        symbols.symbols.clear();
        let text = symbols.to_toml_string().expect("writes");
        let why = card(parse_symbol(path, text.as_bytes()));
        assert_eq!(why, "/w/a.snxsym contains no symbols");

        let mut footprints = FootprintFile::from_footprint(Footprint::empty("A"));
        footprints.footprints.clear();
        let text = footprints.to_toml_string().expect("writes");
        let why = card(parse_footprint(path, &text));
        assert_eq!(why, "/w/a.snxsym contains no footprints");

        for why in [
            card(parse_symbol(path, b"= no toml")),
            card(parse_footprint(path, "= no toml")),
        ] {
            assert!(why.starts_with("could not parse /w/a.snxsym: "), "{why}");
        }
    }
}
