//! The documents a placed part offers (#1301): what its library row lists,
//! plus the symbol's own Datasheet field, as links and local files.

use std::path::{Path, PathBuf};

use signex_library::{ComponentRow, DATASHEET_ASSET_DIR, DatasheetRef, datasheet_asset_path};

/// Where a document lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatasheetLocation {
    /// An `http` or `https` link.
    Url(String),
    /// A PDF pinned into a library: opened only if it is still a real PDF
    /// inside `assets_dir`, the library's datasheet folder.
    Pinned { path: PathBuf, assets_dir: PathBuf },
}

/// One document to offer, with the label the library gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatasheetTarget {
    pub label: String,
    pub location: DatasheetLocation,
}

/// Where a placed part's library row stands.
pub enum PartSource<'a> {
    /// Placed without a library row.
    NoRow,
    /// Stamped with a row that is not readable: its library is closed or
    /// the row is gone.
    RowUnavailable,
    Row {
        row: &'a ComponentRow,
        /// The `.snxlib` file of the row's library.
        library_file: &'a Path,
    },
}

/// The documents to offer for `reference`, the row's primary first, or the
/// advice line to log when there is nothing to open.
pub fn datasheet_targets(
    reference: &str,
    source: PartSource<'_>,
    own_field: &str,
) -> Result<Vec<DatasheetTarget>, String> {
    let mut targets = Vec::new();
    let mut bad_link = false;
    let mut row_listed_none = false;
    match &source {
        PartSource::Row { row, library_file } => {
            for doc in row.documents().into_iter().filter(|d| !d.source.is_empty()) {
                let label = match doc.label.trim() {
                    "" => DEFAULT_LABEL.to_string(),
                    label => label.to_string(),
                };
                match location_of(&doc.source, library_file) {
                    Some(location) => targets.push(DatasheetTarget { label, location }),
                    None => bad_link = true,
                }
            }
            row_listed_none = targets.is_empty() && !bad_link;
        }
        PartSource::NoRow | PartSource::RowUnavailable => {}
    }
    let mut bad_field = false;
    match own_field_target(own_field, &targets) {
        OwnField::Absent => {}
        OwnField::Usable(target) => targets.push(target),
        OwnField::Unusable => bad_field = true,
    }
    if !targets.is_empty() {
        return Ok(targets);
    }
    Err(if bad_link {
        format!("Fix the datasheet link of {reference}: it must start with https:// or http://.")
    } else if bad_field {
        format!("Fix the Datasheet field of {reference}: it must start with https:// or http://.")
    } else if row_listed_none {
        format!("Add a datasheet to the library row of {reference} to open it: the row lists none.")
    } else if matches!(source, PartSource::RowUnavailable) {
        format!("Open the library of {reference} to read its datasheet: its row is not available.")
    } else {
        format!(
            "Place {reference} from a library part to open its datasheet: it has no library row."
        )
    })
}

/// Where `source` lives for the library file `library_file`, or `None`
/// when a link is not `http(s)` or a pinned hash names no file.
pub fn location_of(source: &DatasheetRef, library_file: &Path) -> Option<DatasheetLocation> {
    match source {
        DatasheetRef::Url { url } => web_link(url).map(DatasheetLocation::Url),
        DatasheetRef::HashPinned { hash, .. } => {
            let path = datasheet_asset_path(library_file, hash)?;
            let assets_dir = library_file.parent()?.join(DATASHEET_ASSET_DIR);
            Some(DatasheetLocation::Pinned { path, assets_dir })
        }
    }
}

const DEFAULT_LABEL: &str = "Datasheet";

enum OwnField {
    Absent,
    Usable(DatasheetTarget),
    /// Set, but not a web link; never opened.
    Unusable,
}

/// The symbol's own Datasheet field as a document. The field comes from the
/// sheet file, which is untrusted, so only an `http` or `https` link is
/// taken from it: a path would hand the file to the system launcher.
fn own_field_target(field: &str, listed: &[DatasheetTarget]) -> OwnField {
    let field = field.trim();
    if field.is_empty() || field == "~" {
        return OwnField::Absent;
    }
    let Some(link) = web_link(field) else {
        return OwnField::Unusable;
    };
    let location = DatasheetLocation::Url(link);
    if listed.iter().any(|t| t.location == location) {
        return OwnField::Absent;
    }
    OwnField::Usable(DatasheetTarget {
        label: DEFAULT_LABEL.to_string(),
        location,
    })
}

/// `link` trimmed, when it is an `http` or `https` address: the one kind of
/// link handed to the browser.
pub fn web_link(link: &str) -> Option<String> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")).then(|| link.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::{DatasheetDoc, DatasheetRef};

    fn row(docs: Vec<DatasheetDoc>) -> ComponentRow {
        let mut row = crate::library::component_preview::test_row();
        row.set_documents(docs);
        row
    }

    #[test]
    fn location_of_takes_web_links_and_pinned_hashes_only() {
        let url = DatasheetRef::url("https://x.test/d.pdf");
        assert_eq!(
            location_of(&url, &lib()),
            Some(DatasheetLocation::Url("https://x.test/d.pdf".into()))
        );
        assert_eq!(
            location_of(&DatasheetRef::url("file:///etc/passwd"), &lib()),
            None
        );
        let pinned = DatasheetRef::HashPinned {
            hash: "0".repeat(64),
            filename: "d.pdf".into(),
        };
        assert!(matches!(
            location_of(&pinned, &lib()),
            Some(DatasheetLocation::Pinned { .. })
        ));
    }

    fn lib() -> PathBuf {
        PathBuf::from("/libs/main/main.snxlib")
    }

    fn plan(row: &ComponentRow, own: &str) -> Result<Vec<DatasheetTarget>, String> {
        let file = lib();
        datasheet_targets(
            "R1",
            PartSource::Row {
                row,
                library_file: &file,
            },
            own,
        )
    }

    fn url(label: &str, link: &str) -> DatasheetTarget {
        DatasheetTarget {
            label: label.into(),
            location: DatasheetLocation::Url(link.into()),
        }
    }

    #[test]
    fn a_row_with_one_link_offers_it() {
        let r = row(vec![DatasheetDoc::new(
            "",
            DatasheetRef::url(" https://ti.example/u1.pdf "),
        )]);
        assert_eq!(
            plan(&r, ""),
            Ok(vec![url("Datasheet", "https://ti.example/u1.pdf")])
        );
    }

    #[test]
    fn every_document_is_offered_primary_first() {
        let hash = "a".repeat(64);
        let r = row(vec![
            DatasheetDoc::new("Datasheet", DatasheetRef::url("https://a.example/d.pdf")),
            DatasheetDoc::new(
                "Errata",
                DatasheetRef::hash_pinned(hash.clone(), "errata.pdf"),
            ),
        ]);
        let targets = plan(&r, "").unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0], url("Datasheet", "https://a.example/d.pdf"));
        assert_eq!(targets[1].label, "Errata");
        assert_eq!(
            targets[1].location,
            DatasheetLocation::Pinned {
                path: PathBuf::from("/libs/main").join(format!("assets/datasheets/{hash}.pdf")),
                assets_dir: PathBuf::from("/libs/main/assets/datasheets"),
            }
        );
    }

    #[test]
    fn empty_slots_are_skipped() {
        let r = row(vec![
            DatasheetDoc::new("", DatasheetRef::default()),
            DatasheetDoc::new("Spec", DatasheetRef::url("http://a.example/s.pdf")),
        ]);
        assert_eq!(
            plan(&r, ""),
            Ok(vec![url("Spec", "http://a.example/s.pdf")])
        );
    }

    #[test]
    fn a_row_without_a_datasheet_says_how_to_add_one() {
        let r = row(vec![]);
        let advice = plan(&r, "").unwrap_err();
        assert!(
            advice.starts_with("Add a datasheet to the library row of R1"),
            "{advice}"
        );
        assert!(advice.len() <= 157, "{advice}");
    }

    #[test]
    fn a_part_without_a_row_says_to_link_one() {
        let advice = datasheet_targets("R1", PartSource::NoRow, "").unwrap_err();
        assert!(
            advice.starts_with("Place R1 from a library part"),
            "{advice}"
        );
        assert!(advice.len() <= 157, "{advice}");
    }

    #[test]
    fn a_row_that_cannot_be_read_says_to_open_its_library() {
        let advice = datasheet_targets("R1", PartSource::RowUnavailable, "").unwrap_err();
        assert!(advice.starts_with("Open the library of R1"), "{advice}");
        assert!(advice.len() <= 157, "{advice}");
    }

    #[test]
    fn the_symbols_own_datasheet_field_is_a_fallback_without_a_row() {
        assert_eq!(
            datasheet_targets("R1", PartSource::NoRow, " https://x.example/r.pdf "),
            Ok(vec![url("Datasheet", "https://x.example/r.pdf")])
        );
    }

    #[test]
    fn a_field_equal_to_a_row_document_is_not_offered_twice() {
        let r = row(vec![DatasheetDoc::new(
            "",
            DatasheetRef::url("https://a.example/d.pdf"),
        )]);
        assert_eq!(plan(&r, "https://a.example/d.pdf").unwrap().len(), 1);
    }

    #[test]
    fn a_row_link_that_is_not_http_is_refused() {
        for bad in ["javascript:alert(1)", "file:///etc/passwd", "ftp://x/y.pdf"] {
            let r = row(vec![DatasheetDoc::new("", DatasheetRef::url(bad))]);
            let advice = plan(&r, "").unwrap_err();
            assert!(
                advice.starts_with("Fix the datasheet link of R1"),
                "{bad}: {advice}"
            );
        }
    }

    #[test]
    fn the_free_form_field_takes_web_links_only() {
        // `.snxsch` content is untrusted: a path, a script, a UNC share and
        // a file: or javascript: link are all refused, none is ever offered.
        for bad in [
            "/Applications/Evil.command",
            "C:\\Users\\x\\evil.exe",
            "\\\\attacker\\share\\a.pdf",
            "/docs/r1.pdf",
            "relative/d.pdf",
            "file:///etc/passwd",
            "javascript:alert(1)",
        ] {
            let advice = datasheet_targets("R1", PartSource::NoRow, bad).unwrap_err();
            assert!(
                advice.starts_with("Fix the Datasheet field of R1"),
                "{bad}: {advice}"
            );
            assert!(advice.len() <= 157, "{advice}");
        }
    }
}
