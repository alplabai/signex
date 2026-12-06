//! #2906 — the diameter, angular, baseline, datum, leader and centre mark
//! dimensions in a `[[free.dimensions]]` row: each writes its kind and its
//! keys as `snxpcb/1.20` and reads back whole; a board with only the
//! earlier kinds writes the keys and token it did before; a key that does
//! not read is a load error naming the row.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::Point;
use crate::pcb_dimension::LinearDimension;
use crate::pcb_dimension_kind::DimensionKind;
use crate::pcb_dimension_value::DatumAxis;

/// Every key a dimension row could write before #2906.
const EARLIER_KEYS: &[&str] = &[
    "uuid",
    "start_x",
    "start_y",
    "end_x",
    "end_y",
    "offset",
    "layer",
    "line_width",
    "text_height",
    "precision",
    "kind",
    "measures",
    "arrow_style",
    "arrow_length",
    "arrow_width",
    "font",
    "bold",
    "italic",
    "text_width",
    "text_position",
    "text_gap",
    "text_along",
    "text_across",
    "extension_offset",
    "extension_overshoot",
    "extension_width",
    "unit",
    "show_unit",
    "prefix",
    "suffix",
    "trailing_zeros",
    "locked",
];

fn base(kind: DimensionKind) -> LinearDimension {
    let mut d = LinearDimension::new(
        Uuid::from_u128(41),
        Point::new(1.0, 2.0),
        Point::new(11.0, 2.0),
        0.0,
    );
    d.kind = kind;
    // An offset of 0 puts Above on the other side; the file derives a
    // non-Manual point, as `board_dimension_kind_tests` notes.
    d.text_at = d.above_text_at();
    d
}

/// Each #2906 kind with every field it reads, and the key and kind token
/// it writes.
fn new_kinds() -> Vec<(LinearDimension, &'static str, Vec<&'static str>)> {
    let mut diameter = base(DimensionKind::Diameter);
    diameter.measures = Some(Uuid::from_u128(51));
    let mut angular = base(DimensionKind::Angular);
    angular.measures = Some(Uuid::from_u128(52));
    angular.measures_2 = Some(Uuid::from_u128(53));
    angular.vertex = Some(Point::new(-3.5, 0.25));
    let mut baseline = base(DimensionKind::Baseline);
    baseline.points = vec![Point::new(21.0, 2.0), Point::new(32.5, -4.0)];
    let mut datum = base(DimensionKind::Datum);
    datum.points = vec![Point::new(5.0, 7.0), Point::new(-1.25, 3.0)];
    datum.origin = Some(Point::new(0.5, -0.5));
    datum.axis = Some(DatumAxis::Y);
    let mut leader = base(DimensionKind::Leader);
    leader.text = Some("See note 3: \"plated\"".into());
    leader.points = vec![Point::new(6.0, 8.0)];
    let mut mark = base(DimensionKind::CenterMark);
    mark.measures = Some(Uuid::from_u128(54));
    mark.mark_size = Some(1.5);
    vec![
        (diameter, "diameter", vec!["measures"]),
        (angular, "angular", vec!["measures", "measures_2", "vertex"]),
        (baseline, "baseline", vec!["points"]),
        (datum, "datum", vec!["points", "origin", "axis"]),
        (leader, "leader", vec!["text", "points"]),
        (mark, "center_mark", vec!["measures", "mark_size"]),
    ]
}

fn saved(dimensions: Vec<LinearDimension>) -> String {
    let mut board = empty_board();
    board.free.dimensions = dimensions;
    SnxPcb::new(board).write_string().expect("writes")
}

/// The keys of the first `[[free.dimensions]]` table of `text`.
fn row_keys(text: &str) -> Vec<String> {
    let start = text.find("[[free.dimensions]]").expect("a dimension row");
    text[start..]
        .lines()
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(" = ").map(|(k, _)| k.trim().to_string()))
        .collect()
}

fn token_of(text: &str) -> &str {
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("format = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

#[test]
fn each_new_kind_round_trips_with_its_fields_as_snxpcb_1_20() {
    for (d, token, keys) in new_kinds() {
        let text = saved(vec![d.clone()]);
        assert!(
            text.contains(&format!("kind = \"{token}\"")),
            "{token}: {text}"
        );
        let written = row_keys(&text);
        for key in keys {
            assert!(written.iter().any(|k| k == key), "{token}: {key} in {text}");
        }
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_20, "{text}");
        let file = SnxPcb::parse(&text).expect("reads");
        assert!(!file.is_from_newer_minor(), "this build reads 1.20");
        assert_eq!(file.board.free.dimensions, vec![d], "{token}");
        assert_eq!(file.write_string().expect("writes again"), text);
    }
}

/// A board with only the kinds before #2906 writes no #2906 key and the
/// token it wrote before: aligned keeps `snxpcb/1.4`, the others `1.11`.
#[test]
fn a_board_of_earlier_kinds_writes_the_keys_and_token_it_did_before() {
    for (kind, token) in [
        (DimensionKind::Aligned, SNXPCB_FORMAT_V1),
        (DimensionKind::Horizontal, SNXPCB_FORMAT_V1_11),
        (DimensionKind::Vertical, SNXPCB_FORMAT_V1_11),
        (DimensionKind::Radial, SNXPCB_FORMAT_V1_11),
    ] {
        let mut d = base(kind);
        d.offset = if kind == DimensionKind::Radial {
            0.0
        } else {
            2.0
        };
        d.text_at = d.above_text_at();
        if kind == DimensionKind::Radial {
            d.measures = Some(Uuid::from_u128(55));
        }
        assert!(
            !super::board_dimension::dimension_uses_1_20_keys(&d),
            "{kind:?}"
        );
        let text = saved(vec![d.clone()]);
        for key in row_keys(&text) {
            assert!(EARLIER_KEYS.contains(&key.as_str()), "{kind:?}: {key}");
        }
        assert_eq!(token_of(&text), token, "{text}");
        let file = SnxPcb::parse(&text).expect("reads");
        assert_eq!(file.board.free.dimensions, vec![d]);
        assert_eq!(file.write_string().expect("writes again"), text);
    }
}

/// The token rises with the first #2906 kind or key and falls back, to the
/// byte, when it is gone.
#[test]
fn the_token_follows_the_new_kinds_and_keys_both_ways() {
    let earlier = base(DimensionKind::Horizontal);
    let before = saved(vec![earlier.clone()]);
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1_11);
    for (d, token, _) in new_kinds() {
        let mut board = empty_board();
        board.free.dimensions = vec![earlier.clone(), d];
        assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_20, "{token}");
        board.free.dimensions.pop();
        assert_eq!(
            SnxPcb::new(board).write_string().unwrap(),
            before,
            "{token}"
        );
    }
    // A #2906 key on an earlier kind needs 1.20 too: 1.19 would drop it.
    let mut keyed = earlier.clone();
    keyed.points = vec![Point::new(3.0, 3.0)];
    let mut board = empty_board();
    board.free.dimensions = vec![keyed];
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_20);
}

/// A 1.20 board is a newer minor to a 1.19 policy, which would refuse its
/// saves. A shipped 1.19 build never gets that far: its `DimensionKind` has
/// no fallback, so it refuses the whole board at load ("unknown variant"),
/// which the maintainer accepted (DECISIONS 2026-12-06). From this build on,
/// a kind a later build adds opens read-only instead
/// (`a_later_kind_opens_read_only_and_refuses_its_save`).
#[test]
fn a_1_20_board_is_a_newer_minor_to_a_1_19_policy() {
    let one_nineteen = FormatVersion {
        current: SNXPCB_FORMAT_V1_19,
        readable: &[
            "snxpcb/1",
            "snxpcb/1.1",
            "snxpcb/1.2",
            "snxpcb/1.3",
            SNXPCB_FORMAT_V1,
            SNXPCB_FORMAT_LAYER_COLORS,
            SNXPCB_FORMAT_ROOMS,
            SNXPCB_FORMAT_BOARD_SKETCH_TARGETS,
            SNXPCB_FORMAT_V1_8,
            SNXPCB_FORMAT_V1_9,
            SNXPCB_FORMAT_V1_10,
            SNXPCB_FORMAT_V1_11,
            SNXPCB_FORMAT_V1_12,
            SNXPCB_FORMAT_V1_13,
            SNXPCB_FORMAT_POCKETS,
            SNXPCB_FORMAT_V1_15,
            SNXPCB_FORMAT_V1_16,
            SNXPCB_FORMAT_V1_17,
            SNXPCB_FORMAT_V1_18,
            SNXPCB_FORMAT_V1_19,
        ],
        ..SNXPCB_VERSION
    };
    let (angular, _, _) = new_kinds().swap_remove(1);
    let text = saved(vec![angular]);
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_V1_20);
    assert!(one_nineteen.is_newer_minor(token), "{token}");
    assert!(one_nineteen.refuse_save(token).is_err(), "{token}");
    assert!(SNXPCB_VERSION.refuse_save(token).is_ok());
    assert!(!snxpcb_opens_read_only(token), "this build's own token");
}

/// `text` with the first `from` replaced by `to`; the test fails when
/// `from` is not there.
fn broken(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from} missing from {text}");
    text.replacen(from, to, 1)
}

/// A #2906 key that does not read is a load error naming the row and the
/// key, never a silent default.
#[test]
fn a_malformed_new_key_is_a_load_error_naming_the_row() {
    let kinds = new_kinds();
    let angular = saved(vec![base(DimensionKind::Aligned), kinds[1].0.clone()]);
    let datum = saved(vec![kinds[3].0.clone()]);
    let mark = saved(vec![kinds[5].0.clone()]);
    for (text, from, to, key, row) in [
        (&angular, "vertex = \"", "vertex = \"x", "vertex", 1),
        (&datum, "points = \"", "points = \"1,2;;", "points", 0),
        (&datum, "points = \"", "points = \"1;", "points", 0),
        (&datum, "origin = \"", "origin = \"7,", "origin", 0),
        (
            &mark,
            "mark_size = 1500000",
            "mark_size = 0",
            "mark_size",
            0,
        ),
        (
            &mark,
            "mark_size = 1500000",
            "mark_size = -5",
            "mark_size",
            0,
        ),
    ] {
        let bad = broken(text, from, to);
        let Err(error) = SnxPcb::parse(&bad) else {
            panic!("{key}: {bad} loaded");
        };
        let error = error.to_string();
        assert!(error.contains("free.dimensions"), "{key}: {error}");
        assert!(error.contains(&format!("row {row}")), "{key}: {error}");
        assert!(error.contains(key), "{key}: {error}");
    }
    // A kind that is not a token, or an axis other than x or y, is a load
    // error naming the row and the key too.
    for (text, from, to, key) in [
        (&datum, "kind = \"datum\"", "kind = \"Spiral!\"", "kind"),
        (&datum, "kind = \"datum\"", "kind = \"\"", "kind"),
        (&datum, "axis = \"y\"", "axis = \"z\"", "axis"),
    ] {
        let Err(error) = SnxPcb::parse(&broken(text, from, to)) else {
            panic!("{to} loaded");
        };
        let error = error.to_string();
        assert!(error.contains("free.dimensions"), "{to}: {error}");
        assert!(error.contains("row 0"), "{to}: {error}");
        assert!(error.contains(key), "{to}: {error}");
    }
}

/// A kind a later build adds (a well-formed token this build does not
/// know) loads: the dimension keeps the token, draws and measures nothing,
/// and the board opens read-only. Its save is refused naming the row, even
/// with the read-only mark cleared, and the row writer gives the token
/// back unchanged.
#[test]
fn a_later_kind_opens_read_only_and_refuses_its_save() {
    let datum = new_kinds().swap_remove(3).0;
    let text = saved(vec![base(DimensionKind::Aligned), datum]);
    let later = broken(&text, "kind = \"datum\"", "kind = \"spiral\"");
    let file = SnxPcb::parse(&later).expect("a later kind loads");
    assert!(file.is_from_newer_minor(), "it opens read-only");
    assert!(file.board.unknown.newer_minor_source.is_some());
    let spiral = &file.board.free.dimensions[1];
    assert_eq!(spiral.unknown_kind.as_deref(), Some("spiral"));
    assert_eq!(
        spiral.value(),
        crate::pcb_dimension_value::DimensionValue::Unmeasured
    );
    assert_eq!(spiral.effective_kind(), None, "the placeholder never acts");
    assert!(spiral.drawing().is_none(), "it draws nothing");
    assert_eq!(file.board.free.dimensions[0].unknown_kind, None);

    let row = super::board_dimension::write(spiral).expect("the row writes");
    let row = toml::to_string(&row).expect("serialises");
    assert!(row.contains("kind = \"spiral\""), "{row}");

    let mut forced = file.clone();
    forced.board.unknown.newer_minor_source = None;
    for attempt in [&file, &forced] {
        let error = attempt.write_string().unwrap_err().to_string();
        assert!(error.contains("free.dimensions"), "{error}");
        assert!(error.contains("row 1"), "{error}");
        assert!(error.contains("spiral"), "{error}");
    }
}

/// An empty leader note reads as an empty note, not an error.
#[test]
fn an_empty_leader_note_reads() {
    let mut leader = base(DimensionKind::Leader);
    leader.text = Some(String::new());
    let text = saved(vec![leader.clone()]);
    assert!(text.contains("text = \"\""), "{text}");
    let file = SnxPcb::parse(&text).expect("reads");
    assert_eq!(file.board.free.dimensions, vec![leader]);
}

/// A centre mark size the file cannot hold above zero is refused on save,
/// as the reader would refuse it.
#[test]
fn a_centre_mark_size_not_above_zero_is_refused_on_save() {
    for size in [0.0, -1.0, 1e-9, f64::NAN] {
        let mut mark = base(DimensionKind::CenterMark);
        mark.mark_size = Some(size);
        let mut board = empty_board();
        board.free.dimensions = vec![mark];
        let error = SnxPcb::new(board).write_string().unwrap_err().to_string();
        assert!(error.contains("mark_size"), "{size}: {error}");
    }
}
