//! What the editor shows of the timing blocks (#3522, mockup row 230):
//! a block whose WaveJSON does not read is an error (a red gutter dot, a
//! wavy underline at its column, a peek with the reader's own text, as the
//! page prints it); a call that is not drawn (no label first, Caner #3), an
//! ignored argument and a reader warning are amber. They are their own list,
//! not Typst diagnostics: the page compiled, so the compile has not failed.

use signex_i18n::{I18n, Localized, ids, t};
use signex_notebook::NotebookSources;
use signex_notebook::timing::{PageTimings, TimingCache, TimingProblemKind, timing_blocks};

/// What one compile drew of the timing blocks, for the tab.
#[derive(Debug, Clone, Default)]
pub struct TimingOutcome {
    /// The cache after the draw: the tab keeps it for the next compile, the
    /// export and Copy / Save SVG, so a broken block keeps its last good
    /// drawing (Q-N7). `None` when the compile did not run.
    pub cache: Option<TimingCache>,
    /// Every block's problem, in file and line order.
    pub notes: Vec<TimingNote>,
}

/// One problem of a timing block, placed in its file.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingNote {
    pub file: String,
    /// 1-based file line and column (in characters, as the reader counts).
    pub line: u32,
    pub column: u32,
    pub kind: TimingNoteKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TimingNoteKind {
    /// The WaveJSON does not read; the reader's own text.
    Error { message: String },
    /// The reader drew it, perhaps not as meant; its own text.
    Warning { message: String },
    /// The call is not a block that is drawn, or an argument is ignored.
    Problem(TimingProblemKind),
}

impl TimingNote {
    /// A red mark: the source does not read. Everything else is amber.
    pub fn is_error(&self) -> bool {
        matches!(self.kind, TimingNoteKind::Error { .. })
    }

    /// The block has no label, so it is not drawn.
    pub fn is_unlabelled(&self) -> bool {
        matches!(
            self.kind,
            TimingNoteKind::Problem(TimingProblemKind::NoLabel)
        )
    }

    /// The peek's and the Problems strip's text.
    pub fn text(&self, i18n: &I18n) -> Localized {
        let (line, column) = (self.line, self.column);
        match &self.kind {
            TimingNoteKind::Error { message } => t!(
                i18n, ids::NOTEBOOK_TAB_TIMING_ERROR,
                "line" => line, "column" => column, "message" => message.as_str()
            ),
            TimingNoteKind::Warning { message } => t!(
                i18n, ids::NOTEBOOK_TAB_TIMING_WARNING,
                "line" => line, "column" => column, "message" => message.as_str()
            ),
            TimingNoteKind::Problem(kind) => problem_text(i18n, kind),
        }
    }
}

fn problem_text(i18n: &I18n, kind: &TimingProblemKind) -> Localized {
    match kind {
        TimingProblemKind::NoLabel => t!(i18n, ids::NOTEBOOK_TAB_TIMING_NO_LABEL),
        TimingProblemKind::LabelNotText => t!(i18n, ids::NOTEBOOK_TAB_TIMING_LABEL_NOT_TEXT),
        TimingProblemKind::DuplicateLabel { label } => t!(
            i18n, ids::NOTEBOOK_TAB_TIMING_DUPLICATE_LABEL, "label" => label.as_str()
        ),
        TimingProblemKind::NoSource => t!(i18n, ids::NOTEBOOK_TAB_TIMING_NO_SOURCE),
        TimingProblemKind::NotJson { language } => t!(
            i18n, ids::NOTEBOOK_TAB_TIMING_NOT_JSON, "language" => language.as_str()
        ),
        TimingProblemKind::UnknownArgument { argument } => t!(
            i18n, ids::NOTEBOOK_TAB_TIMING_UNKNOWN_ARGUMENT, "argument" => argument.as_str()
        ),
    }
}

/// Blocking: draw the timing blocks of `sources` with `cache`, which only
/// draws a block whose source changed, and list their problems. The page
/// content goes into the compile; the outcome goes back to the tab.
pub(crate) fn draw(
    mut cache: TimingCache,
    sources: &NotebookSources,
) -> (PageTimings, TimingOutcome) {
    let (blocks, problems) = timing_blocks(sources);
    let drawing = cache.draw(&blocks, false);
    let mut notes: Vec<TimingNote> = Vec::new();
    notes.extend(drawing.errors.iter().map(|error| TimingNote {
        file: error.file.clone(),
        line: error.line,
        column: error.column,
        kind: TimingNoteKind::Error {
            message: error.kind.to_string(),
        },
    }));
    notes.extend(problems.into_iter().map(|problem| TimingNote {
        file: problem.file,
        line: problem.line,
        column: 1,
        kind: TimingNoteKind::Problem(problem.kind),
    }));
    notes.extend(drawing.warnings.iter().map(|warning| TimingNote {
        file: warning.file.clone(),
        line: warning.line,
        column: warning.column,
        kind: TimingNoteKind::Warning {
            message: warning.kind.to_string(),
        },
    }));
    notes.sort_by(|a, b| (&a.file, a.line, a.column).cmp(&(&b.file, b.line, b.column)));
    let outcome = TimingOutcome {
        cache: Some(cache),
        notes,
    };
    (drawing.page, outcome)
}

/// The status footer's part (mockup row 230): "1 timing block does not
/// parse · line 217", "1 timing block not drawn: no label · line 212", or
/// both; `None` when no block has either. The line is the first one's.
pub(crate) fn status(i18n: &I18n, notes: &[TimingNote]) -> Option<String> {
    let mut parts = Vec::new();
    let errors: Vec<&TimingNote> = notes.iter().filter(|note| note.is_error()).collect();
    if let Some(first) = errors.first() {
        parts.push(t!(
            i18n, ids::NOTEBOOK_TAB_STATUS_TIMING_ERRORS,
            "count" => errors.len(), "line" => first.line
        ));
    }
    let unlabelled: Vec<&TimingNote> = notes.iter().filter(|note| note.is_unlabelled()).collect();
    if let Some(first) = unlabelled.first() {
        parts.push(t!(
            i18n, ids::NOTEBOOK_TAB_STATUS_TIMING_NO_LABEL,
            "count" => unlabelled.len(), "line" => first.line
        ));
    }
    if parts.is_empty() {
        return None;
    }
    Some(
        parts
            .into_iter()
            .map(Localized::into_string)
            .collect::<Vec<_>>()
            .join(" · "),
    )
}
