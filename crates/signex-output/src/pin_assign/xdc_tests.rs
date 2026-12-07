use super::xdc::parse;
use super::*;

fn nets(file: &PinFile) -> Vec<(&str, &str, usize)> {
    (file.assignments.iter())
        .map(|a| (a.key.text(), a.net.as_str(), a.line))
        .collect()
}

#[test]
fn every_port_form_is_read() {
    let file = parse(
        b"set_property PACKAGE_PIN W5 [get_ports clk]\n\
          set_property PACKAGE_PIN A12 [get_ports {rst_n}]\n\
          set_property PACKAGE_PIN B13 [get_ports \"led\"]\n\
          set_property PACKAGE_PIN C14 [get_ports {d[3]}]\n\
          set_property PACKAGE_PIN D15 [get_ports d[4]]\n",
    )
    .expect("parse");
    assert_eq!(file.format, PinFormat::Xdc);
    assert_eq!(
        nets(&file),
        [
            ("W5", "clk", 1),
            ("A12", "rst_n", 2),
            ("B13", "led", 3),
            ("C14", "d[3]", 4),
            ("D15", "d[4]", 5),
        ]
    );
    assert!(matches!(file.assignments[0].key, PinKey::Number(_)));
}

#[test]
fn the_dict_form_takes_the_pin_from_the_dict() {
    let file = parse(
        b"set_property -dict {PACKAGE_PIN V17 IOSTANDARD LVCMOS33} [get_ports {sw[0]}]\n\
          set_property -dict { IOSTANDARD LVCMOS33 PACKAGE_PIN U16 } [get_ports led0]\n",
    )
    .expect("parse");
    assert_eq!(nets(&file), [("V17", "sw[0]", 1), ("U16", "led0", 2)]);
}

#[test]
fn a_continuation_names_its_first_line() {
    let file = parse(
        b"# header\n\
          set_property -dict {PACKAGE_PIN V17 \\\n\
          \x20  IOSTANDARD LVCMOS33} \\\n\
          \x20  [get_ports {sw[0]}]\n\
          set_property PACKAGE_PIN W5 [get_ports clk]\n",
    )
    .expect("parse");
    assert_eq!(nets(&file), [("V17", "sw[0]", 2), ("W5", "clk", 5)]);
}

#[test]
fn comments_and_other_commands_are_ignored() {
    let file = parse(
        b"# set_property PACKAGE_PIN Z1 [get_ports nope]\n\
          \n\
          create_clock -period 10 [get_ports clk]\n\
          set_property IOSTANDARD LVCMOS33 [get_ports clk]\n\
          set_property PACKAGE_PIN W5 [get_ports clk] ;# the clock\n",
    )
    .expect("parse");
    assert_eq!(nets(&file), [("W5", "clk", 5)]);
}

#[test]
fn a_package_pin_without_a_port_is_refused() {
    let err = parse(b"set_property PACKAGE_PIN W5 clk\n").unwrap_err();
    assert!(
        matches!(err, PinFileError::BadLine { line: 1, .. }),
        "{err:?}"
    );
    let err = parse(b"set_property PACKAGE_PIN W5 [get_ports {a b}]\n").unwrap_err();
    assert!(
        matches!(err, PinFileError::BadLine { line: 1, .. }),
        "{err:?}"
    );
    let err = parse(b"set_property PACKAGE_PIN W5 [get_ports {clk]\n").unwrap_err();
    assert!(
        matches!(err, PinFileError::BadLine { line: 1, .. }),
        "{err:?}"
    );
}

#[test]
fn one_pin_on_two_ports_is_refused_in_any_case() {
    let err = parse(
        b"set_property PACKAGE_PIN W5 [get_ports a]\n\
          set_property PACKAGE_PIN w5 [get_ports b]\n",
    )
    .unwrap_err();
    assert_eq!(
        err,
        PinFileError::DuplicatePin {
            pin: "w5".into(),
            first_line: 1,
            line: 2,
            first_net: "a".into(),
            net: "b".into(),
        }
    );
}

#[test]
fn an_empty_script_and_non_utf8_are_refused() {
    assert_eq!(parse(b"# nothing\n").unwrap_err(), PinFileError::Empty);
    assert_eq!(parse(b"\xff\xfe").unwrap_err(), PinFileError::NotUtf8);
}
