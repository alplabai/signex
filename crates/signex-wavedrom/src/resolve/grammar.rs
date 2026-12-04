//! Reading one edge string.
//!
//! The stock form is upstream's: the first word is `<from><connector><to>`
//! with one-character node letters, and the rest after one separator is the
//! label. The extended edge syntax names an end as `signal:cell`
//! (Signal:Cell), where the signal is a name made of letters, digits, `_`
//! and `#`, or any name in double quotes (`"D[3]":2`), and the cell is a
//! 0-based wave character index. It is used when the edge starts with `"`
//! or its first word holds a `:`; spaces may then surround the connector,
//! and either end may still be a node letter (`a~>ack:3`).

/// One end of an edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Endpoint {
    Node(char),
    Cell { signal: String, cell: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EdgeSpec {
    pub from: Endpoint,
    pub to: Endpoint,
    pub shape: String,
    pub label: String,
}

/// A Signal:Cell edge that does not follow the grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InvalidEdge;

/// Connector characters.
const CONNECTOR: &str = "~-<>|+";
/// The longest connector (`<-|->`).
const CONNECTOR_MAX: usize = 5;

/// Reads `text`; `None` for an empty edge, which draws nothing (upstream).
pub(crate) fn parse(text: &str) -> Result<Option<EdgeSpec>, InvalidEdge> {
    let body = text.trim_start();
    let Some(word) = body.split_whitespace().next() else {
        return Ok(None);
    };
    if body.starts_with('"') || word.contains(':') {
        return cell_form(body).map(Some);
    }
    Ok(stock_form(body, word))
}

/// Upstream's form: `from` is the word's first character, `to` its last,
/// the connector what lies between.
fn stock_form(body: &str, word: &str) -> Option<EdgeSpec> {
    let chars: Vec<char> = word.chars().collect();
    let from = *chars.first()?;
    let to = *chars.last()?;
    let shape: String = if chars.len() > 2 {
        chars.get(1..chars.len() - 1)?.iter().collect()
    } else {
        String::new()
    };
    let label: String = body.get(word.len()..)?.chars().skip(1).collect();
    Some(EdgeSpec {
        from: Endpoint::Node(from),
        to: Endpoint::Node(to),
        shape,
        label,
    })
}

fn cell_form(body: &str) -> Result<EdgeSpec, InvalidEdge> {
    let mut rest = body;
    let from = endpoint(&mut rest)?;
    rest = rest.trim_start();
    let shape_len = rest
        .find(|c: char| !CONNECTOR.contains(c))
        .unwrap_or(rest.len());
    if shape_len == 0 || shape_len > CONNECTOR_MAX {
        return Err(InvalidEdge);
    }
    let shape = rest.get(..shape_len).ok_or(InvalidEdge)?.to_string();
    rest = rest.get(shape_len..).ok_or(InvalidEdge)?.trim_start();
    let to = endpoint(&mut rest)?;
    if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
        return Err(InvalidEdge);
    }
    Ok(EdgeSpec {
        from,
        to,
        shape,
        label: rest.trim().to_string(),
    })
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '#'
}

fn is_name_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '#'
}

/// One end at the start of `rest`, which moves past it.
fn endpoint(rest: &mut &str) -> Result<Endpoint, InvalidEdge> {
    if let Some(after) = rest.strip_prefix('"') {
        let close = after.find('"').ok_or(InvalidEdge)?;
        let signal = after.get(..close).ok_or(InvalidEdge)?.to_string();
        *rest = after.get(close + 1..).ok_or(InvalidEdge)?;
        let cell = cell_index(rest)?.ok_or(InvalidEdge)?;
        return Ok(Endpoint::Cell { signal, cell });
    }
    let first = rest.chars().next().ok_or(InvalidEdge)?;
    if is_name_start(first) {
        let len = rest.find(|c: char| !is_name_part(c)).unwrap_or(rest.len());
        let name = rest.get(..len).ok_or(InvalidEdge)?;
        *rest = rest.get(len..).ok_or(InvalidEdge)?;
        if let Some(cell) = cell_index(rest)? {
            return Ok(Endpoint::Cell {
                signal: name.to_string(),
                cell,
            });
        }
        return if len == 1 {
            Ok(Endpoint::Node(first))
        } else {
            Err(InvalidEdge)
        };
    }
    if first.is_whitespace() || CONNECTOR.contains(first) || first == ':' {
        return Err(InvalidEdge);
    }
    *rest = rest.get(first.len_utf8()..).ok_or(InvalidEdge)?;
    Ok(Endpoint::Node(first))
}

/// `:<digits>` at the start of `rest`, if there.
fn cell_index(rest: &mut &str) -> Result<Option<usize>, InvalidEdge> {
    let Some(after) = rest.strip_prefix(':') else {
        return Ok(None);
    };
    let digits = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    if digits == 0 || digits > 9 {
        return Err(InvalidEdge);
    }
    let cell = after
        .get(..digits)
        .and_then(|text| text.parse().ok())
        .ok_or(InvalidEdge)?;
    *rest = after.get(digits..).ok_or(InvalidEdge)?;
    Ok(Some(cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(signal: &str, cell: usize) -> Endpoint {
        Endpoint::Cell {
            signal: signal.to_string(),
            cell,
        }
    }

    #[test]
    fn stock_edges_read_as_upstream() {
        let spec = parse("c-~>d time 3");
        assert_eq!(
            spec,
            Ok(Some(EdgeSpec {
                from: Endpoint::Node('c'),
                to: Endpoint::Node('d'),
                shape: "-~>".to_string(),
                label: "time 3".to_string(),
            }))
        );
        assert_eq!(parse("  "), Ok(None));
    }

    #[test]
    fn signal_cell_edges_read_both_ends_and_the_label() {
        let spec = parse("req:2 ~> ack:3  t_ack").ok().flatten();
        assert_eq!(spec.as_ref().map(|s| s.from.clone()), Some(cell("req", 2)));
        assert_eq!(spec.as_ref().map(|s| s.to.clone()), Some(cell("ack", 3)));
        assert_eq!(spec.map(|s| s.label), Some("t_ack".to_string()));
    }

    #[test]
    fn quoted_names_and_mixed_ends() {
        let spec = parse("\"D[3]\":2~>ACK:4").ok().flatten();
        assert_eq!(spec.as_ref().map(|s| s.from.clone()), Some(cell("D[3]", 2)));
        let spec = parse("a<->CS#:7 pulse").ok().flatten();
        assert_eq!(
            spec.as_ref().map(|s| s.from.clone()),
            Some(Endpoint::Node('a'))
        );
        assert_eq!(spec.map(|s| s.to), Some(cell("CS#", 7)));
    }

    #[test]
    fn malformed_signal_cell_edges_are_invalid() {
        assert_eq!(parse("req:~>ack:1"), Err(InvalidEdge));
        assert_eq!(parse("req:1 ack:2"), Err(InvalidEdge));
        assert_eq!(parse("req:1~>ack"), Err(InvalidEdge));
        assert_eq!(parse("\"open:1~>a"), Err(InvalidEdge));
        assert_eq!(parse("a:1~~~~~~>b:2"), Err(InvalidEdge));
    }
}
