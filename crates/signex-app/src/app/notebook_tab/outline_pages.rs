//! The page each Outline row prints on (#3101, Q33): read from the page
//! map of each good compile, for the outline that compile read, and kept
//! until the next good compile; the Outline greys them while the newest
//! compile failed.

use std::collections::HashMap;

use signex_notebook::{CompiledNotebook, Outline, SourceAt, SourceSpot};

use crate::app::Signex;
use crate::app::state::ProjectId;

/// The 1-based page of each outline row, by the file and line it starts
/// on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutlinePages(HashMap<(String, u32), usize>);

impl OutlinePages {
    /// The pages of every section, figure, block and attachment of
    /// `outline` in `notebook`.
    pub fn of(outline: &Outline, notebook: &CompiledNotebook) -> Self {
        let rows = outline
            .sections
            .iter()
            .map(|s| &s.at)
            .chain(outline.figures.iter().map(|f| &f.at))
            .chain(outline.blocks.iter().map(|b| &b.at));
        let mut pages = HashMap::new();
        // An attachment's line holds no printed text: its page is its
        // figure's, found by the attachment's own marker (#3469, #4016).
        for (ordinal, attachment) in outline.attachments.iter().enumerate() {
            if let Some(page) = notebook.page_of_attachment(ordinal, &attachment.file) {
                let at = &attachment.at;
                pages.insert((at.file.clone(), at.line), page + 1);
            }
        }
        for at in rows {
            let spot = SourceSpot {
                file: at.file.clone(),
                line: at.line,
                column: 1,
            };
            if let Some(point) = notebook.page_of(&spot) {
                pages.insert((at.file.clone(), at.line), point.page + 1);
            }
        }
        OutlinePages(pages)
    }

    /// The page the row starting at `at` prints on.
    pub fn page(&self, at: &SourceAt) -> Option<usize> {
        self.0.get(&(at.file.clone(), at.line)).copied()
    }
}

impl Signex {
    /// A compile landed: when it is good, read the page of each row of the
    /// outline it compiled.
    pub(super) fn read_notebook_outline_pages(&mut self, id: ProjectId) {
        read_notebook_outline_pages(self, id)
    }
}

fn read_notebook_outline_pages(app: &mut Signex, id: ProjectId) {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return;
    };
    if tab.compile.failed() {
        return;
    }
    let Some(good) = tab.compile.last_good.as_ref() else {
        return;
    };
    let Some(notebook) = good.notebook.as_ref() else {
        return;
    };
    let pages = OutlinePages::of(&good.status.outline, notebook);
    tab.outline_pages = pages;
}
