//! The MCU configurator's `.ioc` file: Java-properties style `Key=Value`
//! lines.
//!
//! Blank lines and lines starting with `#` or `!` are comments. Only two
//! key shapes are read, `<PIN>.Signal=<S>` and `<PIN>.GPIO_Label=<L>`, where
//! `<PIN>` is a port pin (`PA5`, `PB12`, `PH0`), optionally followed by the
//! pad's function (`PC14-OSC32_IN`): the part before the `-` is the pin. The
//! net is the label when there is one, else the signal. A pin whose signal is
//! only a generic GPIO setup (`GPIO_Input`, `GPIO_Output`, `GPIO_Analog`,
//! `GPXTI…`) and has no label has no name worth importing and is skipped.
//! Every other key is ignored. The same field of a pin given two different
//! values is a [`PinFileError::DuplicatePin`].

use std::collections::HashMap;

use super::{
    PinAssignment, PinFile, PinFileError, PinFormat, PinKey, SkipReason, SkippedLine, finish, text,
};

/// What one pin's lines say so far.
struct Entry {
    pin: String,
    signal: Option<(String, usize)>,
    label: Option<(String, usize)>,
}

pub(super) fn parse(bytes: &[u8]) -> Result<PinFile, PinFileError> {
    let text = text(bytes)?;
    let mut entries: Vec<Entry> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with('#') || raw.starts_with('!') {
            continue;
        }
        let Some((key, value)) = raw.split_once('=') else {
            continue;
        };
        let Some((pad, field)) = key.trim().split_once('.') else {
            continue;
        };
        let pin = pad.split('-').next().unwrap_or(pad);
        if !is_port_pin(pin) || !matches!(field, "Signal" | "GPIO_Label") {
            continue;
        }
        let slot = *index.entry(pin.to_string()).or_insert_with(|| {
            entries.push(Entry {
                pin: pin.to_string(),
                signal: None,
                label: None,
            });
            entries.len() - 1
        });
        let entry = &mut entries[slot];
        let target = if field == "Signal" {
            &mut entry.signal
        } else {
            &mut entry.label
        };
        set_once(target, pin, value.trim(), line)?;
    }
    let mut assignments = Vec::new();
    let mut skipped = Vec::new();
    for entry in entries {
        let label = entry.label.as_ref().filter(|(v, _)| !v.is_empty());
        let signal = entry
            .signal
            .as_ref()
            .filter(|(v, _)| !v.is_empty() && !is_generic_gpio(v));
        match label.or(signal) {
            Some((net, line)) => assignments.push(PinAssignment {
                key: PinKey::Name(entry.pin),
                net: net.clone(),
                line: *line,
            }),
            None => {
                let line = entry
                    .signal
                    .iter()
                    .chain(entry.label.iter())
                    .map(|(_, line)| *line)
                    .min()
                    .unwrap_or(0);
                skipped.push(SkippedLine {
                    line,
                    why: SkipReason::NoName,
                });
            }
        }
    }
    finish(PinFormat::Ioc, assignments, skipped)
}

/// Record `value` in `slot`; a second, different value is a duplicate pin.
fn set_once(
    slot: &mut Option<(String, usize)>,
    pin: &str,
    value: &str,
    line: usize,
) -> Result<(), PinFileError> {
    match slot {
        Some((first, first_line)) if first != value => Err(PinFileError::DuplicatePin {
            pin: pin.to_string(),
            first_line: *first_line,
            line,
            first_net: first.clone(),
            net: value.to_string(),
        }),
        Some(_) => Ok(()),
        None => {
            *slot = Some((value.to_string(), line));
            Ok(())
        }
    }
}

/// `P`, a port letter, then digits: `PA5`, `PB12`.
fn is_port_pin(pin: &str) -> bool {
    let b = pin.as_bytes();
    b.len() >= 3
        && b[0] == b'P'
        && b[1].is_ascii_uppercase()
        && b[2..].iter().all(u8::is_ascii_digit)
}

/// A signal that only says the pin is a plain GPIO.
fn is_generic_gpio(signal: &str) -> bool {
    matches!(signal, "GPIO_Input" | "GPIO_Output" | "GPIO_Analog") || signal.starts_with("GPXTI")
}
