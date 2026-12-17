use super::*;

#[test]
fn the_extension_picks_the_reader_in_any_case() {
    let ioc = parse("board/Chip.IOC", b"PA5.Signal=ADC1_IN5\n").expect("ioc");
    assert_eq!(ioc.format, PinFormat::Ioc);
    let xdc = parse(
        "c:\\fpga\\top.Xdc",
        b"set_property PACKAGE_PIN W5 [get_ports clk]\n",
    )
    .expect("xdc");
    assert_eq!(xdc.format, PinFormat::Xdc);
    for name in ["pins.csv", "pins.TSV", "pins.txt"] {
        let csv = parse(name, b"pin,net\nA1,CLK\n").expect(name);
        assert_eq!(csv.format, PinFormat::Csv, "{name}");
    }
}

#[test]
fn an_unknown_or_missing_extension_is_an_error() {
    for name in ["pins.xlsx", "pins", "dir.ioc/pins", ""] {
        let err = parse(name, b"pin,net\nA1,CLK\n").unwrap_err();
        assert_eq!(
            err,
            PinFileError::UnsupportedFile { name: name.into() },
            "{name}"
        );
    }
}

#[test]
fn errors_read_in_plain_english() {
    assert_eq!(
        PinFileError::DuplicatePin {
            pin: "A1".into(),
            first_line: 2,
            line: 4,
            first_net: "CLK".into(),
            net: "RST".into(),
        }
        .to_string(),
        "pin A1 is given two nets: CLK on line 2 and RST on line 4"
    );
    assert_eq!(
        PinFileError::BadLine {
            line: 3,
            expected: "PACKAGE_PIN without [get_ports <port>]"
        }
        .to_string(),
        "line 3: PACKAGE_PIN without [get_ports <port>]"
    );
}
