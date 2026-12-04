//! The calls that hold a labelled raw block, `#name(label: "...")[```lang
//! ... ```]`: a Python cell (`crate::cell`) and a timing block
//! (`crate::timing`) are both found here, so both read the same way.

use std::collections::BTreeSet;

use crate::lexer;
use crate::reference::{Value, parse_args};
use crate::scan::{FrontMatter, front_matter_end};

/// What a call is read as: its function, the language its raw block must
/// name, and the named arguments it takes besides `label:`.
pub(crate) struct FencedKind<'a> {
    pub function: &'a str,
    pub language: &'a str,
    pub arguments: &'a [&'a str],
}

/// One call with a label and a raw block of the right language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FencedCall {
    pub label: String,
    /// The 1-based line the `#` is on.
    pub line: u32,
    /// The byte the raw block's content starts at.
    pub offset: usize,
    /// The content between the fences, as written; the newline after the
    /// opening fence and the one before the closing fence are not in it.
    pub text: String,
}

/// Why a call is not read, or an argument of it that is ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FencedProblem {
    NoLabel,
    LabelNotText,
    DuplicateLabel { label: String },
    NoSource,
    WrongLanguage { language: String },
    UnknownArgument { argument: String },
}

/// The calls of `kind` in the file text `source`, in source order, and the
/// problems met, each with its line. A label already in `seen` is a
/// duplicate; the labels read are added to it.
pub(crate) fn fenced_calls(
    source: &str,
    kind: &FencedKind<'_>,
    seen: &mut BTreeSet<String>,
) -> (Vec<FencedCall>, Vec<(u32, FencedProblem)>) {
    let (start, first_line) = body_start(source);
    let walk = lexer::walk(source, start, first_line);
    let (mut calls, mut problems) = (Vec::new(), Vec::new());
    for call in &walk.calls {
        if source[call.name.clone()] != *kind.function || !call.complete {
            continue;
        }
        let args = call
            .args
            .clone()
            .map(|range| parse_args(&source[range]))
            .unwrap_or_default();
        let (label, label_not_text) = read_label(args, kind, call.line, &mut problems);
        let content = match call.body.clone() {
            Some(body) => raw_content(body.start, &source[body], kind.language),
            None => Err(FencedProblem::NoSource),
        };
        let (offset, text) = match content {
            Ok(found) => found,
            Err(problem) => {
                problems.push((call.line, problem));
                continue;
            }
        };
        let label = match label.filter(|label| !label.is_empty()) {
            Some(label) => label,
            None if label_not_text => {
                problems.push((call.line, FencedProblem::LabelNotText));
                continue;
            }
            None => {
                problems.push((call.line, FencedProblem::NoLabel));
                continue;
            }
        };
        if !seen.insert(label.clone()) {
            problems.push((call.line, FencedProblem::DuplicateLabel { label }));
            continue;
        }
        calls.push(FencedCall {
            label,
            line: call.line,
            offset,
            text,
        });
    }
    (calls, problems)
}

/// True when the file text `source` calls `function` anywhere, whether or
/// not the call reads as a block.
pub(crate) fn calls_function(source: &str, function: &str) -> bool {
    let (start, first_line) = body_start(source);
    let walk = lexer::walk(source, start, first_line);
    walk.calls
        .iter()
        .any(|call| source.get(call.name.clone()) == Some(function))
}

/// Where the Typst of `source` starts, after any header: (byte, line).
pub(crate) fn body_start(source: &str) -> (usize, u32) {
    match front_matter_end(source) {
        FrontMatter::Closed { body, line, .. } => (body, line),
        FrontMatter::None | FrontMatter::Unclosed => (0, 1),
    }
}

/// The `label:` of a call, and whether it was there but not text. Other
/// arguments `kind` does not take are problems.
fn read_label(
    args: Vec<crate::reference::Arg>,
    kind: &FencedKind<'_>,
    line: u32,
    problems: &mut Vec<(u32, FencedProblem)>,
) -> (Option<String>, bool) {
    let mut label = None;
    let mut label_not_text = false;
    for arg in args {
        match (arg.name.as_deref(), arg.value) {
            (Some("label"), Value::Text(text)) => label = Some(text.trim().to_string()),
            (Some("label"), Value::Other(_)) => label_not_text = true,
            (Some(name), _) if kind.arguments.contains(&name) => {}
            (Some(name), _) => problems.push((
                line,
                FencedProblem::UnknownArgument {
                    argument: name.to_string(),
                },
            )),
            (None, Value::Text(argument) | Value::Other(argument)) => {
                problems.push((line, FencedProblem::UnknownArgument { argument }));
            }
        }
    }
    (label, label_not_text)
}

/// The content of the raw block of three or more backticks that opens
/// `body`, a call body starting at byte `at` of the file, whose language
/// must be `language`; with the byte that content starts at.
fn raw_content(at: usize, body: &str, language: &str) -> Result<(usize, String), FencedProblem> {
    let leading = body.len() - body.trim_start().len();
    let rest = &body[leading..];
    let fence = rest.bytes().take_while(|&b| b == b'`').count();
    if fence < 3 {
        return Err(FencedProblem::NoSource);
    }
    let after_fence = &rest[fence..];
    let language_end = after_fence
        .find(|c: char| c.is_whitespace() || c == '`')
        .unwrap_or(after_fence.len());
    let named = &after_fence[..language_end];
    if named != language {
        return Err(FencedProblem::WrongLanguage {
            language: named.to_string(),
        });
    }
    let after_language = &after_fence[language_end..];
    let inline = after_language.trim_start_matches([' ', '\t']);
    let skipped = after_language.len() - inline.len();
    let newline = if inline.starts_with("\r\n") {
        2
    } else {
        usize::from(inline.starts_with('\n'))
    };
    let content_start = language_end + skipped + newline;
    let content = &after_fence[content_start..];
    let closing = "`".repeat(fence);
    let Some(end) = content.find(&closing) else {
        return Err(FencedProblem::NoSource);
    };
    // The closing fence's own indent is not content.
    let content = content[..end].trim_end_matches([' ', '\t']);
    let content = content
        .strip_suffix('\n')
        .map_or(content, |c| c.strip_suffix('\r').unwrap_or(c));
    Ok((at + leading + fence + content_start, content.to_string()))
}

/// The 1-based line byte `offset` of `text` is on.
pub(crate) fn line_of(text: &str, offset: usize) -> u32 {
    let before = text.get(..offset).unwrap_or(text);
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

/// The 1-based column, in characters, of byte `offset` of `text`.
pub(crate) fn column_of(text: &str, offset: usize) -> u32 {
    let before = text.get(..offset).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    u32::try_from(before[line_start..].chars().count() + 1).unwrap_or(u32::MAX)
}

/// A raw-block fence for `content`: one backtick longer than the longest
/// run of backticks in it, and never shorter than three, so the content
/// cannot close the block.
pub(crate) fn fence_for(content: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for byte in content.bytes() {
        if byte == b'`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}
