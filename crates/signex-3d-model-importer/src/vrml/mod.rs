pub mod lexer;
pub mod parser;

use std::path::Path;

use crate::error::ModelImportError;
pub use parser::{ParseWarning, VrmlMesh};

/// Parse a VRML97 source file and return the flat mesh list, plus the
/// recoverable findings that changed the geometry on the way (#805).
pub fn load(path: &Path) -> Result<(Vec<VrmlMesh>, Vec<ParseWarning>), ModelImportError> {
    let source = crate::read::read_text_capped(path, crate::read::MAX_READ_BYTES).map_err(|e| {
        ModelImportError::IoFailed {
            path: path.to_path_buf(),
            message: e.to_string(),
        }
    })?;
    parse_source(&source, path)
}

/// [`load`] for VRML97 text already in memory, such as a model a footprint
/// file embeds. `path` only names the model in an error; nothing is read.
/// The caller applies the size cap a file read has
/// ([`crate::read::text_within`]); the token and finding caps are here
/// ([`lexer::MAX_TOKENS`], [`parser::MAX_WARNINGS`]).
pub fn parse_source(
    source: &str,
    path: &Path,
) -> Result<(Vec<VrmlMesh>, Vec<ParseWarning>), ModelImportError> {
    parse_within(source, path, lexer::MAX_TOKENS)
}

/// [`parse_source`] with a token cap of `max_tokens`.
fn parse_within(
    source: &str,
    path: &Path,
    max_tokens: usize,
) -> Result<(Vec<VrmlMesh>, Vec<ParseWarning>), ModelImportError> {
    let tokenized = lexer::tokenize_within(source, max_tokens);
    let (tokens, lines) = tokenized.map_err(|e| parse_failed(path, e))?;
    parser::parse(&tokens, &lines).map_err(|e| parse_failed(path, e))
}

fn parse_failed(path: &Path, error: parser::ParseError) -> ModelImportError {
    use parser::ParseError;
    let reason = match &error {
        ParseError::UnexpectedEof { .. } => "unexpected end of file".to_owned(),
        ParseError::NestingTooDeep { limit, .. } => format!("node nesting deeper than {limit}"),
        ParseError::MalformedNumber { value, .. } => format!("malformed number: {value}"),
        ParseError::TooManyTokens { limit, .. } => format!("more than {limit} tokens"),
        ParseError::TooManyWarnings { limit, .. } => format!("more than {limit} warnings"),
    };
    ModelImportError::VrmlParseFailed {
        path: path.to_path_buf(),
        line: error.line(),
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over the token cap a read is refused with the reason, before parsing.
    #[test]
    fn a_model_over_the_token_cap_is_refused_with_the_reason() {
        let source = "#VRML V2.0 utf8\nGroup { children [ ] }\n";
        assert!(parse_within(source, Path::new("m.wrl"), 6).is_ok());
        let refused = parse_within(source, Path::new("m.wrl"), 5).unwrap_err();
        let message = refused.to_string();
        assert!(message.contains("more than 5 tokens"), "{message}");
        assert!(message.contains("line 2"), "{message}");
    }
}
