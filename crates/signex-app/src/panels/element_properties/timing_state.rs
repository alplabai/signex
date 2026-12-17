//! What Properties ▸ Timing Diagram keeps (#3522 W5, mockup #m231): the
//! Source field of the selected diagram with its draft, the drafts owed to
//! diagrams no longer selected, and the half-typed boxes. The draft rule
//! (one undo step per editing session, committed before any save, undo,
//! switch or close) is `app/timing/draft.rs`'s; see
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::{Path, PathBuf};

use iced::widget::text_editor;
use uuid::Uuid;

/// A typed box of Properties ▸ Timing Diagram besides Name and Source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimingField {
    X,
    Y,
    Scale,
}

/// What reading a source found: its parse error, else its lanes and head.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimingFacts {
    /// The first error: 1-based line and column, and the whole message
    /// ("line 5, column 5: unexpected '"', expected ',' or '}'").
    pub error: Option<(usize, usize, String)>,
    /// The lanes of a source that reads.
    pub lanes: usize,
    /// The WaveJSON `head` text, which names an unnamed diagram.
    pub head: Option<String>,
}

impl TimingFacts {
    /// Read `source` with the renderer's parser.
    #[must_use]
    pub fn of(source: &str) -> Self {
        match signex_wavedrom::parse(source) {
            Ok(document) => Self {
                error: None,
                lanes: document.lane_names().len(),
                head: document.head_text().map(str::to_string),
            },
            Err(error) => Self {
                error: Some((
                    error.span.start.line as usize,
                    error.span.start.column as usize,
                    error.to_string(),
                )),
                lanes: 0,
                head: None,
            },
        }
    }
}

/// The Source field of one diagram, and its Name box. Typed text is a
/// draft until it is committed as one edit of the diagram.
#[derive(Debug)]
pub struct TimingSource {
    /// The sheet the diagram is on: a copied sheet can hold the same id.
    pub sheet: PathBuf,
    pub diagram: Uuid,
    pub content: text_editor::Content,
    /// The diagram's source as stored when the field last matched it.
    pub stored: String,
    /// Typed in since then: the field holds a draft.
    pub edited: bool,
    /// The Name box while typed.
    pub name: Option<String>,
    /// What the field's text reads as.
    pub facts: TimingFacts,
    /// Its last commit was refused: tried again at the next save, undo,
    /// switch or close, or once typed in again.
    pub refused: bool,
    /// Why its last commit was refused, for the close and quit prompts.
    pub refusal: Option<String>,
}

impl TimingSource {
    /// The field of the diagram `diagram` on `sheet`, holding `source`.
    #[must_use]
    pub fn new(sheet: &Path, diagram: Uuid, source: &str) -> Self {
        Self {
            sheet: sheet.to_path_buf(),
            diagram,
            content: text_editor::Content::with_text(source),
            stored: source.to_string(),
            edited: false,
            name: None,
            facts: TimingFacts::of(source),
            refused: false,
            refusal: None,
        }
    }

    /// The text in the field.
    #[must_use]
    pub fn text(&self) -> String {
        self.content.text()
    }

    /// Whether this is the field of `diagram` on `sheet`.
    #[must_use]
    pub fn is_of(&self, sheet: &Path, diagram: Uuid) -> bool {
        self.diagram == diagram && self.sheet == sheet
    }

    /// Whether it holds anything the sheet does not: typed source or name.
    #[must_use]
    pub fn is_draft(&self) -> bool {
        self.edited || self.name.is_some()
    }

    /// The text changed: read it again.
    pub fn typed(&mut self) {
        self.edited = true;
        self.refused = false;
        self.facts = TimingFacts::of(&self.text());
    }

    /// The draft was written: the field matches the sheet again.
    pub fn committed(&mut self) {
        self.stored = self.text();
        self.edited = false;
        self.name = None;
        self.refused = false;
    }
}

/// A copy keeps the cursor and the selection: a refresh of the panel moves
/// the field, but a window's own copy of the context must not jump.
impl Clone for TimingSource {
    fn clone(&self) -> Self {
        let mut content = text_editor::Content::with_text(&self.text());
        content.move_to(self.content.cursor());
        Self {
            sheet: self.sheet.clone(),
            diagram: self.diagram,
            content,
            stored: self.stored.clone(),
            edited: self.edited,
            name: self.name.clone(),
            facts: self.facts.clone(),
            refused: self.refused,
            refusal: self.refusal.clone(),
        }
    }
}

/// Why the selected diagram takes no edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingReadOnly {
    Locked,
    Sheet,
}

/// What Properties ▸ Timing Diagram shows besides the diagram itself.
#[derive(Debug, Clone, Default)]
pub struct TimingPanelState {
    /// The selected diagram's Source field and Name box.
    pub source: Option<TimingSource>,
    /// Drafts of diagrams no longer selected, owed to their sheets: the
    /// update loop writes them (`Signex::settle_timing_drafts`).
    pub owed: Vec<TimingSource>,
    /// The box being typed in: the diagram, the field and its raw text.
    pub field: Option<(Uuid, TimingField, String)>,
    /// The Template list is open.
    pub template_open: bool,
    /// Why the selected diagram takes no edit, when it takes none.
    pub read_only: Option<TimingReadOnly>,
    /// What the selected diagram goes by without a name: its head text,
    /// else "Timing diagram N" (`SchTimingDiagram::display_name`).
    pub fallback_name: String,
}

impl TimingPanelState {
    /// Every field holding a draft: the selected one and the owed ones.
    pub fn drafts(&self) -> impl Iterator<Item = &TimingSource> {
        self.source
            .iter()
            .filter(|source| source.is_draft())
            .chain(self.owed.iter())
    }
}
