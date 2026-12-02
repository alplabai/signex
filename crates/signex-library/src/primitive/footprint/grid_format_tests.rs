//! #3284: the footprint editor's grid list is stored as `[[grids]]`, written
//! only while it differs from the defaults, and makes the file `snxfpt/1.10`
//! (`FootprintFile::needs_1_10`). A file that never changed its grids keeps
//! its lower token, byte for byte; 1.10 compares above 1.9 as a number, and
//! this build refuses 1.12 (1.11 is pocket depth, #2595).

use chrono::{DateTime, Utc};
use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};
use signex_types::pcb_options::MARK_COLORS;
use uuid::Uuid;

use super::format_token::{
    FOOTPRINT_FILE_VERSION, SNXFPT_FORMAT_V1_1, SNXFPT_FORMAT_V1_9, SNXFPT_FORMAT_V1_10,
};
use super::{Footprint, FootprintFile, FpGrid, FpGridDisplay};

fn file() -> FootprintFile {
    let stamp = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
    let fp = Footprint::with_identity("GRIDS", Uuid::from_u128(31), stamp);
    FootprintFile::with_identity(fp, Uuid::from_u128(32), stamp)
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

/// Two extra grids above the base grid: the first highest priority.
fn custom_list() -> Vec<FpGrid> {
    vec![
        FpGrid {
            name: "Fine".into(),
            step_mm: 0.05,
            fine_display: FpGridDisplay::Dots,
            coarse_display: FpGridDisplay::Hidden,
            coarse_multiplier: 10,
            color: MARK_COLORS[2],
            origin: [0.25, -0.5],
        },
        FpGrid {
            name: "Pads".into(),
            step_mm: 1.27,
            color: MARK_COLORS[1],
            ..FpGrid::base()
        },
        FpGrid::base(),
    ]
}

#[test]
fn defaults_write_no_grid_key_and_the_old_token_byte_for_byte() {
    let mut file = file();
    let before = file.to_toml_string().expect("serialise");
    assert_eq!(token_of(&before), SNXFPT_FORMAT_V1_1, "{before}");
    assert!(!before.contains("grids"), "{before}");

    file.grids = FpGrid::default_list();
    assert!(!file.has_custom_grids());
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_1);
    assert_eq!(file.to_toml_string().expect("serialise"), before);
}

#[test]
fn a_changed_list_writes_1_10_and_round_trips_in_order() {
    let mut file = file();
    let before = file.to_toml_string().expect("serialise");
    file.grids = custom_list();
    assert!(file.has_custom_grids());
    assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_10);

    let text = file.to_toml_string().expect("serialise");
    assert_eq!(token_of(&text), SNXFPT_FORMAT_V1_10, "{text}");
    assert_eq!(text.matches("[[grids]]").count(), 3, "{text}");
    let back = FootprintFile::from_toml_str(&text).expect("1.10 reads");
    assert_eq!(back.format, SNXFPT_FORMAT_V1_10);
    assert_eq!(back.grids, custom_list(), "the order is the priority");
    assert_eq!(back.to_toml_string().expect("serialise again"), text);

    // Putting the defaults back writes the file's old bytes again.
    let mut reset = back;
    reset.grids = FpGrid::default_list();
    assert_eq!(reset.to_toml_string().expect("serialise"), before);
}

#[test]
fn one_changed_field_of_the_base_grid_is_enough() {
    let changes: [fn(&mut FpGrid); 6] = [
        |g| g.step_mm = 0.5,
        |g| g.name = "Mine".into(),
        |g| g.color = MARK_COLORS[3],
        |g| g.origin = [1.0, 0.0],
        |g| g.coarse_multiplier = 10,
        |g| g.fine_display = FpGridDisplay::Hidden,
    ];
    for change in changes {
        let mut file = file();
        let mut base = FpGrid::base();
        change(&mut base);
        file.grids = vec![base];
        assert_eq!(file.format_token(), SNXFPT_FORMAT_V1_10);
    }
}

#[test]
fn a_colour_that_is_not_hex_is_refused() {
    let mut file = file();
    file.grids = custom_list();
    let text = file.to_toml_string().expect("serialise");
    let bad = text.replacen(&MARK_COLORS[2].to_hex(), "teal", 1);
    assert!(FootprintFile::from_toml_str(&bad).is_err(), "{bad}");
}

/// 1.10 is minor ten, above minor nine: a build that knows 1.9 refuses it by
/// name, this build reads 1.9 and 1.10 and refuses 1.12. Its current token
/// is 1.11, pocket depth (#2595; Caner, 2026-11-29).
#[test]
fn snxfpt_1_10_sorts_above_1_9_and_1_12_is_refused() {
    const SNXFPT_1_9_ONLY: FormatVersion = FormatVersion {
        current: "snxfpt/1.9",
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
        ],
        newer_minor: NewerMinor::Refused,
        missing: MissingToken::Refused,
    };
    let mut file = file();
    file.grids = custom_list();
    let refused = SNXFPT_1_9_ONLY
        .read(Some(file.format_token()))
        .expect_err("a 1.9 build refuses 1.10");
    assert_eq!(refused.found(), Some(SNXFPT_FORMAT_V1_10));
    assert!(refused.to_string().contains("newer Signex"), "{refused}");

    assert_eq!(FOOTPRINT_FILE_VERSION.current, "snxfpt/1.12");
    for token in [SNXFPT_FORMAT_V1_9, SNXFPT_FORMAT_V1_10] {
        assert_eq!(
            FOOTPRINT_FILE_VERSION.read(Some(token)).as_deref(),
            Ok(token)
        );
    }
    let refused = FOOTPRINT_FILE_VERSION
        .read(Some("snxfpt/1.13"))
        .expect_err("1.13 is newer than this build");
    assert_eq!(refused.found(), Some("snxfpt/1.13"));
    assert!(refused.to_string().contains("snxfpt/1.13"));
}
