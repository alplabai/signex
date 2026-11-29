//! The diff text of a footprint file (#3109).

use super::*;

fn file_with_model(step: &[u8]) -> (String, String) {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let fp = Footprint::with_identity("SOIC-8", Uuid::from_u128(1), stamp);
    let mut file = FootprintFile::with_identity(fp, Uuid::from_u128(2), stamp);
    let uuid = file.footprints[0].uuid;
    let hash = file
        .attach_step_model(uuid, "SOIC-8.step", step)
        .unwrap()
        .content_hash;
    (file.to_toml_string().unwrap(), hash)
}

#[test]
fn each_model_data_block_becomes_one_summary_line() {
    let step: Vec<u8> = (0..20_000u32).flat_map(|i| i.to_le_bytes()).collect();
    let (text, hash) = file_with_model(&step);
    let shown = textconv_footprint_text(&text);
    let expected = format!(
        "data = <deflate+base64, {} bytes, sha256 {}…>\n",
        step.len(),
        &hash[..12]
    );
    assert!(shown.contains(&expected), "{shown}");
    assert!(shown.contains(&format!("hash = \"{hash}\"\n")), "{shown}");
    assert!(!shown.contains("'''\n'''"), "{shown}");
    assert!(shown.ends_with(&expected), "the block was last: {shown}");
    // Everything before the data block is kept byte for byte.
    let head = text.split("data = '''").next().unwrap();
    assert!(shown.starts_with(head));
    assert!(shown.len() < text.len());
}

#[test]
fn a_changed_model_differs_in_its_hash_size_and_summary_lines_only() {
    let (a, _) = file_with_model(b"first model");
    let (b, _) = file_with_model(b"second model, longer");
    let (a, b) = (textconv_footprint_text(&a), textconv_footprint_text(&b));
    let differing: Vec<(&str, &str)> = a.lines().zip(b.lines()).filter(|(x, y)| x != y).collect();
    assert_eq!(a.lines().count(), b.lines().count());
    assert_eq!(
        differing.len(),
        4,
        "attachment hash, entry hash, size and summary: {differing:?}"
    );
}

#[test]
fn text_without_models_is_unchanged() {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("R0603", Uuid::from_u128(1), stamp);
    fp.pads.push(Pad::default());
    let text = FootprintFile::with_identity(fp, Uuid::from_u128(2), stamp)
        .to_toml_string()
        .unwrap();
    assert_eq!(textconv_footprint_text(&text), text);
    assert_eq!(
        textconv_footprint_text("data = '''\nx\n'''\n"),
        "data = '''\nx\n'''\n"
    );
    assert_eq!(textconv_footprint_text(""), "");
}

#[test]
fn an_unclosed_data_block_is_printed_as_it_is() {
    let text = "[[models]]\nhash = \"ab\"\ndata = '''\nAAAA\nBBBB\n";
    assert_eq!(textconv_footprint_text(text), text);
}

/// The parser, not the look of a line, decides what is model data: text that
/// does not parse comes back as it is, and a `data` key of another table is
/// not summarised.
#[test]
fn only_a_models_entrys_data_as_the_parser_reads_it_is_summarised() {
    let broken = "[[models]]\nhash = \"ab\"\n[not a header\nsize = 3\ndata = '''\nAAAA\n'''\n";
    assert_eq!(summarise_footprint_text(broken), None);
    assert_eq!(textconv_footprint_text(broken), broken);
    let other = "[[models]]\nhash = \"ab\"\n[[footprints]]\ndata = '''\nAAAA\n'''\n";
    assert_eq!(textconv_footprint_text(other), other);
}

/// A string that holds what looks like a model block is kept verbatim.
#[test]
fn a_model_block_inside_a_string_is_kept_verbatim() {
    let text = "[file]\nnotes = \"\"\"\n[[models]]\nhash = \"ab\"\nsize = 3\ndata = '''\nQUFBQQ==\n'''\n\"\"\"\n";
    assert_eq!(textconv_footprint_text(text), text);
}

/// The summary's hash and size are the data's own: data swapped under an
/// entry keeps the entry's `hash` line but its summary changes and says the
/// declared values do not match.
#[test]
fn data_that_does_not_match_its_declared_hash_says_so() {
    let (a, hash_a) = file_with_model(b"first model");
    let (b, hash_b) = file_with_model(b"second model, longer");
    let data = |text: &str| -> String {
        let start = text.find("data = '''").unwrap();
        text[start..].to_owned()
    };
    let forged = a.replace(&data(&a), &data(&b));
    let shown = textconv_footprint_text(&forged);
    let expected = format!(
        "data = <deflate+base64, 20 bytes, sha256 {}…, declared size 11 does not match the data, \
         declared hash {}… does not match the data>\n",
        &hash_b[..12],
        &hash_a[..12]
    );
    assert!(shown.ends_with(&expected), "{shown}");
    assert_ne!(shown, textconv_footprint_text(&a));
}

/// Data that does not decode shows the hash of its text, so any change to it
/// changes the summary.
#[test]
fn data_that_does_not_decode_shows_the_hash_of_its_text() {
    let text = |data: &str| {
        format!(
            "[[models]]\nhash = \"ab\"\nencoding = \"deflate+base64\"\nsize = 3\ndata = '''\n{data}\n'''\n"
        )
    };
    let (one, two) = (
        textconv_footprint_text(&text("AAAA")),
        textconv_footprint_text(&text("BBBB")),
    );
    assert!(one.contains("does not decode"), "{one}");
    assert!(one.contains("text sha256 "), "{one}");
    assert_ne!(one, two);
    assert!(!one.contains("AAAA"), "{one}");
}
