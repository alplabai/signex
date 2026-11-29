use super::*;

fn settings(order: EnumerateOrder, corner: StartCorner) -> EnumerateSettings {
    EnumerateSettings {
        order,
        corner,
        start: StartLabel {
            letters: String::new(),
            number: 1,
        },
        step: 1,
        bga: None,
    }
}

fn numbers(labels: &[Option<String>]) -> Vec<&str> {
    labels.iter().map(|l| l.as_deref().unwrap_or("-")).collect()
}

/// SOIC-8: left column 1..4 top to bottom, right column 5..8 bottom to top.
fn soic8() -> Vec<(f64, f64)> {
    let ys = [-1.905, -0.635, 0.635, 1.905];
    ys.iter()
        .map(|y| (-2.7, *y))
        .chain(ys.iter().map(|y| (2.7, *y)))
        .collect()
}

#[test]
fn start_reads_a_number_or_a_letter_and_number() {
    assert_eq!(
        parse_start(" 5 "),
        Some(StartLabel {
            letters: String::new(),
            number: 5
        })
    );
    assert_eq!(
        parse_start("a1"),
        Some(StartLabel {
            letters: "A".into(),
            number: 1
        })
    );
    assert_eq!(parse_start("A"), None);
    assert_eq!(parse_start("1A"), None);
    assert_eq!(parse_start(""), None);
}

#[test]
fn a_click_run_counts_the_number_part_with_prefix_and_suffix() {
    let start = parse_start("A1").unwrap();
    assert_eq!(label_at(&start, 1, 2, "", ""), "A3");
    let start = parse_start("10").unwrap();
    assert_eq!(label_at(&start, -2, 3, "P", "x"), "P4x");
}

#[test]
fn down_then_up_numbers_a_dip() {
    let labels = enumerate(
        &soic8(),
        &settings(EnumerateOrder::DownThenUp, StartCorner::TopLeft),
    );
    assert_eq!(numbers(&labels), ["1", "2", "3", "4", "8", "7", "6", "5"]);
}

#[test]
fn row_by_row_and_column_by_column_start_from_the_corner() {
    let by_row = enumerate(
        &soic8(),
        &settings(EnumerateOrder::RowByRow, StartCorner::TopLeft),
    );
    assert_eq!(numbers(&by_row), ["1", "3", "5", "7", "2", "4", "6", "8"]);
    let by_column = enumerate(
        &soic8(),
        &settings(EnumerateOrder::ColumnByColumn, StartCorner::TopRight),
    );
    assert_eq!(
        numbers(&by_column),
        ["5", "6", "7", "8", "1", "2", "3", "4"]
    );
}

/// QFN-16 with an exposed pad: 4 pads a side, pin 1 top of the left column.
fn qfn16() -> Vec<(f64, f64)> {
    let t = [-0.75, -0.25, 0.25, 0.75];
    let mut pads = Vec::new();
    pads.extend(t.iter().map(|y| (-1.5, *y)));
    pads.extend(t.iter().map(|x| (*x, 1.5)));
    pads.extend(t.iter().rev().map(|y| (1.5, *y)));
    pads.extend(t.iter().rev().map(|x| (*x, -1.5)));
    pads.push((0.0, 0.0));
    pads
}

#[test]
fn counter_clockwise_leaves_the_exposed_pad_out() {
    let labels = enumerate(
        &qfn16(),
        &settings(EnumerateOrder::CounterClockwise, StartCorner::TopLeft),
    );
    let expected: Vec<String> = (1..=16).map(|n| n.to_string()).collect();
    let got: Vec<&str> = numbers(&labels);
    assert_eq!(
        got[..16],
        expected.iter().map(String::as_str).collect::<Vec<_>>()[..]
    );
    assert_eq!(labels[16], None);
}

#[test]
fn bga_rows_skip_the_letters_a_bga_does_not_use() {
    let mut points = Vec::new();
    for row in 0..9 {
        for col in 0..5 {
            points.push((col as f64, row as f64));
        }
    }
    let mut s = settings(EnumerateOrder::RowByRow, StartCorner::TopLeft);
    s.start = parse_start("A1").unwrap();
    s.bga = Some(BgaRows { skip_letters: true });
    let labels = enumerate(&points, &s);
    assert_eq!(labels[0].as_deref(), Some("A1"));
    assert_eq!(labels[4].as_deref(), Some("A5"));
    assert_eq!(labels[7 * 5].as_deref(), Some("H1"));
    assert_eq!(labels[8 * 5 + 4].as_deref(), Some("J5"));
}

#[test]
fn the_visiting_order_follows_the_numbers() {
    let s = settings(EnumerateOrder::DownThenUp, StartCorner::TopLeft);
    assert_eq!(visiting_order(&soic8(), &s), [0, 1, 2, 3, 7, 6, 5, 4]);
}

#[test]
fn duplicates_list_each_repeated_number_once() {
    assert_eq!(
        duplicate_numbers(["1", "2", "2", "10", "10", "10", ""]),
        ["2", "10"]
    );
}
