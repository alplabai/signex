//! Every error carries the line and column of what it is about.

use signex_wavedrom::{ErrorKind, Expected, Limit, ValueType, parse};

/// The kind, line and column of the error `source` gives.
fn error_at(source: &str) -> (ErrorKind, u32, u32) {
    match parse(source) {
        Ok(_) => panic!("{source:?} parsed"),
        Err(error) => (error.kind, error.span.start.line, error.span.start.column),
    }
}

#[test]
fn a_syntax_error_reports_line_and_column() {
    let source = "{signal: [\n  {name: 'a' wave: '01'}\n]}";
    assert_eq!(
        error_at(source),
        (
            ErrorKind::UnexpectedChar {
                found: 'w',
                expected: Expected::CommaOrCloseBrace
            },
            2,
            14
        )
    );
}

#[test]
fn an_unclosed_string_points_at_its_quote() {
    assert_eq!(error_at("{signal: [{name: 'open}]}").1, 1);
    assert_eq!(error_at("{signal: [{name: 'open}]}").2, 18);
    assert_eq!(
        error_at("{signal: [{name: 'open}]}").0,
        ErrorKind::UnterminatedString
    );
}

#[test]
fn a_semantic_error_points_at_the_value() {
    let source = "{signal: [\n  {name: 'a', wave: '01', period: -2}\n]}";
    let (kind, line, column) = error_at(source);
    assert!(matches!(kind, ErrorKind::OutOfRange { ref key, .. } if key == "period"));
    assert_eq!((line, column), (2, 35));
}

#[test]
fn an_unknown_signal_in_a_signal_cell_edge_points_at_the_edge() {
    let source = "{signal: [{name: 'req', wave: '01'}],\n edge: ['req:0~>ack:1']}";
    assert_eq!(
        error_at(source),
        (
            ErrorKind::UnknownSignal {
                name: "ack".to_string()
            },
            2,
            9
        )
    );
}

#[test]
fn too_many_nodes_names_the_count() {
    let wave = "0".repeat(60);
    let edges: Vec<String> = (0..27)
        .map(|i| format!("'S:{}->S:{}'", 2 * i, 2 * i + 1))
        .collect();
    let source = format!(
        "{{signal: [{{name: 'S', wave: '{wave}'}}], edge: [{}]}}",
        edges.join(", ")
    );
    assert_eq!(
        error_at(&source).0,
        ErrorKind::TooManyNodes {
            needed: 54,
            available: 52
        }
    );
}

#[test]
fn the_root_must_be_an_object() {
    assert_eq!(error_at("[1, 2]"), (ErrorKind::RootNotObject, 1, 1));
}

#[test]
fn a_diagram_needs_a_signal_list() {
    assert_eq!(error_at("{head: {text: 'x'}}").0, ErrorKind::NoDiagram);
    assert_eq!(
        error_at("{signal: 'clk'}").0,
        ErrorKind::WrongType {
            key: "signal".to_string(),
            expected: ValueType::Array
        }
    );
}

#[test]
fn assign_diagrams_are_not_drawn_yet() {
    assert_eq!(
        error_at("{assign: [['out', 'a']]}").0,
        ErrorKind::UnsupportedDiagram {
            kind: "assign".to_string()
        }
    );
}

#[test]
fn a_threshold_out_of_range_is_an_error_with_its_span() {
    let source =
        "{signal: [{name: 'v', wave: '01'}], edge: [{edge: 'v:0~>v:1', thresholdHigh: 120}]}";
    let (kind, line, column) = error_at(source);
    assert!(matches!(kind, ErrorKind::OutOfRange { ref key, .. } if key == "thresholdHigh"));
    assert_eq!((line, column), (1, 78));
}

#[test]
fn a_nan_or_negative_threshold_is_out_of_range_at_the_value() {
    let source =
        "{signal: [{name: 'v', wave: '01'}], edge: [{edge: 'v:0~>v:1', thresholdLow: NaN}]}";
    let (kind, line, column) = error_at(source);
    assert!(matches!(kind, ErrorKind::OutOfRange { ref key, .. } if key == "thresholdLow"));
    assert_eq!((line, column), (1, 77));
    let source =
        "{signal: [{name: 'v', wave: '01'}],\n edge: [{edge: 'v:0~>v:1', thresholdHigh: -1}]}";
    let (kind, line, column) = error_at(source);
    assert!(matches!(kind, ErrorKind::OutOfRange { ref key, .. } if key == "thresholdHigh"));
    assert_eq!((line, column), (2, 43));
}

#[test]
fn a_huge_wave_is_too_large() {
    let source = format!(
        "{{signal: [{{name: 'a', wave: '0{}'}}], config: {{hscale: 100}}}}",
        ".".repeat(1000)
    );
    assert_eq!(
        error_at(&source).0,
        ErrorKind::TooLarge {
            what: Limit::BricksPerLane,
            limit: 16_384
        }
    );
}

/// `0<` then `groups` sub-cycle runs of one `1` and 63 `|` at period 64:
/// one brick per run but 63 break marks.
fn gap_heavy_wave(groups: usize) -> String {
    format!("0<{}", format!("1{}", "|".repeat(63)).repeat(groups))
}

fn too_large(source: &str) -> Option<Limit> {
    match parse(source) {
        Err(error) => match error.kind {
            ErrorKind::TooLarge { what, .. } => Some(what),
            _ => None,
        },
        Ok(_) => None,
    }
}

#[test]
fn break_marks_count_against_the_lane_cap() {
    let source = format!(
        "{{signal: [{{name: 'g', wave: '{}', period: 64}}]}}",
        gap_heavy_wave(261)
    );
    assert_eq!(too_large(&source), Some(Limit::BricksPerLane));
    let fits = format!(
        "{{signal: [{{name: 'g', wave: '{}', period: 64}}]}}",
        gap_heavy_wave(250)
    );
    assert!(parse(&fits).is_ok());
}

#[test]
fn break_marks_count_against_the_diagram_cap() {
    let lane = format!("{{wave: '{}', period: 64}}", gap_heavy_wave(250));
    let source = format!("{{signal: [{}]}}", vec![lane; 17].join(", "));
    assert_eq!(too_large(&source), Some(Limit::Bricks));
}

#[test]
fn bricks_count_against_the_diagram_cap() {
    let lane = format!("{{wave: '0{}'}}", ".".repeat(8000));
    let source = format!("{{signal: [{}]}}", vec![lane; 17].join(", "));
    assert_eq!(too_large(&source), Some(Limit::Bricks));
}

#[test]
fn more_than_1024_lanes_is_too_large() {
    let source = format!("{{signal: [{}]}}", vec!["{}"; 1025].join(", "));
    assert_eq!(too_large(&source), Some(Limit::Lanes));
    let fits = format!("{{signal: [{}]}}", vec!["{}"; 1024].join(", "));
    assert!(parse(&fits).is_ok());
}

#[test]
fn more_than_1024_groups_is_too_large() {
    let source = format!("{{signal: [{}]}}", vec!["[]"; 1025].join(", "));
    assert_eq!(too_large(&source), Some(Limit::Groups));
    let fits = format!("{{signal: [{}]}}", vec!["[]"; 1024].join(", "));
    assert!(parse(&fits).is_ok());
}

#[test]
fn more_than_4096_edges_is_too_large() {
    let source = format!(
        "{{signal: [{{name: 'a', wave: '01', node: '.a'}}], edge: [{}]}}",
        vec!["'a-a'"; 4097].join(", ")
    );
    assert_eq!(too_large(&source), Some(Limit::Edges));
}

#[test]
fn the_message_reads_line_column_and_what() {
    let error = parse("{signal: [}").err().map(|error| error.to_string());
    assert_eq!(
        error.as_deref(),
        Some("line 1, column 11: unexpected '}', expected a value")
    );
}
