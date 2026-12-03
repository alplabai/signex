//! Fields in braces in a computed BOM column's expression (#3463, mockup
//! row 218): `= {Power} * {Qty}`, `= {Unit Cost} * 2`. A field name in
//! braces may hold spaces or any other character but `{` and `}`. A bare
//! name (`= Power * Qty`) is still read as before, so an expression saved
//! before braces keeps its meaning; both may be mixed in one expression.
//!
//! The expression engine knows no braces. [`unbrace`] turns each braced
//! field into a name it reads: the field name itself when it is a plain
//! identifier, else a stand-in the BOM engine resolves to the field.
//! The saved text is always the expression as typed, braces included.

use crate::variables::{is_reserved_variable_name, is_variable_name};

/// An expression with its braced fields turned into names the engine reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unbraced {
    /// The expression with each `{Field}` replaced: by `Field` when it is a
    /// plain identifier that is not a constant (`pi`), else by a stand-in.
    pub source: String,
    /// Each stand-in in `source` with the field name it reads, in order.
    pub stand_ins: Vec<(String, String)>,
}

impl Unbraced {
    /// The field a name of `source` reads: the field of a stand-in, else
    /// the name itself.
    pub fn field<'a>(&'a self, name: &'a str) -> &'a str {
        self.stand_ins
            .iter()
            .find(|(stand_in, _)| stand_in == name)
            .map_or(name, |(_, field)| field.as_str())
    }

    /// `text` (an engine message about `source`) with each stand-in written
    /// as its field in braces, so a reason names what the user typed.
    pub fn explain(&self, text: &str) -> String {
        self.stand_ins
            .iter()
            .fold(text.to_string(), |text, (stand_in, field)| {
                text.replace(stand_in.as_str(), &format!("{{{field}}}"))
            })
    }
}

/// The stand-in of the `index`th braced field that is not an identifier.
/// The closing `__` keeps one stand-in from being the start of another
/// (`_1__` is not the start of `_10__`).
fn stand_in(index: usize) -> String {
    format!("__bom_field_{index}__")
}

/// `expression` with its braced fields turned into names (see [`Unbraced`]).
/// Refused for a `{` without its `}`, a `}` without its `{`, a `{` inside
/// braces, and braces with no name between them.
pub fn unbrace(expression: &str) -> Result<Unbraced, String> {
    let mut out = Unbraced::default();
    let mut rest = expression;
    while let Some(open) = rest.find(['{', '}']) {
        if rest[open..].starts_with('}') {
            return Err("a `}` has no `{` before it".into());
        }
        out.source.push_str(&rest[..open]);
        let inner = &rest[open + 1..];
        let close = inner
            .find(['{', '}'])
            .filter(|&at| inner[at..].starts_with('}'))
            .ok_or_else(|| "a `{` has no `}` after it".to_string())?;
        let field = inner[..close].trim();
        if field.is_empty() {
            return Err("put a field name between `{` and `}`".into());
        }
        if is_variable_name(field) && !is_reserved_variable_name(field) {
            out.source.push_str(field);
        } else {
            let name = stand_in(out.stand_ins.len());
            out.source.push_str(&name);
            out.stand_ins.push((name, field.to_string()));
        }
        rest = &inner[close + 1..];
    }
    out.source.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_braced_identifier_becomes_the_bare_name() {
        let read = unbrace("= {Power} * {Qty}").unwrap();
        assert_eq!(read.source, "= Power * Qty");
        assert!(read.stand_ins.is_empty());
    }

    #[test]
    fn bare_names_are_kept_as_written() {
        let read = unbrace("= Qty * 100").unwrap();
        assert_eq!(read.source, "= Qty * 100");
        assert!(read.stand_ins.is_empty());
    }

    #[test]
    fn a_field_with_a_space_or_a_constant_name_reads_through_a_stand_in() {
        let read = unbrace("= { Unit Cost } * {pi} + Qty").unwrap();
        assert_eq!(read.source, "= __bom_field_0__ * __bom_field_1__ + Qty");
        assert_eq!(read.field("__bom_field_0__"), "Unit Cost");
        assert_eq!(read.field("__bom_field_1__"), "pi");
        assert_eq!(read.field("Qty"), "Qty");
        assert_eq!(
            read.explain("unknown parameter '__bom_field_0__'"),
            "unknown parameter '{Unit Cost}'"
        );
    }

    #[test]
    fn unmatched_or_empty_braces_are_refused() {
        for bad in ["= {Qty", "= Qty}", "= {}", "= { }", "= {a{b}}", "= }{"] {
            assert!(unbrace(bad).is_err(), "{bad}");
        }
    }
}
