//! The words of `export_block_diagram`'s `pages=` and `paper=` operands
//! (mockup row 171's Pages and Paper): the vocabulary an agent, the CLI and
//! the tab's export popover all print with. Pure data.

/// One page an export can print (mockup row 171's Pages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExportPage {
    Blocks,
    PowerTree,
    Budget,
}

impl ExportPage {
    pub const ALL: [Self; 3] = [Self::Blocks, Self::PowerTree, Self::Budget];

    /// The token in the `pages` operand.
    pub const fn token(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::PowerTree => "power_tree",
            Self::Budget => "budget",
        }
    }

    pub fn from_token(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|page| page.token() == text.trim())
    }
}

/// The paper a PDF export prints on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportPaper {
    #[default]
    A4,
    A3,
    A2,
    Letter,
    Tabloid,
}

impl ExportPaper {
    pub const ALL: [Self; 5] = [Self::A4, Self::A3, Self::A2, Self::Letter, Self::Tabloid];

    /// The token in the `paper` operand.
    pub const fn token(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::A3 => "a3",
            Self::A2 => "a2",
            Self::Letter => "letter",
            Self::Tabloid => "tabloid",
        }
    }

    pub fn from_token(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|paper| paper.token().eq_ignore_ascii_case(text.trim()))
    }
}
