use super::csv::parse;
use super::*;

fn nets(file: &PinFile) -> Vec<(&str, &str, usize)> {
    (file.assignments.iter())
        .map(|a| (a.key.text(), a.net.as_str(), a.line))
        .collect()
}

#[test]
fn each_pin_header_picks_its_key_kind() {
    for (title, number, name, either) in [
        ("pin", false, false, true),
        ("Pin Number", true, false, false),
        ("  PIN NAME ", false, true, false),
        ("Ball", true, false, false),
        ("Package Pin", true, false, false),
    ] {
        let text = format!("{title},net\nA1,CLK\n");
        let file = parse(text.as_bytes()).expect(title);
        let key = &file.assignments[0].key;
        assert_eq!(matches!(key, PinKey::Number(_)), number, "{title}");
        assert_eq!(matches!(key, PinKey::Name(_)), name, "{title}");
        assert_eq!(matches!(key, PinKey::Either(_)), either, "{title}");
    }
}

#[test]
fn each_net_header_is_accepted() {
    for title in ["Net", "SIGNAL", " net name", "Label"] {
        let text = format!("pin,{title}\nA1,CLK\n");
        let file = parse(text.as_bytes()).expect(title);
        assert_eq!(nets(&file), [("A1", "CLK", 2)], "{title}");
    }
}

#[test]
fn extra_columns_are_ignored_and_the_header_may_follow_blank_lines() {
    let file = parse(b"\n\nnotes,Signal,Pin,voltage\nx,CLK,A1,3.3\ny,RST,B2,1.8\n").expect("parse");
    assert_eq!(nets(&file), [("A1", "CLK", 4), ("B2", "RST", 5)]);
}

#[test]
fn semicolon_and_tab_files_read_like_comma_files() {
    let semi = parse(b"Pin;Net\nA1;CLK\nB2;RST\n").expect("semicolon");
    assert_eq!(nets(&semi), [("A1", "CLK", 2), ("B2", "RST", 3)]);
    let tab = parse(b"Pin\tNet\nA1\tCLK\n").expect("tab");
    assert_eq!(nets(&tab), [("A1", "CLK", 2)]);
}

#[test]
fn a_quoted_net_keeps_its_comma_quote_and_line_break() {
    let file = parse(
        b"\xef\xbb\xbfPin,Net\r\nA1,\"A,B\"\r\nB2,\"say \"\"hi\"\"\"\r\nC3,\"x\ny\"\r\nD4,E\r\n",
    )
    .expect("parse");
    assert_eq!(
        nets(&file),
        [
            ("A1", "A,B", 2),
            ("B2", "say \"hi\"", 3),
            ("C3", "x\ny", 4),
            ("D4", "E", 6),
        ]
    );
}

#[test]
fn rows_with_an_empty_pin_or_net_are_skipped_and_counted() {
    let file = parse(b"pin,net\nA1,CLK\n,ORPHAN\nB2,\n,\nC3,RST\n").expect("parse");
    assert_eq!(nets(&file), [("A1", "CLK", 2), ("C3", "RST", 6)]);
    let skipped: Vec<(usize, SkipReason)> = file.skipped.iter().map(|s| (s.line, s.why)).collect();
    assert_eq!(
        skipped,
        [
            (3, SkipReason::EmptyPinOrNet),
            (4, SkipReason::EmptyPinOrNet),
            (5, SkipReason::EmptyPinOrNet),
        ]
    );
}

#[test]
fn a_missing_column_names_the_accepted_titles() {
    let err = parse(b"net,voltage\nCLK,3.3\n").unwrap_err();
    assert_eq!(err, PinFileError::NoPinColumn);
    let message = err.to_string();
    for name in PIN_COLUMNS {
        assert!(message.contains(name), "{message}");
    }
    let err = parse(b"pin,voltage\nA1,3.3\n").unwrap_err();
    assert_eq!(err, PinFileError::NoNetColumn);
    let message = err.to_string();
    for name in NET_COLUMNS {
        assert!(message.contains(name), "{message}");
    }
}

#[test]
fn a_duplicate_pin_with_another_net_is_refused() {
    let err = parse(b"pin,net\nA1,CLK\nB2,RST\na1,OTHER\n").unwrap_err();
    assert_eq!(
        err,
        PinFileError::DuplicatePin {
            pin: "a1".into(),
            first_line: 2,
            line: 4,
            first_net: "CLK".into(),
            net: "OTHER".into(),
        }
    );
    let same = parse(b"pin,net\nA1,CLK\nA1,CLK\n").expect("same net twice");
    assert_eq!(same.assignments.len(), 1);
}

#[test]
fn non_utf8_and_a_header_only_file_are_refused() {
    assert_eq!(
        parse(b"pin,net\nA1,\xff\n").unwrap_err(),
        PinFileError::NotUtf8
    );
    assert_eq!(parse(b"pin,net\n").unwrap_err(), PinFileError::Empty);
    assert_eq!(parse(b"").unwrap_err(), PinFileError::Empty);
}
