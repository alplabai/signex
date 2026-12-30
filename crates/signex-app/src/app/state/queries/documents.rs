//! `list_documents`: which documents exist, and the filter `find_items`
//! shares with it.

use signex_commands::reply::{DocumentList, DocumentRow, reply_data};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer, flag, text};
use crate::app::document_ids::{DocumentEntry, DocumentKind};

/// Which documents a listing keeps: every filter given must hold.
pub(super) struct DocumentFilter {
    kind: Option<DocumentKind>,
    project: Option<String>,
    name: Option<String>,
    dirty: Option<bool>,
}

impl DocumentFilter {
    /// The filters in `operands`; a `kind` that is no document kind is
    /// refused.
    pub(super) fn from_operands(operands: &OperandValues) -> Result<Self, String> {
        let kind = match text(operands, "kind") {
            None => None,
            Some(given) => Some(DocumentKind::parse(given).ok_or_else(|| {
                let kinds: Vec<&str> = DocumentKind::ALL.iter().map(|k| k.as_str()).collect();
                format!("`{given}` is not a document kind ({})", kinds.join(", "))
            })?),
        };
        Ok(Self {
            kind,
            project: text(operands, "project").map(str::to_lowercase),
            name: text(operands, "name").map(str::to_lowercase),
            dirty: flag(operands, "dirty"),
        })
    }

    pub(super) fn matches(&self, entry: &DocumentEntry) -> bool {
        self.kind.is_none_or(|kind| entry.kind == kind)
            && self.dirty.is_none_or(|dirty| entry.dirty == dirty)
            && self
                .name
                .as_ref()
                .is_none_or(|name| entry.name.to_lowercase().contains(name))
            && self.project.as_ref().is_none_or(|wanted| {
                entry.project.as_ref().is_some_and(|project| {
                    project.name.to_lowercase() == *wanted
                        || project.path.display().to_string().to_lowercase() == *wanted
                        || project.id.is_some_and(|id| id.to_string() == *wanted)
                })
            })
    }
}

pub(super) fn list_documents(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let filter = DocumentFilter::from_operands(operands)?;
    let documents: Vec<DocumentRow> = docs
        .document_entries(call)
        .iter()
        .filter(|entry| filter.matches(entry))
        .map(DocumentEntry::row)
        .collect();
    let listed = DocumentList {
        count: documents.len(),
        documents,
    };
    Ok(reply_data(&listed)?.into())
}
