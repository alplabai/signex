//! Drawing the timing blocks of a compile, each only when its source
//! changed. A block whose source no longer reads keeps its last good
//! drawing, greyed, with the error under it (Q-N7). The cache is part of
//! the caller's model and is never written to disk.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry as Slot;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use signex_wavedrom::{DiagramKind, Error, RenderOptions, Rendered, Warning};

use super::TimingBlock;
use super::page::{PageTiming, PageTimings, TimingDrawing, TimingError, TimingKind, TimingWarning};
use super::theme::{greyed_theme, page_theme};

/// The drawings of the timing blocks, by label.
#[derive(Debug, Clone, Default)]
pub struct TimingCache {
    entries: BTreeMap<String, Entry>,
    renders: u64,
}

#[derive(Debug, Clone)]
struct Entry {
    source_hash: [u8; 32],
    drawn: Drawn,
    /// The newest source of the block that read, for the greyed drawing.
    last_good: Option<Arc<str>>,
}

/// One block drawn, its problems placed in its source; they are placed in
/// the file when the page is built, so a block that moved keeps its entry.
#[derive(Debug, Clone)]
struct Drawn {
    kind: TimingKind,
    svg: Option<Arc<str>>,
    greyed: bool,
    facts: String,
    error: Option<Error>,
    warnings: Vec<Warning>,
}

impl TimingCache {
    /// Draw `blocks` for a page: a block whose source and label are the
    /// ones drawn last time is not drawn again. Entries of blocks no longer
    /// there are dropped.
    pub fn draw(&mut self, blocks: &[TimingBlock], print_source: bool) -> TimingDrawing {
        self.entries
            .retain(|label, _| blocks.iter().any(|block| &block.label == label));
        let mut drawing = TimingDrawing {
            page: PageTimings {
                print_source,
                blocks: BTreeMap::new(),
            },
            ..TimingDrawing::default()
        };
        for block in blocks {
            let entry = self.entry(block);
            add(&mut drawing, block, &entry.drawn);
        }
        drawing
    }

    /// How many times a block was drawn since the cache was made.
    pub fn renders(&self) -> u64 {
        self.renders
    }

    fn entry(&mut self, block: &TimingBlock) -> &Entry {
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&Sha256::digest(block.source.as_bytes()));
        let renders = &mut self.renders;
        match self.entries.entry(block.label.clone()) {
            Slot::Occupied(slot) if slot.get().source_hash == hash => slot.into_mut(),
            Slot::Occupied(mut slot) => {
                let last_good = slot.get_mut().last_good.take();
                *slot.get_mut() = drawn_entry(&block.source, hash, last_good, renders);
                slot.into_mut()
            }
            Slot::Vacant(slot) => slot.insert(drawn_entry(&block.source, hash, None, renders)),
        }
    }
}

/// Draw `blocks` with a cache of their own: the PDF export and any compile
/// that keeps none.
pub fn draw_timings(blocks: &[TimingBlock], print_source: bool) -> TimingDrawing {
    TimingCache::default().draw(blocks, print_source)
}

fn drawn_entry(
    source: &str,
    source_hash: [u8; 32],
    last_good: Option<Arc<str>>,
    renders: &mut u64,
) -> Entry {
    *renders += 1;
    let options = RenderOptions::default();
    let error = match signex_wavedrom::render(source, &page_theme(), &options) {
        Ok(rendered) => {
            return Entry {
                source_hash,
                drawn: drawn_from(&rendered, false, None),
                last_good: Some(Arc::from(source)),
            };
        }
        Err(error) => error,
    };
    let grey = greyed_theme();
    let greyed = last_good
        .as_deref()
        .and_then(|good| signex_wavedrom::render(good, &grey, &options).ok());
    let drawn = match greyed {
        Some(rendered) => drawn_from(&rendered, true, Some(error)),
        None => Drawn {
            kind: TimingKind::Timing,
            svg: None,
            greyed: false,
            facts: String::new(),
            error: Some(error),
            warnings: Vec::new(),
        },
    };
    Entry {
        source_hash,
        drawn,
        last_good,
    }
}

/// `rendered` as drawn; a greyed drawing's warnings are about an older
/// source, so they are left out.
fn drawn_from(rendered: &Rendered, greyed: bool, error: Option<Error>) -> Drawn {
    let kind = match rendered.kind {
        DiagramKind::Reg => TimingKind::Register,
        _ => TimingKind::Timing,
    };
    let facts = match kind {
        TimingKind::Register => String::new(),
        TimingKind::Timing => {
            let drawn = &rendered.lanes;
            let lanes = drawn.iter().filter(|l| !l.name.is_empty()).count();
            if lanes == 1 {
                "1 lane".to_string()
            } else {
                format!("{lanes} lanes")
            }
        }
    };
    Drawn {
        kind,
        svg: Some(Arc::from(rendered.svg.as_str())),
        greyed,
        facts,
        error,
        warnings: if greyed {
            Vec::new()
        } else {
            rendered.warnings.clone()
        },
    }
}

/// `drawn` placed in `block`'s file and added to `drawing`.
fn add(drawing: &mut TimingDrawing, block: &TimingBlock, drawn: &Drawn) {
    let error = drawn.error.as_ref().map(|error| {
        let (line, column) = block.file_position(error.span.start);
        TimingError {
            file: block.file.clone(),
            label: block.label.clone(),
            line,
            column,
            kind: error.kind.clone(),
        }
    });
    let page = PageTiming {
        kind: drawn.kind,
        svg: drawn.svg.clone(),
        greyed: drawn.greyed,
        error: error
            .as_ref()
            .map(|e| format!("line {}, column {}: {}", e.line, e.column, e.kind)),
        error_line: error.as_ref().map(|e| e.line),
        facts: drawn.facts.clone(),
    };
    drawing.page.blocks.insert(block.label.clone(), page);
    drawing.errors.extend(error);
    drawing
        .warnings
        .extend(drawn.warnings.iter().map(|warning| {
            let (line, column) = block.file_position(warning.span.start);
            TimingWarning {
                file: block.file.clone(),
                label: block.label.clone(),
                line,
                column,
                kind: warning.kind.clone(),
            }
        }));
}
