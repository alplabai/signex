//! The markup a text note's text is written in (#1114, mockup row 203).
//! Stored beside the notes, not in them: `docs/architecture/snxsch-note-format.md`.

use serde::{Deserialize, Serialize};

/// The Typst release this build compiles rich notes with. A sheet records
/// it for its rich notes when one is made or edited (#3029), so a later
/// build can say its notes were written for another release. The
/// notebook crate holds this to the Typst it links.
pub const RICH_NOTE_TYPST_RELEASE: &str = "0.15.1";

/// How a text note's text is read. `Plain` is the note of mockup row 47,
/// drawn through the Signex markup; `Typst` is a rich note whose text is
/// Typst source. Switching between them never changes the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextNoteFormat {
    #[default]
    Plain,
    Typst,
}

impl TextNoteFormat {
    /// The word a file, an operand and an answer write.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Typst => "typst",
        }
    }

    /// The format `word` names; `None` for a word this build does not know.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "plain" => Some(Self::Plain),
            "typst" => Some(Self::Typst),
            _ => None,
        }
    }

    /// Whether this is the default, which no file writes.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::Plain
    }
}

impl super::SchematicSheet {
    /// Record [`RICH_NOTE_TYPST_RELEASE`] as the release the sheet's rich
    /// notes are written for (#3029). `true` when that changed the sheet.
    pub fn record_typst_release(&mut self) -> bool {
        if self.typst_release.as_deref() == Some(RICH_NOTE_TYPST_RELEASE) {
            return false;
        }
        self.typst_release = Some(RICH_NOTE_TYPST_RELEASE.to_string());
        true
    }

    /// The release the sheet's rich notes were written for, when it is not
    /// the one this build draws them with and a note is rich. A sheet that
    /// never recorded one gives `None`: nothing says it differs.
    #[must_use]
    pub fn other_typst_release(&self) -> Option<&str> {
        let release = self.typst_release.as_deref()?;
        let has_rich_note = self.text_notes.iter().any(|note| !note.format.is_plain());
        (has_rich_note && release != RICH_NOTE_TYPST_RELEASE).then_some(release)
    }
}

#[cfg(test)]
mod tests {
    use super::TextNoteFormat;

    #[test]
    fn every_format_reads_back_from_its_word() {
        for format in [TextNoteFormat::Plain, TextNoteFormat::Typst] {
            assert_eq!(TextNoteFormat::from_word(format.as_str()), Some(format));
        }
        assert_eq!(TextNoteFormat::from_word("markdown"), None);
        assert_eq!(
            TextNoteFormat::from_word("Typst"),
            None,
            "words are lower case"
        );
        assert_eq!(TextNoteFormat::default(), TextNoteFormat::Plain);
    }
}
