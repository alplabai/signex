//! The Graphite list box of a dialog body, drawn by the kit
//! (`kit::list_box`): bordered rows with hairline rules between them, a
//! group heading per section, the kind code a row leads with (as a key cap
//! or as a file tile) and the soft "newer" pill. This module names the
//! codes and counts from the catalog.

use std::path::Path;

use iced::Element;
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use crate::app::file_extension::has_extension;
use crate::kit::list_box as kit_list;

/// Minimum height of a list row (30 px at the 12 px base).
pub(crate) const LIST_ROW_H: f32 = kit_list::ROW_HEIGHT;
/// Minimum height of a row that leads with a file tile (40 px).
pub(crate) const LIST_TILE_ROW_H: f32 = kit_list::TILE_ROW_HEIGHT;
/// Height of a group heading (24 px). Only the tests read it since the
/// list moved onto `kit::list_box`.
#[cfg(test)]
pub(crate) const LIST_GROUP_H: f32 = kit_list::GROUP_HEIGHT;
/// Width of the file tile (30 px).
pub(super) const TILE_W: f32 = kit_list::TILE_WIDTH;

/// The kind code of the document at `path`, by extension, as its tab shows
/// it: SCH, PCB, SYM, FPT, PRJ, OUT (an Export Job) or LIB (a library,
/// DECISIONS 2026-11-24). `None` for any other file.
pub(super) fn kind_code(path: &Path) -> Option<MessageId> {
    [
        ("snxsch", ids::PANELS_TAB_KIND_SCHEMATIC),
        ("snxpcb", ids::PANELS_TAB_KIND_PCB),
        ("snxsym", ids::PANELS_TAB_KIND_SYMBOL),
        ("snxfpt", ids::PANELS_TAB_KIND_FOOTPRINT),
        ("snxprj", ids::PANELS_TAB_KIND_PROJECT),
        ("snxout", ids::PANELS_TAB_KIND_OUTPUT_JOB),
        ("snxlib", ids::PANELS_TAB_KIND_LIBRARY),
    ]
    .into_iter()
    .find(|(ext, _)| has_extension(path, ext))
    .map(|(_, code)| code)
}

/// A kind code as a key cap: sunken fill, hairline border, mono ink3.
pub(super) fn kind_cap<'a, M: 'a>(
    i18n: &I18n,
    code: MessageId,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    kit_list::kind_cap(theme_tokens, t!(i18n, code))
}

/// A kind code as a file tile: a small sunken page with the code at its foot.
pub(super) fn kind_tile<'a, M: 'a>(
    i18n: &I18n,
    code: MessageId,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    kit_list::kind_tile(theme_tokens, t!(i18n, code))
}

/// The neutral status pill that marks the newer of two versions.
pub(super) fn status_pill<'a, M: 'a>(
    label: impl Into<Label<'a>>,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    kit_list::status_pill(theme_tokens, label)
}

/// One list row: `cells` side by side, centred, at least `min_height` tall.
pub(super) fn list_row<'a, M: 'a>(cells: Vec<Element<'a, M>>, min_height: f32) -> Element<'a, M> {
    kit_list::list_row(cells, min_height)
}

/// A group heading: the uppercase `title` on the sunken fill, its row count
/// at the right in mono.
pub(super) fn group_header<'a, M: 'a>(
    i18n: &I18n,
    title: &str,
    count: usize,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    kit_list::group_header(
        theme_tokens,
        UserText::new(i18n.upper_for_display(title)),
        UserText::new(i18n.count(count as i64)),
    )
}

/// The bordered list box holding `items` with a rule between each two; it
/// scrolls when the rows outgrow the height it is given.
pub(super) fn list_box<'a, M: 'a>(
    items: Vec<Element<'a, M>>,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    kit_list::list_box(theme_tokens, items)
}

/// Height of a list box of `groups` headings and `rows` rows of
/// `row_height`, rules and border included.
pub(crate) fn list_box_height(groups: usize, rows: usize, row_height: f32) -> f32 {
    kit_list::height(groups, rows, row_height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::HAIRLINE;

    /// Each document kind gets the code its tab shows; other files none.
    #[test]
    fn kind_codes_follow_the_extension() {
        let code = |p: &str| kind_code(Path::new(p));
        assert_eq!(code("a.snxsch"), Some(ids::PANELS_TAB_KIND_SCHEMATIC));
        assert_eq!(code("B.SNXPCB"), Some(ids::PANELS_TAB_KIND_PCB));
        assert_eq!(code("lib/s.snxsym"), Some(ids::PANELS_TAB_KIND_SYMBOL));
        assert_eq!(code("lib/f.snxfpt"), Some(ids::PANELS_TAB_KIND_FOOTPRINT));
        assert_eq!(code("p.snxprj"), Some(ids::PANELS_TAB_KIND_PROJECT));
        assert_eq!(
            code("libs/Stock.SNXLIB"),
            Some(ids::PANELS_TAB_KIND_LIBRARY)
        );
        assert_eq!(code("notes.txt"), None);
        let en = I18n::en_us();
        let shown: Vec<String> = [
            "a.snxsch", "b.snxpcb", "s.snxsym", "f.snxfpt", "p.snxprj", "l.snxlib",
        ]
        .iter()
        .filter_map(|p| code(p))
        .map(|id| en.message_plain(id, &[]))
        .collect();
        assert_eq!(shown, ["SCH", "PCB", "SYM", "FPT", "PRJ", "LIB"]);
    }

    /// An Export Job (`.snxout`) leads with OUT, as on its tab (mockup row
    /// 16, OUT fab.snxout).
    #[test]
    fn an_export_job_reads_out() {
        let code = kind_code(Path::new("hw/fab.snxout"));
        assert_eq!(code, Some(ids::PANELS_TAB_KIND_OUTPUT_JOB));
        assert_eq!(kind_code(Path::new("FAB.SNXOUT")), code);
        let shown = code.map(|id| I18n::en_us().message_plain(id, &[]));
        assert_eq!(shown.as_deref(), Some("OUT"));
    }

    /// The box height counts headings, rows, the rules between them and the
    /// border.
    #[test]
    fn the_list_box_height_counts_rules_and_border() {
        assert_eq!(list_box_height(0, 0, LIST_ROW_H), 2.0 * HAIRLINE);
        assert_eq!(
            list_box_height(1, 2, LIST_ROW_H),
            LIST_GROUP_H + 2.0 * LIST_ROW_H + 4.0 * HAIRLINE
        );
    }
}
