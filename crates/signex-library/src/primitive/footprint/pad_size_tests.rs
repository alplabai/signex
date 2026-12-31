//! #4433: a library footprint pad's size is 0 or more. A negative
//! `size_x` or `size_y` is refused by pad and column, on read and on
//! save; zero, a hole with no copper ring, reads and saves.

use super::serde_tsv::*;
use super::*;

fn row(size_x: &str, size_y: &str) -> String {
    let header = PAD_TSV_COLUMNS.join("\t");
    format!("{header}\n1\tSmd\trect\t{size_x}\t{size_y}\t0\t0\t0\tF.Cu\t\t\t\t\n")
}

fn sized(size: [f64; 2]) -> Pad {
    Pad {
        number: "1".into(),
        kind: PadKind::NptHole,
        shape: PadShape::Round,
        size,
        layers: vec![LayerId::new("F.Cu")],
        ..Pad::default()
    }
}

#[test]
fn a_negative_pad_size_is_refused_on_read_naming_the_column() {
    for (x, y, named) in [("-0.5", "1.5", "size_x"), ("1.5", "-1", "size_y")] {
        match pads_from_tsv(&row(x, y)) {
            Err(error @ FootprintFileError::NegativePadSize { column, .. }) => {
                assert_eq!(column, named);
                let text = error.to_string();
                assert!(
                    text.contains("pad \"1\"") && text.contains("must be 0 or more"),
                    "{text}"
                );
            }
            other => panic!("expected NegativePadSize, got {other:?}"),
        }
    }
}

#[test]
fn a_negative_pad_size_is_refused_on_save() {
    match pads_to_tsv(&[sized([1.0, -0.2])]) {
        Err(FootprintFileError::NegativePadSize { pad, column, .. }) => {
            assert_eq!((pad.as_str(), column), ("1", "size_y"));
        }
        other => panic!("expected NegativePadSize, got {other:?}"),
    }
}

#[test]
fn a_zero_size_pad_reads_and_saves() {
    let pads = pads_from_tsv(&row("0", "0")).expect("zero reads");
    assert_eq!(pads[0].size, [0.0, 0.0]);
    let tsv = pads_to_tsv(&[sized([0.0, 0.0])]).expect("zero saves");
    assert_eq!(pads_from_tsv(&tsv).expect("reads back")[0].size, [0.0, 0.0]);
}
