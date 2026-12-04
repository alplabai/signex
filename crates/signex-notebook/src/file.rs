//! One `.snxnbk` file: its header and its Typst body, read and written
//! byte for byte.
//!
//! The file is the header between two `+++` lines, then Typst source:
//!
//! ```text
//! +++
//! format = "snxnbk/1"
//!
//! [[references]]
//! kind = "component"
//! component = "R7"
//! id = "0193a0c4-…"
//! +++
//! #import "@signex/notebook:0.1.0": *
//! = Power stage
//! ```
//!
//! A file saved with no change is written back exactly as it was read, its
//! header text included; a header that changed, or a token that must
//! change, is written in the canonical form of [`Header::to_toml_as`].

use crate::header::{
    Header, HeaderError, NOTEBOOK_FORMAT, NOTEBOOK_FORMAT_TIMING, NOTEBOOK_FORMAT_V1,
};
use crate::scan::{FrontMatter, front_matter_end};

/// The line that opens and closes the header.
pub const HEADER_FENCE: &str = "+++";

/// A notebook file in memory.
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookFile {
    /// The header: the stored reference ids and any keys kept for a newer
    /// build.
    pub header: Header,
    /// The Typst source after the header, as written.
    pub body: String,
    /// The token the file was read as.
    token: String,
    /// The header exactly as read, kept for a no-change save.
    as_read: Option<ReadHeader>,
    /// Whether the file is written with a header even when it is empty.
    keeps_header: bool,
}

/// The bytes around and inside the header as read, and the header they
/// gave.
#[derive(Debug, Clone, PartialEq)]
struct ReadHeader {
    /// Everything before the TOML: a byte order mark and the opening fence.
    open: String,
    toml: String,
    /// The closing fence line.
    close: String,
    header: Header,
}

/// Why a notebook file could not be read. The caller adds the file name.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum NotebookFileError {
    /// The header's opening `+++` has no closing one.
    #[error("the notebook header has no closing +++ line")]
    UnclosedHeader,
    #[error(transparent)]
    Header(#[from] HeaderError),
}

impl NotebookFile {
    /// A new notebook with `body` as its Typst source. It is written with a
    /// header carrying the format token.
    pub fn new(body: impl Into<String>) -> Self {
        let body = body.into();
        let token = token_for(&body).to_string();
        Self {
            header: Header::default(),
            body,
            token,
            as_read: None,
            keeps_header: true,
        }
    }

    /// Read `source`, the whole text of a `.snxnbk` file. A file with no
    /// header reads as `snxnbk/1` with an empty header.
    pub fn parse(source: &str) -> Result<Self, NotebookFileError> {
        match front_matter_end(source) {
            FrontMatter::None => Ok(Self {
                header: Header::default(),
                body: source.to_string(),
                token: NOTEBOOK_FORMAT_V1.to_string(),
                as_read: None,
                keeps_header: false,
            }),
            FrontMatter::Unclosed => Err(NotebookFileError::UnclosedHeader),
            FrontMatter::Closed { toml, body, .. } => {
                let (header, token) = Header::read(&source[toml.clone()])?;
                Ok(Self {
                    header: header.clone(),
                    body: source[body..].to_string(),
                    token,
                    as_read: Some(ReadHeader {
                        open: source[..toml.start].to_string(),
                        toml: source[toml.clone()].to_string(),
                        close: source[toml.end..body].to_string(),
                        header,
                    }),
                    keeps_header: true,
                })
            }
        }
    }

    /// The token the file was read as (`snxnbk/1`).
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The lowest token the file's content needs (Q-N2: each file by its
    /// own body, an included chapter too): `snxnbk/1.1` while the body
    /// holds a `#wavedrom` timing block, else `snxnbk/1`.
    pub fn written_token(&self) -> &'static str {
        token_for(&self.body)
    }

    /// True when a newer Signex wrote the file: it opens for viewing and
    /// [`Self::write`] refuses it.
    pub fn is_read_only(&self) -> bool {
        NOTEBOOK_FORMAT.is_newer_minor(&self.token)
    }

    /// The whole file text. With the header and the token unchanged since
    /// it was read, the header is the text that was read; else it is
    /// written canonically with [`Self::written_token`] (a comment in it is
    /// not kept), and a file that had no header gets one only once it
    /// stores something or needs `snxnbk/1.1`. A file a newer Signex wrote
    /// is refused, so nothing it holds is dropped.
    pub fn write(&self) -> Result<String, NotebookFileError> {
        NOTEBOOK_FORMAT
            .refuse_save(&self.token)
            .map_err(HeaderError::from)?;
        let token = self.written_token();
        if let Some(read) = &self.as_read
            && read.header == self.header
            && self.token == token
        {
            let ReadHeader {
                open,
                toml: text,
                close,
                ..
            } = read;
            return Ok(format!("{open}{text}{close}{}", self.body));
        }
        if !self.keeps_header && self.header.is_empty() && token == NOTEBOOK_FORMAT_V1 {
            return Ok(self.body.clone());
        }
        Ok(format!(
            "{HEADER_FENCE}\n{}{HEADER_FENCE}\n{}",
            self.header.to_toml_as(token),
            self.body
        ))
    }
}

/// The lowest token a file whose Typst is `body` needs.
fn token_for(body: &str) -> &'static str {
    if crate::timing::has_timing_block(body) {
        NOTEBOOK_FORMAT_TIMING
    } else {
        NOTEBOOK_FORMAT_V1
    }
}
