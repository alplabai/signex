//! What went wrong, and where: every error and warning carries the span of
//! the source text it is about, so an editor can underline it.

use std::fmt;

/// A place in the source. `line` and `column` start at 1; `column` counts
/// Unicode scalar values, so a tab or an `é` is one column. `offset` is the
/// byte offset, for slicing the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: u32,
    pub column: u32,
    pub offset: usize,
}

impl Position {
    /// The first character of the source.
    pub const START: Position = Position {
        line: 1,
        column: 1,
        offset: 0,
    };
}

/// A stretch of source, `end` exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub(crate) const fn new(start: Position, end: Position) -> Span {
        Span { start, end }
    }

    pub(crate) const fn at(position: Position) -> Span {
        Span {
            start: position,
            end: position,
        }
    }
}

/// A diagram that cannot be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    pub span: Span,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, span: Span) -> Error {
        Error { kind, span }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.span.start.line, self.span.start.column, self.kind
        )
    }
}

impl std::error::Error for Error {}

/// What a syntax error expected to find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    Value,
    Key,
    Colon,
    CommaOrCloseBrace,
    CommaOrCloseBracket,
    HexDigit,
    Digit,
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Expected::Value => "a value",
            Expected::Key => "a key",
            Expected::Colon => "':'",
            Expected::CommaOrCloseBrace => "',' or '}'",
            Expected::CommaOrCloseBracket => "',' or ']'",
            Expected::HexDigit => "a hexadecimal digit",
            Expected::Digit => "a digit",
        })
    }
}

/// The type a key must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Object,
    Array,
    String,
    Number,
    Bool,
    Integer,
    Text,
    ObjectOrArray,
    StringOrObject,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ValueType::Object => "an object",
            ValueType::Array => "an array",
            ValueType::String => "a string",
            ValueType::Number => "a number",
            ValueType::Bool => "true or false",
            ValueType::Integer => "a whole number",
            ValueType::Text => "a string or a number",
            ValueType::ObjectOrArray => "an object or an array",
            ValueType::StringOrObject => "a string or an object",
        })
    }
}

/// Which size cap an input went over (see `limits.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    SourceBytes,
    Lanes,
    Groups,
    BricksPerLane,
    Bricks,
    Edges,
    RegBits,
    RegLanes,
    RegLabels,
    RegLegend,
    RegTextBytes,
    RegAttrRows,
    /// Characters of one `over` or `under` string.
    BarChars,
    /// Bars all `over` and `under` strings start.
    Bars,
    /// Marks the root `gaps` string draws.
    GapMarks,
    /// Commands and numbers in one piece-wise path.
    PathNumbersPerLane,
    /// Commands and numbers in all piece-wise paths.
    PathNumbers,
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Limit::SourceBytes => "bytes of source",
            Limit::Lanes => "lanes",
            Limit::Groups => "groups",
            Limit::BricksPerLane => "half cycles in one lane",
            Limit::Bricks => "half cycles in the diagram",
            Limit::Edges => "edges",
            Limit::RegBits => "register bits",
            Limit::RegLanes => "register lanes",
            Limit::RegLabels => "register labels",
            Limit::RegLegend => "legend entries",
            Limit::RegTextBytes => "bytes of register label text",
            Limit::RegAttrRows => "attribute rows in one field",
            Limit::BarChars => "characters in one over or under bar string",
            Limit::Bars => "over and under bars",
            Limit::GapMarks => "gap marks",
            Limit::PathNumbersPerLane => "commands and numbers in one piece-wise path",
            Limit::PathNumbers => "commands and numbers in all piece-wise paths",
        })
    }
}

/// Why a diagram cannot be drawn. The app turns each kind into a catalog
/// sentence; `Display` is the English form for logs and the command line.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    UnexpectedChar {
        found: char,
        expected: Expected,
    },
    UnexpectedEnd {
        expected: Expected,
    },
    UnknownWord {
        word: String,
    },
    UnterminatedString,
    UnterminatedComment,
    InvalidEscape,
    InvalidNumber,
    TrailingContent,
    TooDeep {
        limit: usize,
    },
    TooLarge {
        what: Limit,
        limit: usize,
    },
    RootNotObject,
    NoDiagram,
    UnsupportedDiagram {
        kind: String,
    },
    WrongType {
        key: String,
        expected: ValueType,
    },
    OutOfRange {
        key: String,
        min: f64,
        max: f64,
    },
    InvalidEdge {
        text: String,
    },
    UnknownSignal {
        name: String,
    },
    AmbiguousSignal {
        name: String,
    },
    CellOutOfRange {
        signal: String,
        cell: usize,
        cells: usize,
    },
    TooManyNodes {
        needed: usize,
        available: usize,
    },
    /// Rich text (`tspan` arrays) nested deeper than the cap.
    RichTextTooDeep {
        limit: usize,
    },
    /// The `d` of a piece-wise wave is not SVG path data: it must start
    /// with a command and hold only path commands and finite numbers.
    InvalidPath,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::UnexpectedChar { found, expected } => {
                write!(f, "unexpected {found:?}, expected {expected}")
            }
            ErrorKind::UnexpectedEnd { expected } => {
                write!(f, "the text ends where {expected} was expected")
            }
            ErrorKind::UnknownWord { word } => write!(f, "unknown word {word:?}"),
            ErrorKind::UnterminatedString => f.write_str("a string is not closed"),
            ErrorKind::UnterminatedComment => f.write_str("a comment is not closed"),
            ErrorKind::InvalidEscape => f.write_str("invalid escape in a string"),
            ErrorKind::InvalidNumber => f.write_str("invalid number"),
            ErrorKind::TrailingContent => f.write_str("text after the diagram"),
            ErrorKind::TooDeep { limit } => write!(f, "nested deeper than {limit} levels"),
            ErrorKind::TooLarge { what, limit } => write!(f, "more than {limit} {what}"),
            ErrorKind::RootNotObject => f.write_str("the diagram must be an object {…}"),
            ErrorKind::NoDiagram => f.write_str("the diagram has no \"signal\" or \"reg\" list"),
            ErrorKind::UnsupportedDiagram { kind } => {
                write!(f, "{kind:?} diagrams are not supported")
            }
            ErrorKind::WrongType { key, expected } => write!(f, "{key:?} must be {expected}"),
            ErrorKind::OutOfRange { key, min, max } => {
                write!(f, "{key:?} must be from {min} to {max}")
            }
            ErrorKind::InvalidEdge { text } => write!(f, "cannot read the edge {text:?}"),
            ErrorKind::UnknownSignal { name } => write!(f, "no signal is named {name:?}"),
            ErrorKind::AmbiguousSignal { name } => {
                write!(f, "more than one signal is named {name:?}")
            }
            ErrorKind::CellOutOfRange {
                signal,
                cell,
                cells,
            } => write!(
                f,
                "{signal:?} has {cells} cells, so cell {cell} does not exist"
            ),
            ErrorKind::TooManyNodes { needed, available } => write!(
                f,
                "the edges need {needed} nodes but only {available} node letters are free"
            ),
            ErrorKind::RichTextTooDeep { limit } => {
                write!(f, "rich text is nested deeper than {limit} levels")
            }
            ErrorKind::InvalidPath => f.write_str("the piece-wise path \"d\" cannot be read"),
        }
    }
}

/// Something drawn differently from what was probably meant; the diagram is
/// still drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    pub kind: WarningKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum WarningKind {
    /// A wave character with no meaning; drawn as `x`.
    UnknownWaveChar(char),
    /// An edge names a node letter no lane has; the edge is not drawn.
    UnknownNode(char),
    UnknownKey(String),
    /// The key appears twice; the last value is used.
    DuplicateKey(String),
    /// `config.skin` is ignored: colours come from the theme.
    SkinIgnored(String),
    /// A part of WaveJSON this version reads but does not draw yet.
    UnsupportedFeature(String),
    /// A rich-text element other than `tspan`, or a value out of place in
    /// one; it is left out with its text.
    UnsupportedMarkup(String),
    /// A rich-text attribute, or an attribute value, that is not allowed; it
    /// is left out.
    DroppedAttribute(String),
    /// A `class` word rich text does not know; it is left out.
    UnknownTextClass(String),
    /// A word of the root `gaps` string that names no mark; nothing is
    /// drawn for it.
    UnknownGapMark(String),
    /// More distinct unknown `gaps` words than are warned about one by one;
    /// the number of the rest.
    MoreUnknownGapMarks(usize),
}

impl fmt::Display for WarningKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WarningKind::UnknownWaveChar(c) => write!(f, "unknown wave character {c:?}"),
            WarningKind::UnknownNode(c) => write!(f, "no lane has the node {c:?}"),
            WarningKind::UnknownKey(key) => write!(f, "unknown key {key:?}"),
            WarningKind::DuplicateKey(key) => write!(f, "{key:?} is given twice"),
            WarningKind::SkinIgnored(skin) => write!(f, "the skin {skin:?} is ignored"),
            WarningKind::UnsupportedFeature(what) => write!(f, "{what} is not drawn yet"),
            WarningKind::UnsupportedMarkup(what) => write!(f, "{what} is not drawn in rich text"),
            WarningKind::DroppedAttribute(name) => {
                write!(f, "the rich-text attribute {name:?} is not allowed here")
            }
            WarningKind::UnknownTextClass(class) => write!(f, "unknown text class {class:?}"),
            WarningKind::UnknownGapMark(mark) => write!(f, "unknown gap mark {mark:?}"),
            WarningKind::MoreUnknownGapMarks(count) => {
                write!(f, "{count} more unknown gap marks")
            }
        }
    }
}
