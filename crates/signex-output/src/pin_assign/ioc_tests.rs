use super::ioc::parse;
use super::*;

fn nets(file: &PinFile) -> Vec<(&str, &str, usize)> {
    (file.assignments.iter())
        .map(|a| (a.key.text(), a.net.as_str(), a.line))
        .collect()
}

#[test]
fn signals_and_labels_become_name_keyed_assignments() {
    let file = parse(
        b"Mcu.Family=STM32F4\n\
          PA2.Signal=USART2_TX\n\
          PB12.Signal=SPI2_NSS\n\
          PB12.Locked=true\n\
          RCC.HSE_VALUE=8000000\n",
    )
    .expect("parse");
    assert_eq!(file.format, PinFormat::Ioc);
    assert_eq!(
        nets(&file),
        [("PA2", "USART2_TX", 2), ("PB12", "SPI2_NSS", 3)]
    );
    assert!(matches!(file.assignments[0].key, PinKey::Name(_)));
    assert!(file.skipped.is_empty());
}

#[test]
fn comments_and_blank_lines_are_ignored() {
    let file = parse(b"#MicroXplorer\n\n! note\nPA5.Signal=ADC1_IN5\n   \n").expect("parse");
    assert_eq!(nets(&file), [("PA5", "ADC1_IN5", 4)]);
}

#[test]
fn a_label_beats_the_signal() {
    let file =
        parse(b"PA5.Signal=GPIO_Output\nPA5.GPIO_Label=LED_GREEN\nPB1.GPIO_Label=ONLY_LABEL\n")
            .expect("parse");
    assert_eq!(
        nets(&file),
        [("PA5", "LED_GREEN", 2), ("PB1", "ONLY_LABEL", 3)]
    );
}

#[test]
fn a_generic_gpio_without_a_label_is_skipped() {
    let file = parse(
        b"PA0.Signal=GPIO_Input\nPA1.Signal=GPIO_Output\nPA2.Signal=GPIO_Analog\n\
          PC13.Signal=GPXTI13\nPA3.Signal=ADC1_IN3\n",
    )
    .expect("parse");
    assert_eq!(nets(&file), [("PA3", "ADC1_IN3", 5)]);
    let lines: Vec<usize> = file.skipped.iter().map(|s| s.line).collect();
    assert_eq!(lines, [1, 2, 3, 4]);
    assert!(file.skipped.iter().all(|s| s.why == SkipReason::NoName));
}

#[test]
fn a_pad_with_a_function_is_keyed_by_its_port_pin() {
    let file =
        parse(b"PC14-OSC32_IN.Signal=RCC_OSC32_IN\nPH0-OSC_IN.Signal=RCC_OSC_IN\n").expect("parse");
    assert_eq!(
        nets(&file),
        [("PC14", "RCC_OSC32_IN", 1), ("PH0", "RCC_OSC_IN", 2)]
    );
}

#[test]
fn a_pin_given_two_values_for_one_field_is_refused() {
    let err = parse(b"PA5.Signal=ADC1_IN5\nPA5.Signal=TIM2_CH1\n").unwrap_err();
    assert_eq!(
        err,
        PinFileError::DuplicatePin {
            pin: "PA5".into(),
            first_line: 1,
            line: 2,
            first_net: "ADC1_IN5".into(),
            net: "TIM2_CH1".into(),
        }
    );
}

#[test]
fn a_repeated_identical_line_is_harmless() {
    let file = parse(b"PA5.Signal=ADC1_IN5\nPA5.Signal=ADC1_IN5\n").expect("parse");
    assert_eq!(file.assignments.len(), 1);
}

#[test]
fn a_file_with_no_pins_is_empty_and_non_utf8_is_refused() {
    assert_eq!(
        parse(b"Mcu.Family=STM32F4\n").unwrap_err(),
        PinFileError::Empty
    );
    assert_eq!(
        parse(b"PA5.Signal=\xff\n").unwrap_err(),
        PinFileError::NotUtf8
    );
}
