//! Puts `'''` literal blocks into emitted TOML in place of the placeholder
//! values a writer serialised for them (pin and pad tables, sim bodies,
//! embedded model data).

/// A splice refused: placeholder `index` was not found exactly once as the
/// value of a whole `key = ` line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Misplaced {
    pub index: usize,
}

/// The placeholder value a writer serialises for block `index`.
pub(crate) fn placeholder(prefix: &str, index: usize) -> String {
    format!("{prefix}{index}__")
}

/// Writes `payload` as a `'''` literal block whose opener sits alone on
/// its line.
pub(crate) fn literal_block(filled: &mut String, payload: &str) {
    filled.push_str("'''\n");
    filled.push_str(payload);
    filled.push_str("'''");
}

/// `out` with the value of each whole `key = "<placeholder i>"` line
/// replaced by `write_block(payloads[i])`, in one pass over `out`.
///
/// Only a whole line matches, so a name or parameter that spells a
/// placeholder is kept as written. Each placeholder must match exactly
/// once: a second such line (a multi-line string that spells one) or a
/// missing one refuses the splice rather than write a wrong file.
pub(crate) fn splice_literal_blocks(
    out: &str,
    key: &str,
    prefix: &str,
    payloads: &[&str],
    write_block: fn(&mut String, &str),
) -> Result<String, Misplaced> {
    let opener = format!("\"{prefix}");
    let line_head = format!("\n{key} = ");
    let mut seen = vec![false; payloads.len()];
    let mut spans: Vec<(usize, usize, usize)> = Vec::with_capacity(payloads.len());
    for (at, _) in out.match_indices(&opener) {
        let Some((index, stop)) = quoted_placeholder_at(out, at + opener.len(), payloads.len())
        else {
            continue;
        };
        let after = &out[stop..];
        let whole_line =
            out[..at].ends_with(&line_head) && (after.is_empty() || after.starts_with('\n'));
        if !whole_line {
            continue;
        }
        if seen[index] {
            return Err(Misplaced { index });
        }
        seen[index] = true;
        spans.push((at, stop, index));
    }
    if let Some(index) = seen.iter().position(|found| !found) {
        return Err(Misplaced { index });
    }
    let extra: usize = payloads.iter().map(|p| p.len() + "'''\n'''".len()).sum();
    let mut filled = String::with_capacity(out.len() + extra);
    let mut from = 0;
    for (start, stop, index) in spans {
        filled.push_str(&out[from..start]);
        write_block(&mut filled, payloads[index]);
        from = stop;
    }
    filled.push_str(&out[from..]);
    Ok(filled)
}

/// The index and end of a placeholder whose digits start at `digits_at`
/// (just past the quote and prefix) and close with `__"`, when the index is
/// one of the `count` blocks and spelled as the writer spells it.
fn quoted_placeholder_at(out: &str, digits_at: usize, count: usize) -> Option<(usize, usize)> {
    let rest = &out[digits_at..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let spelled = &rest[..digits];
    if spelled.is_empty() || (spelled.len() > 1 && spelled.starts_with('0')) {
        return None;
    }
    if !rest[digits..].starts_with("__\"") {
        return None;
    }
    let index: usize = spelled.parse().ok()?;
    (index < count).then_some((index, digits_at + digits + "__\"".len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "__PH_";

    fn splice(out: &str, payloads: &[&str]) -> Result<String, Misplaced> {
        splice_literal_blocks(out, "body", PREFIX, payloads, literal_block)
    }

    #[test]
    fn each_placeholder_line_takes_its_block() {
        let out = "[[a]]\nname = \"x\"\nbody = \"__PH_0__\"\n[[a]]\nbody = \"__PH_1__\"\n";
        assert_eq!(
            splice(out, &["A\n", "B\n"]).expect("splices"),
            "[[a]]\nname = \"x\"\nbody = '''\nA\n'''\n[[a]]\nbody = '''\nB\n'''\n"
        );
    }

    #[test]
    fn another_field_spelling_a_placeholder_is_kept() {
        let out = "name = \"__PH_0__\"\nbody = \"__PH_0__\"\n";
        assert_eq!(
            splice(out, &["A\n"]).expect("splices"),
            "name = \"__PH_0__\"\nbody = '''\nA\n'''\n"
        );
    }

    #[test]
    fn a_second_line_with_the_same_placeholder_refuses() {
        let out = "body = \"x\"\nbody = \"__PH_0__\"\nbody = \"__PH_0__\"\n";
        assert_eq!(splice(out, &["A\n"]), Err(Misplaced { index: 0 }));
    }

    #[test]
    fn a_missing_placeholder_refuses() {
        let out = "\nbody = \"__PH_0__\"\n";
        assert_eq!(splice(out, &["A\n", "B\n"]), Err(Misplaced { index: 1 }));
    }

    #[test]
    fn text_that_only_resembles_a_placeholder_is_left_alone() {
        let out = "name = \"__PH_00__ __PH_7__ \\\"__PH_0__\\\"\"\nbody = \"__PH_0__\"\n";
        assert_eq!(
            splice(out, &["A\n"]).expect("splices"),
            "name = \"__PH_00__ __PH_7__ \\\"__PH_0__\\\"\"\nbody = '''\nA\n'''\n"
        );
    }

    #[test]
    fn the_payload_is_not_scanned_for_placeholders() {
        let out = "\nbody = \"__PH_0__\"\nbody = \"__PH_1__\"\n";
        assert_eq!(
            splice(out, &["\"__PH_1__\"\n", "B\n"]).expect("splices"),
            "\nbody = '''\n\"__PH_1__\"\n'''\nbody = '''\nB\n'''\n"
        );
    }
}
