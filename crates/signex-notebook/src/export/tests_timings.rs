//! Q-N7: an export with a timing block whose source does not read prints
//! the block's greyed last good drawing (from the tab's cache) and its
//! error line, lists the block in the summary, and is not refused.

use super::timings::export_timings;
use super::*;
use crate::PACKAGE_IMPORT;
use crate::timing::{TIMING_SKELETON, TimingCache, block_text, timing_blocks};

const IDENT: &str = "buck-3v3/notebook/design.snxnbk";

/// A broken WaveJSON: `nope` is not a value.
const BROKEN: &str = "{ \"signal\": [ nope ] }";

fn notebook(source: &str) -> NotebookSources {
    NotebookSources::new(
        "design.snxnbk",
        format!("{PACKAGE_IMPORT}\n= Bus\n{}", block_text("bus", source)),
    )
}

fn live(_: &Reference) -> bool {
    true
}

/// The tab's cache after it drew the good source.
fn tab_cache() -> TimingCache {
    let mut cache = TimingCache::default();
    cache.draw(&timing_blocks(&notebook(TIMING_SKELETON)).0, false);
    cache
}

fn export(sources: &NotebookSources, cache: Option<&TimingCache>) -> NotebookExport {
    let options = ExportOptions::default();
    match export_with_cells(sources, &options, IDENT, live, PageCells::default(), cache) {
        Ok(export) => export,
        Err(error) => panic!("the export failed: {error}"),
    }
}

#[test]
fn a_broken_block_prints_its_greyed_last_good_drawing_from_the_tab_cache() {
    let broken = notebook(BROKEN);
    let cache = tab_cache();
    let (page, _) = export_timings(&broken, Some(&cache), false);
    let block = &page.blocks["bus"];
    assert!(block.greyed, "the last good drawing, greyed");
    let svg = block.svg.as_deref().unwrap_or_default();
    assert!(svg.contains("#8c8c8c"), "{svg}");
    assert!(block.error.is_some(), "with its error line");
    let (fresh, _) = export_timings(&broken, None, false);
    assert!(fresh.blocks["bus"].svg.is_none(), "no cache, no drawing");
    let with_cache = export(&broken, Some(&cache));
    let without = export(&broken, None);
    assert_ne!(with_cache.pdf, without.pdf, "the greyed drawing prints");
    assert_eq!(cache.renders(), 1, "the tab's cache is not changed");
}

#[test]
fn the_summary_lists_the_broken_blocks_and_the_export_is_not_refused() {
    let broken = notebook(BROKEN);
    let text = String::from_utf8_lossy(broken.get(broken.main()).unwrap_or_default()).to_string();
    let found = text.lines().position(|l| l.contains("nope"));
    let line = found.expect("the line") + 1;
    let summary = export(&broken, Some(&tab_cache())).summary;
    assert_eq!(summary.broken_timing_blocks.len(), 1);
    let listed = &summary.broken_timing_blocks[0];
    assert_eq!((listed.label.as_str(), listed.line), ("bus", line));
    let message = &listed.message;
    assert!(message.contains("unknown word"), "{message}");
    let good = export(&notebook(TIMING_SKELETON), None).summary;
    assert!(good.broken_timing_blocks.is_empty());
}
