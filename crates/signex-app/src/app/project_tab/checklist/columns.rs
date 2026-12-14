//! How the checklist fits its width (#3939): which table columns it shows,
//! how wide Linked to is, and how many stage cards share a line. Pure: the
//! view reads the tab's width from
//! `responsive` (as the notebook tab's pane fold and the Command Log's
//! columns do) and asks here. Rules: `docs/DESIGN_CHECKLIST.md`, "A narrow
//! window".

use super::super::table::{SP, TS};
use crate::kit::tab_faces;

/// Width of the State column (92 px, as drawn).
pub(super) const STATE_W: f32 = TS.body * 23.0 / 3.0;
/// Width of the Owner column (112 px).
pub(super) const OWNER_W: f32 = TS.body * 28.0 / 3.0;
/// Width of the Linked to column (252 px).
const LINK_W: f32 = TS.body * 21.0;
/// Width of the Updated column (80 px, a whole date).
pub(super) const UPDATED_W: f32 = TS.body * 20.0 / 3.0;
/// The least the Item column gets before Linked to narrows (144 px): a
/// template title on two lines at most.
const ITEM_MIN: f32 = TS.body * 12.0;
/// The least Linked to narrows to (96 px); its words, pill and Mark done
/// then take a line each.
const LINK_MIN: f32 = TS.body * 8.0;
/// The least a stage card gets (168 px): four share an 800 px window.
pub(super) const CARD_MIN: f32 = TS.body * 14.0;
/// Less than this over the width is float rounding.
const ROUNDING: f32 = 0.5;

/// What the table shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Columns {
    pub(super) owner: bool,
    pub(super) updated: bool,
    /// Width of Linked to.
    pub(super) link: f32,
}

impl Columns {
    /// Does Linked to have less than its drawn width, so its parts wrap?
    pub(super) fn is_link_narrow(&self) -> bool {
        self.link + ROUNDING < LINK_W
    }
}

/// The table's width inside the page's padding, for a tab body `width`
/// wide with the item pane (`pane` wide) open or not.
pub(super) fn table_width(width: f32, pane: Option<f32>) -> f32 {
    let pad = tab_faces::tab_page_pad();
    width - pane.unwrap_or(0.0) - pad.left - pad.right
}

/// The columns for a table `table` wide. Every column while Item keeps
/// [`ITEM_MIN`]; short of that Owner leaves first (the item pane shows it,
/// and it is the wider), then Updated; then Linked to narrows to its least.
/// State and Linked to always stay.
pub(super) fn columns(table: f32) -> Columns {
    let row = table - 2.0 * SP.l;
    for (owner, updated) in [(true, true), (false, true), (false, false)] {
        let mut taken = STATE_W + LINK_W + 2.0 * SP.m;
        if owner {
            taken += OWNER_W + SP.m;
        }
        if updated {
            taken += UPDATED_W + SP.m;
        }
        if row - taken + ROUNDING >= ITEM_MIN {
            return Columns {
                owner,
                updated,
                link: LINK_W,
            };
        }
    }
    let link = (row - STATE_W - ITEM_MIN - 2.0 * SP.m).clamp(LINK_MIN, LINK_W);
    Columns {
        owner: false,
        updated: false,
        link,
    }
}

/// The rounding `FitRow` allows when it decides how many cards share a
/// line; [`cards_per_line`] must not allow more, or it would ask for four
/// where `FitRow` fits only three.
const FIT_ROW_ROUNDING: f32 = 0.01;

/// The most stage cards on a line of a table `table` wide: all four while
/// they fit at [`CARD_MIN`], else two, so they never split three and one.
pub(super) fn cards_per_line(table: f32) -> usize {
    let four = 4.0 * CARD_MIN + 3.0 * SP.m;
    if table + FIT_ROW_ROUNDING >= four {
        4
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The item pane's width.
    const PANE: Option<f32> = Some(super::super::detail::PANE_W);

    #[test]
    fn a_wide_table_shows_every_column_at_its_drawn_width() {
        for pane in [None, PANE] {
            let shown = columns(table_width(1600.0, pane));
            assert!(shown.owner && shown.updated, "{shown:?}");
            assert_eq!(shown.link, LINK_W);
            assert!(!shown.is_link_narrow());
        }
    }

    #[test]
    fn owner_leaves_first_then_updated_then_linked_to_narrows() {
        let closed = columns(table_width(800.0, None));
        assert!(!closed.owner && closed.updated, "{closed:?}");
        assert_eq!(closed.link, LINK_W);

        let open = columns(table_width(800.0, PANE));
        assert!(!open.owner && !open.updated, "{open:?}");
        assert!(open.is_link_narrow());
        let row = table_width(800.0, PANE) - 2.0 * SP.l;
        let item = row - STATE_W - open.link - 2.0 * SP.m;
        assert!(item + ROUNDING >= ITEM_MIN, "Item keeps {item} px");
    }

    #[test]
    fn linked_to_never_narrows_under_its_least() {
        assert_eq!(columns(100.0).link, LINK_MIN);
    }

    #[test]
    fn four_cards_to_a_line_while_they_fit_else_two() {
        assert_eq!(cards_per_line(table_width(800.0, None)), 4);
        assert_eq!(cards_per_line(table_width(1600.0, PANE)), 4);
        assert_eq!(cards_per_line(table_width(800.0, PANE)), 2);
        let three = 3.0 * CARD_MIN + 2.0 * SP.m;
        assert_eq!(cards_per_line(three + SP.m), 2, "not three and one");
    }

    /// Review of #3939: a table a fraction of a pixel short of four cards
    /// gets two to a line, never four that `FitRow` would lay out as three
    /// and one; four count from exactly the width they need.
    #[test]
    fn a_fraction_short_of_four_cards_is_two_to_a_line() {
        let four = 4.0 * CARD_MIN + 3.0 * SP.m;
        assert_eq!(cards_per_line(695.7), 2);
        assert_eq!(cards_per_line(four - 0.3), 2);
        assert_eq!(cards_per_line(four), 4);
        let fitted = signex_widgets::fit_row::plan_lines(
            &[CARD_MIN; 4],
            four - 0.3,
            SP.m,
            true,
            Some(cards_per_line(four - 0.3)),
        );
        assert_eq!(fitted.len(), 2, "two lines of two");
        assert!(fitted.iter().all(|line| line.len() == 2), "{fitted:?}");
    }
}
