//! Find in the notebook editor (#3101, Q29): Ctrl+F opens a bar over the
//! editor, every match of its text is coloured through the highlighter,
//! Enter, F3 and Shift+Enter / Shift+F3 select the next and the previous
//! match, the bar counts them, Esc closes it. Matching ignores case. There
//! is no replace.

use std::sync::Arc;

use iced::Task;
use iced::advanced::text::Position;
use iced::widget::text_editor::Cursor;

use super::NotebookText;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The id of the find bar's field, focused when it opens.
pub(crate) const FIND_INPUT_ID: &str = "notebook-find";

/// One match: a byte range of a 0-based body line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindMatch {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

/// The open find bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Find {
    pub query: String,
    /// Every match of `query` in the body, in reading order.
    pub matches: Arc<[FindMatch]>,
    /// The match selected in the editor, if any.
    pub current: Option<usize>,
}

impl Find {
    /// Read the matches of the query in `body` again; the selection goes to
    /// the first match at or after `from` (line, byte), wrapping.
    pub fn refresh(&mut self, body: &str, from: (usize, usize)) {
        self.matches = matches_in(body, &self.query).into();
        self.current = self.first_from(from);
    }

    fn first_from(&self, (line, index): (usize, usize)) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let at = self
            .matches
            .iter()
            .position(|m| (m.line, m.start) >= (line, index));
        Some(at.unwrap_or(0))
    }

    /// Step to the next or the previous match, wrapping.
    pub fn step(&mut self, forward: bool) {
        let count = self.matches.len();
        if count == 0 {
            self.current = None;
            return;
        }
        self.current = Some(match (self.current, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        });
    }

    /// The selected match.
    pub fn selected(&self) -> Option<FindMatch> {
        self.matches.get(self.current?).copied()
    }
}

/// Every match of `query` in `text`, any case, line by line; none for an
/// empty query. Matches do not overlap.
pub fn matches_in(text: &str, query: &str) -> Vec<FindMatch> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (line, content) in text.split('\n').enumerate() {
        let mut from = 0;
        while from < content.len() {
            match match_at(content, from, &needle) {
                Some(end) => {
                    found.push(FindMatch {
                        line,
                        start: from,
                        end,
                    });
                    from = end;
                }
                None => {
                    from += content[from..].chars().next().map_or(1, char::len_utf8);
                }
            }
        }
    }
    found
}

/// The end of a match of `needle` (lower case) starting at byte `from` of
/// `line`, if one starts there.
fn match_at(line: &str, from: usize, needle: &[char]) -> Option<usize> {
    let mut wanted = needle.iter();
    for (offset, c) in line[from..].char_indices() {
        for lower in c.to_lowercase() {
            if wanted.next() != Some(&lower) {
                return None;
            }
        }
        if wanted.as_slice().is_empty() {
            return Some(from + offset + c.len_utf8());
        }
    }
    None
}

/// Select `found` in the editor of `text`, its start as the anchor,
/// unfolding the section that hides it (#3213).
fn select(text: &mut NotebookText, found: FindMatch) {
    text.move_cursor(Cursor {
        position: Position {
            line: found.line,
            index: found.end,
        },
        selection: Some(Position {
            line: found.line,
            index: found.start,
        }),
    });
}

impl Signex {
    /// Ctrl+F: the find bar opens, or takes the focus again.
    pub(super) fn open_notebook_find(&mut self, id: ProjectId) -> Task<Message> {
        open_notebook_find(self, id)
    }

    /// The find text changed: the matches are read again from the cursor.
    pub(super) fn notebook_find_query_changed(&mut self, id: ProjectId, query: String) {
        notebook_find_query_changed(self, id, query)
    }

    /// Enter, F3, Shift+Enter or Shift+F3: the next or the previous match
    /// is selected, and the preview follows it.
    pub(super) fn notebook_find_stepped(&mut self, id: ProjectId, forward: bool) -> Task<Message> {
        notebook_find_stepped(self, id, forward)
    }

    /// An edit changed the body: the matches are read again from the
    /// cursor.
    pub(super) fn refresh_notebook_find(&mut self, id: ProjectId) {
        refresh_notebook_find(self, id)
    }
}

fn open_notebook_find(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    if tab.text.is_none() {
        return Task::none();
    }
    if tab.find.is_none() {
        tab.find = Some(Find::default());
    }
    iced::widget::operation::focus(iced::widget::Id::new(FIND_INPUT_ID))
}

fn notebook_find_query_changed(app: &mut Signex, id: ProjectId, query: String) {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return;
    };
    let (Some(text), Some(find)) = (&tab.text, &mut tab.find) else {
        return;
    };
    find.query = query;
    find.refresh(&text.body(), text.cursor());
}

fn notebook_find_stepped(app: &mut Signex, id: ProjectId, forward: bool) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    let (Some(text), Some(find)) = (&mut tab.text, &mut tab.find) else {
        return Task::none();
    };
    find.step(forward);
    let Some(found) = find.selected() else {
        return Task::none();
    };
    select(text, found);
    app.notebook_follow_cursor(id)
}

fn refresh_notebook_find(app: &mut Signex, id: ProjectId) {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return;
    };
    if let (Some(text), Some(find)) = (&tab.text, &mut tab.find) {
        find.refresh(&text.body(), text.cursor());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str, query: &str) -> Vec<(usize, usize, usize)> {
        matches_in(text, query)
            .into_iter()
            .map(|m| (m.line, m.start, m.end))
            .collect()
    }

    #[test]
    fn every_match_of_any_case_is_found_line_by_line() {
        let text = "= Power stage\nThe POWER rail, power.\n";
        assert_eq!(spans(text, "power"), [(0, 2, 7), (1, 4, 9), (1, 16, 21)]);
        assert!(spans(text, "").is_empty());
        assert!(spans(text, "ground").is_empty());
    }

    #[test]
    fn matches_do_not_overlap_and_offsets_are_bytes() {
        assert_eq!(spans("aaaa", "aa"), [(0, 0, 2), (0, 2, 4)]);
        // `µ` takes two bytes.
        assert_eq!(spans("4.7µH µh", "µh"), [(0, 3, 6), (0, 7, 10)]);
    }

    #[test]
    fn stepping_wraps_both_ways_and_starts_at_the_cursor() {
        let mut find = Find {
            query: "x".into(),
            ..Find::default()
        };
        find.refresh("x\nx\nx\n", (1, 0));
        assert_eq!(find.current, Some(1), "the first at or after the cursor");
        find.step(true);
        find.step(true);
        assert_eq!(find.current, Some(0), "wraps to the first");
        find.step(false);
        assert_eq!(find.current, Some(2), "wraps to the last");
        find.query = "y".into();
        find.refresh("x\n", (0, 0));
        assert_eq!((find.matches.len(), find.current), (0, None));
        find.step(true);
        assert_eq!(find.current, None);
    }
}
