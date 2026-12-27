//! Signex schematic-text markup.
//!
//! Markdown-extension style — a small subset of standard Markdown plus
//! Signex-specific extensions for technical typography:
//!
//!   `**bold**`           — bold span
//!   `*italic*`           — italic span
//!   `~~strike~~`         — strikethrough
//!   `^superscript^`      — superscript (Signex extension; not GFM)
//!   `~subscript~`        — subscript (Signex extension; not GFM)
//!   `_~overbar~_`        — overbar (Signex extension; for active-low signal naming)
//!   `[label](url)`       — link
//!   `\X`                 — literal X (escape any sigil)
//!
//! Returns a flat `Vec<RichSegment>`. Spans don't nest in this version
//! (matching the practical needs of schematic labels, component
//! refdes/value/comments, pin names, and net names — none of which
//! typically use nested formatting). If nesting becomes useful, the
//! parser can be upgraded to a span tree without changing the public
//! enum's variant set.
//!
//! Auto net names use the format `unnamed-<sheet>:<ref>:<pin>`. This
//! is the canonical Signex spelling — it does not match any other
//! EDA tool's auto-net format.
//!
//! Expression substitution (`${refdes:...}`, `@{...}`, `CELL()`,
//! `NET_NAME(...)`) is preserved from the previous module and is
//! independent of the markup syntax above.

use crate::variables::{Binding, Resolver, variable_text};
use serde::{Deserialize, Serialize};

pub mod runs;

// ---------------------------------------------------------------------------
// Rich text segments
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RichSegment {
    Normal(String),
    Bold(String),
    Italic(String),
    Strike(String),
    Superscript(String),
    Subscript(String),
    Overbar(String),
    Link { label: String, url: String },
}

// ---------------------------------------------------------------------------
// Expression substitution context
// ---------------------------------------------------------------------------

/// What the markup lookups read. Every table is a `signex-expr` resolver
/// (#1987): `at_variables` is the one variable model (part fields, then
/// sheet variables, then project variables, stacked with
/// [`crate::variables::Layered`]); the designator and pin-net tables are
/// [`crate::variables::TextTable`]s read as stored text.
#[derive(Clone, Default)]
pub struct ExpressionEvalContext<'a> {
    pub current_refdes: Option<&'a str>,
    pub current_value: Option<&'a str>,
    pub current_pin: Option<&'a str>,
    pub cell: Option<&'a str>,
    pub at_variables: Option<&'a dyn Resolver>,
    pub refdes_variables: Option<&'a dyn Resolver>,
    pub net_name_by_pin: Option<&'a dyn Resolver>,
}

impl std::fmt::Debug for ExpressionEvalContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExpressionEvalContext")
            .field("current_refdes", &self.current_refdes)
            .field("current_value", &self.current_value)
            .field("current_pin", &self.current_pin)
            .field("cell", &self.cell)
            .field("at_variables", &self.at_variables.is_some())
            .field("refdes_variables", &self.refdes_variables.is_some())
            .field("net_name_by_pin", &self.net_name_by_pin.is_some())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Expression evaluator
// ---------------------------------------------------------------------------

/// Substitute the expression variables in `input`.
///
/// Supported:
/// - `${refdes:<key>}`
/// - `@{<name>}`
/// - `CELL()`
/// - `NET_NAME(<pin>)`
///
/// Unresolved expressions are preserved verbatim to avoid destructive output.
pub fn evaluate_expressions(input: &str, ctx: &ExpressionEvalContext<'_>) -> String {
    if input.is_empty() {
        return String::new();
    }

    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1] as char;
            if next == '$' || next == '@' {
                out.push(next);
                i += 2;
                continue;
            }
            out.push('\\');
            i += 1;
            continue;
        }

        if bytes[i] == b'$'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'{'
            && let Some((expr, next_index)) = read_braced(input, i + 2)
        {
            if let Some(value) = eval_dollar_expression(expr.trim(), ctx) {
                out.push_str(&value);
            } else {
                out.push_str("${");
                out.push_str(expr);
                out.push('}');
            }
            i = next_index;
            continue;
        }

        if bytes[i] == b'@'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'{'
            && let Some((expr, next_index)) = read_braced(input, i + 2)
        {
            if let Some(value) = eval_at_expression(expr.trim(), ctx) {
                out.push_str(&value);
            } else {
                out.push_str("@{");
                out.push_str(expr);
                out.push('}');
            }
            i = next_index;
            continue;
        }

        if starts_with_ascii_ci(bytes, i, b"CELL()") {
            if let Some(cell) = ctx.cell {
                out.push_str(cell);
            } else {
                out.push_str("CELL()");
            }
            i += "CELL()".len();
            continue;
        }

        if starts_with_ascii_ci(bytes, i, b"NET_NAME(")
            && let Some((arg, next_index)) = read_parenthesized(input, i + "NET_NAME(".len())
        {
            if let Some(value) = eval_net_name(arg.trim(), ctx) {
                out.push_str(&value);
            } else {
                out.push_str("NET_NAME(");
                out.push_str(arg);
                out.push(')');
            }
            i = next_index;
            continue;
        }

        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

// ---------------------------------------------------------------------------
// Markup parser
// ---------------------------------------------------------------------------

/// Parse Signex markup into a flat list of rich segments.
///
/// Sigils are consumed in order; the parser is single-pass and does not
/// handle nested formatting (e.g. `**_~OE~_**` produces a Bold segment
/// containing the literal text `_~OE~_`). Use whichever decoration
/// matters most semantically.
pub fn parse_signex_markup(input: &str) -> Vec<RichSegment> {
    if input.is_empty() {
        return vec![];
    }

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut segments = Vec::new();
    let mut normal_buf = String::new();
    let mut i = 0usize;

    while i < len {
        // Escape sequence: \X produces a literal X for any sigil character.
        if bytes[i] == b'\\' && i + 1 < len {
            let next = bytes[i + 1];
            if matches!(
                next,
                b'*' | b'~' | b'^' | b'_' | b'\\' | b'[' | b']' | b'(' | b')'
            ) {
                normal_buf.push(next as char);
                i += 2;
                continue;
            }
            normal_buf.push('\\');
            i += 1;
            continue;
        }

        // Overbar: _~text~_ (Signex extension). Check before subscript ~text~
        // because the underscore disambiguates the longer form.
        if bytes[i] == b'_'
            && i + 1 < len
            && bytes[i + 1] == b'~'
            && let Some((content, next_index)) = read_overbar(input, i + 2)
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Overbar(content));
            i = next_index;
            continue;
        }

        // Bold: **text**
        if bytes[i] == b'*'
            && i + 1 < len
            && bytes[i + 1] == b'*'
            && let Some((content, next_index)) = read_paired_double(input, i + 2, b'*')
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Bold(content));
            i = next_index;
            continue;
        }

        // Italic: *text*
        if bytes[i] == b'*'
            && let Some((content, next_index)) = read_paired_single(input, i + 1, b'*')
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Italic(content));
            i = next_index;
            continue;
        }

        // Strikethrough: ~~text~~
        if bytes[i] == b'~'
            && i + 1 < len
            && bytes[i + 1] == b'~'
            && let Some((content, next_index)) = read_paired_double(input, i + 2, b'~')
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Strike(content));
            i = next_index;
            continue;
        }

        // Subscript: ~text~
        if bytes[i] == b'~'
            && let Some((content, next_index)) = read_paired_single(input, i + 1, b'~')
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Subscript(content));
            i = next_index;
            continue;
        }

        // Superscript: ^text^
        if bytes[i] == b'^'
            && let Some((content, next_index)) = read_paired_single(input, i + 1, b'^')
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Superscript(content));
            i = next_index;
            continue;
        }

        // Link: [label](url)
        if bytes[i] == b'['
            && let Some((label, after_label)) = read_paired_bracket(input, i + 1)
            && after_label < len
            && bytes[after_label] == b'('
            && let Some((url, next_index)) = read_paired_paren(input, after_label + 1)
        {
            flush_normal(&mut segments, &mut normal_buf);
            segments.push(RichSegment::Link { label, url });
            i = next_index;
            continue;
        }

        // Plain character — multi-byte UTF-8 safe.
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        normal_buf.push(ch);
        i += ch.len_utf8();
    }

    flush_normal(&mut segments, &mut normal_buf);
    segments
}

fn flush_normal(segments: &mut Vec<RichSegment>, buf: &mut String) {
    if !buf.is_empty() {
        segments.push(RichSegment::Normal(std::mem::take(buf)));
    }
}

/// Find the next single sigil byte and capture the content between. An
/// empty span is no span: a lone `**`, `~~` or `^^` stays literal text.
fn read_paired_single(input: &str, start: usize, sigil: u8) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            i += 1 + escaped.len_utf8();
            continue;
        }
        if bytes[i] == sigil {
            if i == start {
                return None;
            }
            let raw = &input[start..i];
            return Some((unescape(raw), i + 1));
        }
        let ch = input[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

/// Find a doubled sigil (e.g. `**` or `~~`) and capture the content between.
/// An empty span (`****`, `~~~~`) is no span and stays literal text.
fn read_paired_double(input: &str, start: usize, sigil: u8) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            i += 1 + escaped.len_utf8();
            continue;
        }
        if bytes[i] == sigil && bytes[i + 1] == sigil {
            if i == start {
                return None;
            }
            let raw = &input[start..i];
            return Some((unescape(raw), i + 2));
        }
        let ch = input[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

/// Read the body of an overbar `_~ ... ~_` (already past the opening `_~`).
/// An empty overbar `_~~_` is no span and stays literal text.
fn read_overbar(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            i += 1 + escaped.len_utf8();
            continue;
        }
        if bytes[i] == b'~' && bytes[i + 1] == b'_' {
            if i == start {
                return None;
            }
            let raw = &input[start..i];
            return Some((unescape(raw), i + 2));
        }
        let ch = input[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

fn read_paired_bracket(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            i += 1 + escaped.len_utf8();
            continue;
        }
        if bytes[i] == b']' {
            let raw = &input[start..i];
            return Some((unescape(raw), i + 1));
        }
        let ch = input[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

fn read_paired_paren(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            i += 1 + escaped.len_utf8();
            continue;
        }
        if bytes[i] == b')' {
            let raw = &input[start..i];
            return Some((unescape(raw), i + 1));
        }
        let ch = input[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

fn unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(escaped) = input[i + 1..].chars().next()
        {
            out.push(escaped);
            i += 1 + escaped.len_utf8();
            continue;
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn read_braced(input: &str, start_index: usize) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    let mut i = start_index;
    let mut depth = 1usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&input[start_index..i], i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn read_parenthesized(input: &str, start_index: usize) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    let mut i = start_index;
    let mut depth = 1usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&input[start_index..i], i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn starts_with_ascii_ci(haystack: &[u8], start: usize, needle: &[u8]) -> bool {
    if start + needle.len() > haystack.len() {
        return false;
    }
    haystack[start..start + needle.len()]
        .iter()
        .zip(needle.iter())
        .all(|(h, n)| h.eq_ignore_ascii_case(n))
}

/// The stored text `key` is bound to in `table` (a designator, a pin's
/// net), as written: never evaluated.
fn lookup_text(table: Option<&dyn Resolver>, key: &str) -> Option<String> {
    match table?.resolve(key).ok()?? {
        Binding::Text(text) => Some(text.into_owned()),
        Binding::Value(value) => Some(value.to_string()),
        Binding::Expr(_) => None,
    }
}

/// What the variable `key` shows through the one variable model: a
/// literal as written, an `=` expression evaluated. One that does not
/// evaluate leaves the markup unresolved.
fn lookup_variable(model: Option<&dyn Resolver>, key: &str) -> Option<String> {
    variable_text(model?, key)?.ok()
}

fn eval_dollar_expression(expr: &str, ctx: &ExpressionEvalContext<'_>) -> Option<String> {
    if expr.is_empty() {
        return None;
    }

    if let Some((head, tail)) = expr.split_once(':')
        && head.trim().eq_ignore_ascii_case("refdes")
    {
        let key = tail.trim();
        if key.is_empty() || key.eq_ignore_ascii_case("self") || key.eq_ignore_ascii_case("current")
        {
            return ctx.current_refdes.map(ToString::to_string);
        }
        if let Some(v) = lookup_text(ctx.refdes_variables, key) {
            return Some(v);
        }
        return None;
    }

    if expr.eq_ignore_ascii_case("refdes") || expr.eq_ignore_ascii_case("reference") {
        return ctx.current_refdes.map(ToString::to_string);
    }
    if expr.eq_ignore_ascii_case("value") {
        return ctx.current_value.map(ToString::to_string);
    }

    lookup_variable(ctx.at_variables, expr)
}

fn eval_at_expression(expr: &str, ctx: &ExpressionEvalContext<'_>) -> Option<String> {
    if expr.is_empty() {
        return None;
    }

    if expr.eq_ignore_ascii_case("refdes") || expr.eq_ignore_ascii_case("reference") {
        return ctx.current_refdes.map(ToString::to_string);
    }
    if expr.eq_ignore_ascii_case("value") {
        return ctx.current_value.map(ToString::to_string);
    }
    lookup_variable(ctx.at_variables, expr)
}

fn eval_net_name(expr: &str, ctx: &ExpressionEvalContext<'_>) -> Option<String> {
    let mut pin_key = expr.trim();
    if pin_key.is_empty() || pin_key.eq_ignore_ascii_case("pin") {
        pin_key = ctx.current_pin?;
    }
    lookup_text(ctx.net_name_by_pin, pin_key)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variables::{Layered, TextTable};
    use std::collections::{BTreeMap, HashMap};

    #[test]
    fn plain_text() {
        assert_eq!(
            parse_signex_markup("Hello"),
            vec![RichSegment::Normal("Hello".into())]
        );
    }

    #[test]
    fn empty_input() {
        assert_eq!(parse_signex_markup(""), Vec::<RichSegment>::new());
    }

    #[test]
    fn bold() {
        assert_eq!(
            parse_signex_markup("**bold**"),
            vec![RichSegment::Bold("bold".into())]
        );
    }

    #[test]
    fn italic() {
        assert_eq!(
            parse_signex_markup("*italic*"),
            vec![RichSegment::Italic("italic".into())]
        );
    }

    #[test]
    fn strike() {
        assert_eq!(
            parse_signex_markup("~~gone~~"),
            vec![RichSegment::Strike("gone".into())]
        );
    }

    #[test]
    fn superscript() {
        assert_eq!(
            parse_signex_markup("V^+^"),
            vec![
                RichSegment::Normal("V".into()),
                RichSegment::Superscript("+".into()),
            ]
        );
    }

    #[test]
    fn subscript() {
        assert_eq!(
            parse_signex_markup("V~CC~"),
            vec![
                RichSegment::Normal("V".into()),
                RichSegment::Subscript("CC".into()),
            ]
        );
    }

    #[test]
    fn overbar() {
        assert_eq!(
            parse_signex_markup("_~RESET~_"),
            vec![RichSegment::Overbar("RESET".into())]
        );
    }

    #[test]
    fn link() {
        assert_eq!(
            parse_signex_markup("[click](https://example.com)"),
            vec![RichSegment::Link {
                label: "click".into(),
                url: "https://example.com".into(),
            }]
        );
    }

    #[test]
    fn escape_sigils() {
        // Escape sigils with backslash: each escape consumes exactly one
        // sigil character. To escape a multi-char sigil like `~~`, escape
        // each tilde individually.
        assert_eq!(
            parse_signex_markup(r"\*literal\*"),
            vec![RichSegment::Normal("*literal*".into())]
        );
        assert_eq!(
            parse_signex_markup(r"\~\~not strike\~\~"),
            vec![RichSegment::Normal("~~not strike~~".into())]
        );
        assert_eq!(
            parse_signex_markup(r"\_\~not overbar\~\_"),
            vec![RichSegment::Normal("_~not overbar~_".into())]
        );
    }

    fn assert_escaped_unicode_span(open: &str, close: &str, segment: fn(String) -> RichSegment) {
        for text in ["Ölçüm", "µA", "測定", "🦀"] {
            let input = format!("before {open}\\{text}{close} after");
            assert_eq!(
                parse_signex_markup(&input),
                vec![
                    RichSegment::Normal("before ".into()),
                    segment(text.into()),
                    RichSegment::Normal(" after".into()),
                ],
                "{input:?}",
            );
        }
    }

    #[test]
    fn escaped_unicode_in_single_sigil_spans() {
        assert_escaped_unicode_span("*", "*", RichSegment::Italic);
        assert_escaped_unicode_span("~", "~", RichSegment::Subscript);
        assert_escaped_unicode_span("^", "^", RichSegment::Superscript);
    }

    #[test]
    fn escaped_unicode_in_double_sigil_spans() {
        assert_escaped_unicode_span("**", "**", RichSegment::Bold);
        assert_escaped_unicode_span("~~", "~~", RichSegment::Strike);
    }

    #[test]
    fn escaped_unicode_in_overbar() {
        assert_escaped_unicode_span("_~", "~_", RichSegment::Overbar);
    }

    #[test]
    fn escaped_unicode_in_link_label() {
        for text in ["Ölçüm", "µA", "測定", "🦀"] {
            assert_eq!(
                parse_signex_markup(&format!("[\\{text}](url)")),
                vec![RichSegment::Link {
                    label: text.into(),
                    url: "url".into()
                }],
            );
        }
    }

    #[test]
    fn escaped_unicode_in_link_url() {
        for text in ["Ölçüm", "µA", "測定", "🦀"] {
            assert_eq!(
                parse_signex_markup(&format!("[label](https://example.com/\\{text})")),
                vec![RichSegment::Link {
                    label: "label".into(),
                    url: format!("https://example.com/{text}"),
                }],
            );
        }
    }

    #[test]
    fn escaped_unicode_in_unfinished_markup_stays_literal() {
        for prefix in ["*", "~", "^", "_~", "[", "[label]("] {
            for text in ["Ö", "測", "🦀"] {
                for suffix in ["", "\\"] {
                    let input = format!("{prefix}\\{text}{suffix}");
                    assert_eq!(
                        parse_signex_markup(&input),
                        vec![RichSegment::Normal(input)]
                    );
                }
            }
        }
    }

    /// Pins existing behaviour, not a spec decision: outside a span only a
    /// sigil can be escaped (`\µA` keeps its backslash), while inside a span
    /// any character can (`*\Ölçüm*` gives `Ölçüm`).
    #[test]
    fn unicode_and_ascii_escaping_keep_existing_boundaries() {
        for (input, expected) in [
            (r"\µA", RichSegment::Normal(r"\µA".into())),
            (r"µA\", RichSegment::Normal("µA\\".into())),
            (r"*µ\*A*", RichSegment::Italic("µ*A".into())),
            (r"**µ\*\*A**", RichSegment::Bold("µ**A".into())),
            (r"_~µ\~\_A~_", RichSegment::Overbar("µ~_A".into())),
            (r"*\\µA*", RichSegment::Italic(r"\µA".into())),
            (r"*\A\B*", RichSegment::Italic("AB".into())),
            (r"*µA\*", RichSegment::Normal("*µA*".into())),
            (
                r"[µ\]A](u\)rl)",
                RichSegment::Link {
                    label: "µ]A".into(),
                    url: "u)rl".into(),
                },
            ),
        ] {
            assert_eq!(parse_signex_markup(input), vec![expected], "{input:?}");
        }
    }

    #[test]
    fn mixed_overbar_and_subscript() {
        // _~OE~_~0~ → overbar OE + subscript 0
        assert_eq!(
            parse_signex_markup("_~OE~_~0~"),
            vec![
                RichSegment::Overbar("OE".into()),
                RichSegment::Subscript("0".into()),
            ]
        );
    }

    #[test]
    fn unmatched_sigil_is_literal() {
        // No closing sigil → consume as literal.
        assert_eq!(
            parse_signex_markup("a*b"),
            vec![RichSegment::Normal("a*b".into())]
        );
    }

    /// #3756: an unclosed doubled sigil is literal text, not an empty span.
    #[test]
    fn unclosed_doubled_sigil_is_literal() {
        for input in ["a**b", "**", "x~~y", "~~", "a^^b", "^^"] {
            assert_eq!(
                parse_signex_markup(input),
                vec![RichSegment::Normal(input.into())],
                "{input:?}"
            );
        }
    }

    /// #3756: an empty bold span `****` is literal text, not an empty span.
    #[test]
    fn empty_bold_is_literal() {
        assert_eq!(
            parse_signex_markup("a****b"),
            vec![RichSegment::Normal("a****b".into())]
        );
    }

    /// #3756: an empty strikethrough `~~~~` is literal text.
    #[test]
    fn empty_strikethrough_is_literal() {
        assert_eq!(
            parse_signex_markup("a~~~~b"),
            vec![RichSegment::Normal("a~~~~b".into())]
        );
    }

    /// #3756: an empty overbar `_~~_` is literal text.
    #[test]
    fn empty_overbar_is_literal() {
        assert_eq!(
            parse_signex_markup("a_~~_b"),
            vec![RichSegment::Normal("a_~~_b".into())]
        );
    }

    /// #3756: a U+0000 in the text keeps everything after it.
    #[test]
    fn nul_character_keeps_the_rest_of_the_text() {
        assert_eq!(
            parse_signex_markup("A\0B"),
            vec![RichSegment::Normal("A\0B".into())]
        );
        assert_eq!(
            parse_signex_markup("*A\0B* c"),
            vec![
                RichSegment::Italic("A\0B".into()),
                RichSegment::Normal(" c".into()),
            ]
        );
        assert_eq!(
            parse_signex_markup("[a\0b](u\0rl)"),
            vec![RichSegment::Link {
                label: "a\0b".into(),
                url: "u\0rl".into(),
            }]
        );
        let ctx = ExpressionEvalContext::default();
        assert_eq!(evaluate_expressions("A\0B @{x}", &ctx), "A\0B @{x}");
    }

    #[test]
    fn evaluates_refdes_and_at_variables() {
        let mut at = HashMap::new();
        at.insert("Comment".to_string(), "Decoupling".to_string());
        let mut refdes = HashMap::new();
        refdes.insert("U1_UUID".to_string(), "U1".to_string());
        let (at_table, refdes_table) = (TextTable(&at), TextTable(&refdes));

        let ctx = ExpressionEvalContext {
            current_refdes: Some("U7"),
            at_variables: Some(&at_table),
            refdes_variables: Some(&refdes_table),
            ..ExpressionEvalContext::default()
        };

        let out = evaluate_expressions("${refdes:self} @{Comment} ${refdes:U1_UUID}", &ctx);
        assert_eq!(out, "U7 Decoupling U1");
    }

    #[test]
    fn evaluates_cell_and_net_name() {
        let mut nets = HashMap::new();
        nets.insert("A1".to_string(), "ADC_IN".to_string());
        let net_table = TextTable(&nets);
        let ctx = ExpressionEvalContext {
            current_pin: Some("A1"),
            cell: Some("2"),
            net_name_by_pin: Some(&net_table),
            ..ExpressionEvalContext::default()
        };

        let out = evaluate_expressions("CELL() NET_NAME(pin)", &ctx);
        assert_eq!(out, "2 ADC_IN");
    }

    #[test]
    fn unresolved_expressions_are_preserved() {
        let ctx = ExpressionEvalContext::default();
        let out = evaluate_expressions("${refdes:U1} @{foo} NET_NAME(1)", &ctx);
        assert_eq!(out, "${refdes:U1} @{foo} NET_NAME(1)");
    }

    /// #1987: `${name}` and `@{name}` read the one variable model; a part
    /// field shadows a sheet variable, which shadows a project variable, and
    /// an `=` value is evaluated.
    #[test]
    fn both_lookups_read_the_layered_variable_model() {
        let part = HashMap::from([("Tolerance".to_string(), "1%".to_string())]);
        let sheet = BTreeMap::from([("VCC".to_string(), "3.3V".to_string())]);
        let project = BTreeMap::from([
            ("VCC".to_string(), "5V".to_string()),
            ("VREF".to_string(), "= VCC / 2".to_string()),
            ("LOOP".to_string(), "= LOOP + 1".to_string()),
        ]);
        let (part_t, sheet_t, project_t) =
            (TextTable(&part), TextTable(&sheet), TextTable(&project));
        let model = Layered::new(vec![&part_t as &dyn Resolver, &sheet_t, &project_t]);
        let ctx = ExpressionEvalContext {
            at_variables: Some(&model),
            ..ExpressionEvalContext::default()
        };
        assert_eq!(
            evaluate_expressions("@{VREF} ${VREF} @{tolerance} ${VCC}", &ctx),
            "1.65V 1.65V 1% 3.3V"
        );
        // A cycle leaves the markup as written.
        assert_eq!(evaluate_expressions("@{LOOP}", &ctx), "@{LOOP}");
    }
}
