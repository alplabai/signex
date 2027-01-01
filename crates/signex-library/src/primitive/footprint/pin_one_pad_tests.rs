//! #4219: the pad the Pin 1 marker sits beside. Stored as
//! `generated.pin_one_pad` only while it names another pad than
//! [`DEFAULT_PIN_ONE_PAD`], which makes the file `snxfpt/1.13`
//! (`FootprintFile::needs_1_13`); a file without it keeps its lower token,
//! byte for byte, and a build that reads up to 1.12 refuses it by name.

use chrono::{DateTime, Utc};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use uuid::Uuid;

use super::format_token::{FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_V1_12, SNXFPT_FORMAT_V1_13};
use super::{DEFAULT_PIN_ONE_PAD, Footprint, FootprintFile, GeneratedFeatures, Pad};

fn pad(number: &str, x: f64) -> Pad {
    Pad {
        number: number.into(),
        size: [0.6, 0.6],
        position: [x, 0.0],
        ..Pad::default()
    }
}

/// A grid array's first row and second row: `A1`, `A2`, `B1`, `B2`.
fn grid_pads() -> Vec<Pad> {
    vec![
        pad("A1", -1.5),
        pad("A2", -0.5),
        pad("B1", 0.5),
        pad("B2", 1.5),
    ]
}

fn file_with(generated: GeneratedFeatures) -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let mut fp = Footprint::with_identity("BGA", Uuid::from_u128(71), stamp);
    fp.pads = grid_pads();
    fp.generated = generated;
    FootprintFile::with_identity(fp, Uuid::from_u128(72), stamp)
}

fn named(number: &str) -> GeneratedFeatures {
    let mut generated = GeneratedFeatures::default();
    generated.set_pin_one_number(number);
    generated
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

#[test]
fn a_named_pin_one_pad_round_trips_as_snxfpt_1_13() {
    let file = file_with(named("A1"));
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_13);
    let text = file.to_toml_string().expect("serialise");
    assert_eq!(token_of(&text), "snxfpt/1.13", "{text}");
    assert_eq!(text.matches("pin_one_pad").count(), 1, "{text}");

    let back = FootprintFile::from_toml_str(&text).expect("1.13 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_13);
    let generated = &back.footprints[0].generated;
    assert_eq!(generated.pin_one_pad.as_deref(), Some("A1"));
    assert_eq!(generated.pin_one_number(), "A1");
    assert_eq!(back.to_toml_string().expect("serialise again"), text);
}

/// No migration: a file whose marker stays beside pad 1 writes the token
/// and bytes it always did, and one whose setting goes back to pad 1
/// writes those bytes again.
#[test]
fn a_file_without_the_setting_keeps_its_token_and_bytes() {
    let before = file_with(GeneratedFeatures::default())
        .to_toml_string()
        .expect("serialise");
    assert_ne!(token_of(&before), "snxfpt/1.13", "{before}");
    assert!(!before.contains("pin_one_pad"), "{before}");

    let written = file_with(named("A1")).to_toml_string().expect("serialise");
    let mut reopened = FootprintFile::from_toml_str(&written).expect("1.13 reads");
    reopened.footprints[0]
        .generated
        .set_pin_one_number(DEFAULT_PIN_ONE_PAD);
    assert_eq!(reopened.footprints[0].generated.pin_one_pad, None);
    assert_eq!(reopened.to_toml_string().expect("serialise"), before);
}

/// Pad 1 is the default, so choosing it stores nothing.
#[test]
fn choosing_pad_1_stores_no_setting() {
    let generated = named(DEFAULT_PIN_ONE_PAD);
    assert_eq!(generated.pin_one_pad, None);
    assert!(generated.is_default());
    assert_eq!(generated.pin_one_number(), "1");
}

/// A build that knows up to 1.12 refuses a 1.13 file by name; this build
/// reads it.
#[test]
fn a_1_12_build_refuses_the_pin_one_pad_by_name() {
    const SNXFPT_1_12_ONLY: FormatVersion = FormatVersion {
        current: SNXFPT_FORMAT_V1_12,
        readable: &[
            "snxfpt/1",
            "snxfpt/1.1",
            "snxfpt/1.2",
            "snxfpt/1.3",
            "snxfpt/1.4",
            "snxfpt/1.5",
            "snxfpt/1.7",
            "snxfpt/1.8",
            "snxfpt/1.9",
            "snxfpt/1.10",
            "snxfpt/1.11",
            SNXFPT_FORMAT_V1_12,
        ],
        newer_minor: NewerMinor::Refused,
        missing: MissingToken::Refused,
    };
    let file = file_with(named("A1"));
    let refused = SNXFPT_1_12_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.12 build refuses 1.13");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_13));
    let message = refused.to_string();
    assert!(message.contains("snxfpt/1.13"), "{message}");
    assert!(message.contains("newer Signex"), "{message}");

    assert_eq!(FOOTPRINT_FILE_VERSION.current, "snxfpt/1.13");
    assert_eq!(
        FOOTPRINT_FILE_VERSION
            .read(Some(SNXFPT_FORMAT_V1_13))
            .as_deref(),
        Ok(SNXFPT_FORMAT_V1_13)
    );
}

/// The marker follows its pad when that pad is renamed (#4219, decided on
/// Caner's delegation).
#[test]
fn renaming_the_named_pad_moves_the_setting_with_it() {
    let mut generated = named("A1");
    let before = grid_pads();
    let mut after = grid_pads();
    after[0].number = "P1".into();
    generated.follow_renamed_pad(&before, &after);
    assert_eq!(generated.pin_one_pad.as_deref(), Some("P1"));

    let mut back = after.clone();
    back[0].number = "1".into();
    generated.follow_renamed_pad(&after, &back);
    assert_eq!(generated.pin_one_pad, None, "pad 1 is stored as unset");
}

/// Nothing else moves the setting: an unset setting, a pad that keeps its
/// name, a rename of another pad, or a pad added or removed.
#[test]
fn only_a_rename_of_the_named_pad_moves_the_setting() {
    let before = grid_pads();
    let mut other = grid_pads();
    other[1].number = "A9".into();

    let mut unset = GeneratedFeatures::default();
    let mut renamed_one = grid_pads();
    renamed_one[0].number = "X1".into();
    unset.follow_renamed_pad(&before, &renamed_one);
    assert_eq!(unset.pin_one_pad, None, "unset stays unset");

    let mut kept = named("A1");
    kept.follow_renamed_pad(&before, &other);
    assert_eq!(kept.pin_one_pad.as_deref(), Some("A1"));

    let mut removed = named("A1");
    removed.follow_renamed_pad(&before, &before[1..]);
    assert_eq!(removed.pin_one_pad.as_deref(), Some("A1"), "a pad went");

    let mut missing = named("Z9");
    missing.follow_renamed_pad(&before, &renamed_one);
    assert_eq!(missing.pin_one_pad.as_deref(), Some("Z9"), "never there");
}
