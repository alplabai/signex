//! Where a block named from the schematic lands in a notebook file (mockup
//! row 197): a Notebook badge or Design notes names a block by its line,
//! and the file may have changed since that line was read. The block on
//! the line is taken while it is still the same block; else the block with
//! the same id, else the one of the same kind and title. See
//! `docs/NOTEBOOK_ANNOTATIONS.md`, "From the schematic to the notebook".

use crate::annotation::{Annotation, AnnotationKind};
use crate::id::BlockId;
use crate::scan::scan;

/// A block as the schematic last read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSought {
    pub kind: AnnotationKind,
    /// The typed id (`DEC-001`); a block written without one has none.
    pub id: Option<BlockId>,
    pub title: String,
    /// The 1-based line of the file it started on.
    pub line: u32,
}

impl BlockSought {
    /// The block `annotation` as it is now.
    pub fn of(annotation: &Annotation) -> Self {
        Self {
            kind: annotation.kind,
            id: annotation.id.clone(),
            title: annotation.title.clone(),
            line: annotation.line,
        }
    }

    /// Whether `annotation` is this block: the same id when both have one,
    /// else the same kind and title.
    fn is(&self, annotation: &Annotation) -> bool {
        match (&self.id, &annotation.id) {
            (Some(sought), Some(found)) => sought == found,
            (None, None) => annotation.kind == self.kind && annotation.title == self.title,
            _ => false,
        }
    }
}

/// The lines a block spans in its file, 1-based, first and last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockLines {
    pub first: u32,
    pub last: u32,
}

/// Where `sought` is in `text`, a whole notebook file (header included):
/// the block on its line while it is still the same block, else the block
/// with its id, else the block of its kind and title; `None` when the file
/// has none of these.
pub fn find_block(text: &str, sought: &BlockSought) -> Option<BlockLines> {
    let (blocks, _) = scan(text);
    let on_its_line = blocks
        .iter()
        .find(|block| block.line == sought.line && sought.is(block));
    let by_id = || {
        let id = sought.id.as_ref()?;
        blocks.iter().find(|block| block.id.as_ref() == Some(id))
    };
    let by_title = || {
        blocks
            .iter()
            .find(|block| block.kind == sought.kind && block.title == sought.title)
    };
    let found = on_its_line.or_else(by_id).or_else(by_title)?;
    Some(lines_of(text, found))
}

/// The first and last line of `block` in `text`.
fn lines_of(text: &str, block: &Annotation) -> BlockLines {
    let spanned = text.get(block.span.clone()).unwrap_or_default();
    let breaks = spanned.trim_end_matches('\n').matches('\n').count();
    let breaks = u32::try_from(breaks).unwrap_or(u32::MAX);
    BlockLines {
        first: block.line,
        last: block.line.saturating_add(breaks),
    }
}
