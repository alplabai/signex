//! The blocking half of a block diagram export: read the `.snxblk`, draw
//! it, write the SVG or PDF crash-safely. A PDF prints the pages asked for
//! (the diagram, the power tree, the budget table) on the paper asked for.
//! Plain data in and out, no `Signex` state, run on the blocking pool; the
//! result goes back to `update` as a message.

use std::path::{Path, PathBuf};

use signex_output::{
    BlockDiagramFormat, BlockDiagramLook, BlockDiagramPage, BlockDiagramPdfOptions,
    BlockDiagramPdfText, block_diagram_drawing, block_diagram_pdf_pages, block_diagram_svg,
};
use signex_types::block_diagram::read_block_diagram;

use super::power_pages::{PowerPageWords, budget_table, power_tree_table};
use crate::app::core::block_diagram_export_vocab::ExportPage;
use crate::app::core::power_tree_read::PowerTreeRead;

/// The largest diagram an export reads: far past any real one, so a stray
/// pick of a huge file is refused instead of read into memory.
const MAX_DIAGRAM_BYTES: u64 = 64 * 1024 * 1024;

/// One export: which diagram, where to, and how it looks.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportJob {
    pub diagram: PathBuf,
    pub path: PathBuf,
    pub format: BlockDiagramFormat,
    pub look: BlockDiagramLook,
    /// The paper, orientation and title block of a PDF.
    pub pdf: BlockDiagramPdfOptions,
    /// The PDF title block's words, in the user's language.
    pub text: BlockDiagramPdfText,
    /// The PDF's pages in print order; an SVG is the diagram only.
    pub pages: Vec<ExportPage>,
    /// The power tree pages' words.
    pub words: PowerPageWords,
}

impl ExportJob {
    /// Whether a page needs the project's power tree.
    pub fn needs_power_tree(&self) -> bool {
        self.pages
            .iter()
            .any(|page| matches!(page, ExportPage::PowerTree | ExportPage::Budget))
    }
}

/// What a written export holds, for the Messages line and the answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Exported {
    pub blocks: usize,
    pub connections: usize,
    pub groups: usize,
    /// Bytes written.
    pub bytes: usize,
    /// The diagram's extent, diagram mm: `[min x, min y, max x, max y]`.
    pub extent_mm: [f64; 4],
    /// Page mm per diagram mm on the PDF page; `None` for SVG (1:1).
    pub scale: Option<f64>,
    /// Characters no bundled font covers (PDF only), sorted and unique.
    pub uncovered_chars: Vec<char>,
    /// The diagram is from a newer minor and opens read-only; it still
    /// exports.
    pub read_only: bool,
    /// Pages written: 1 for an SVG.
    pub page_count: usize,
}

/// Run `job`, with the power tree its pages need (read on this worker
/// before): the reason text when nothing was written.
pub fn run(
    job: &ExportJob,
    power: Option<Result<PowerTreeRead, String>>,
) -> Result<Exported, String> {
    let size = std::fs::metadata(&job.diagram)
        .map_err(|e| e.to_string())?
        .len();
    if size > MAX_DIAGRAM_BYTES {
        return Err(format!(
            "the file is {size} bytes, more than the {MAX_DIAGRAM_BYTES} an export reads"
        ));
    }
    let read = read_block_diagram(&job.diagram).map_err(|e| e.to_string())?;
    let diagram = &read.diagram;
    let drawing = block_diagram_drawing(diagram, &job.look);
    let (bytes, scale, uncovered_chars, page_count) = match job.format {
        BlockDiagramFormat::Svg => {
            let svg = block_diagram_svg(&drawing).into_bytes();
            (svg, None, Vec::new(), 1)
        }
        BlockDiagramFormat::Pdf => {
            let tree = match power {
                Some(read) => Some(read.map_err(|why| format!("the power tree: {why}"))?),
                None => None,
            };
            let tables: Vec<_> = job
                .pages
                .iter()
                .filter_map(|page| match (page, tree.as_ref()) {
                    (ExportPage::PowerTree, Some(t)) => Some(power_tree_table(t, &job.words)),
                    (ExportPage::Budget, Some(t)) => Some(budget_table(t, &job.words)),
                    _ => None,
                })
                .collect();
            let mut next_table = tables.iter();
            let pages: Vec<BlockDiagramPage<'_>> = job
                .pages
                .iter()
                .filter_map(|page| match page {
                    ExportPage::Blocks => Some(BlockDiagramPage::Diagram(&drawing)),
                    _ => next_table.next().map(BlockDiagramPage::Table),
                })
                .collect();
            let out =
                block_diagram_pdf_pages(&pages, &job.pdf, &job.text).map_err(|e| e.to_string())?;
            (
                out.bytes,
                Some(out.scale),
                out.uncovered_chars,
                out.page_count,
            )
        }
    };
    signex_types::atomic_io::atomic_write(&job.path, &bytes).map_err(|e| e.to_string())?;
    Ok(Exported {
        blocks: diagram.blocks.len(),
        connections: diagram.connections.len(),
        groups: diagram.groups.len(),
        bytes: bytes.len(),
        extent_mm: [drawing.min.x, drawing.min.y, drawing.max.x, drawing.max.y],
        scale,
        uncovered_chars,
        read_only: read.is_read_only(),
        page_count,
    })
}

/// Whether `path` names a block diagram file by its extension, any case.
pub fn is_block_diagram(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case(signex_types::block_diagram::BLOCK_DIAGRAM_EXTENSION)
        })
}
