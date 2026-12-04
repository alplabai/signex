use super::*;

fn resolved(text: &str) -> Result<(Resolved, Vec<Warning>), ErrorKind> {
    let mut warnings = Vec::new();
    let node = crate::json5::parse(text, &mut warnings).map_err(|error| error.kind)?;
    let source = crate::source::read(&node, &mut warnings).map_err(|error| error.kind)?;
    let resolved = resolve(&source, &mut warnings).map_err(|error| error.kind)?;
    Ok((resolved, warnings))
}

fn node_letters(resolved: &Resolved) -> Vec<(char, usize, usize)> {
    resolved
        .nodes
        .iter()
        .map(|node| (node.letter, node.lane, node.position))
        .collect()
}

#[test]
fn signal_cell_edges_get_automatic_nodes() {
    let result = resolved(
        "{signal: [{name: 'req', wave: '01..0'}, {name: 'ack', wave: '0.1.0'}],
          edge: ['req:1~>ack:2 t_ack']}",
    );
    let (resolved, _) = result.unwrap_or_default();
    assert_eq!(node_letters(&resolved), vec![('a', 0, 1), ('b', 1, 2)]);
    assert_eq!(
        resolved.arcs,
        vec![Arc {
            from: 'a',
            to: 'b',
            shape: "~>".to_string(),
            label: "t_ack".to_string()
        }]
    );
}

#[test]
fn automatic_letters_skip_hand_written_ones() {
    let result = resolved(
        "{signal: [{name: 'A', wave: '0101', node: '.a.b'}, {name: 'B', wave: '0101'}],
          edge: ['B:0->B:3', 'a~>b']}",
    );
    let (resolved, _) = result.unwrap_or_default();
    assert_eq!(
        node_letters(&resolved),
        vec![('a', 0, 1), ('b', 0, 3), ('c', 1, 0), ('d', 1, 3)]
    );
    assert_eq!(resolved.arcs.len(), 2);
}

#[test]
fn a_cell_with_a_hand_written_letter_reuses_it() {
    let result =
        resolved("{signal: [{name: 'A', wave: '0101', node: '.x..'}], edge: ['A:1~>A:3']}");
    let (resolved, _) = result.unwrap_or_default();
    assert_eq!(node_letters(&resolved), vec![('x', 0, 1), ('a', 0, 3)]);
    assert_eq!(
        resolved.arcs.first().map(|arc| (arc.from, arc.to)),
        Some(('x', 'a'))
    );
}

#[test]
fn an_unknown_signal_is_an_error() {
    let result = resolved("{signal: [{name: 'A', wave: '01'}], edge: ['B:0~>A:1']}");
    assert_eq!(
        result.err(),
        Some(ErrorKind::UnknownSignal {
            name: "B".to_string()
        })
    );
}

#[test]
fn a_repeated_signal_name_is_ambiguous() {
    let result = resolved(
        "{signal: [{name: 'A', wave: '01'}, {name: 'A', wave: '10'}], edge: ['A:0~>A:1']}",
    );
    assert_eq!(
        result.err(),
        Some(ErrorKind::AmbiguousSignal {
            name: "A".to_string()
        })
    );
}

#[test]
fn a_cell_past_the_wave_is_an_error() {
    let result = resolved("{signal: [{name: 'A', wave: '01'}], edge: ['A:0~>A:2']}");
    assert_eq!(
        result.err(),
        Some(ErrorKind::CellOutOfRange {
            signal: "A".to_string(),
            cell: 2,
            cells: 2
        })
    );
}

#[test]
fn more_than_the_free_letters_is_too_many_nodes() {
    let wave = "0".repeat(60);
    let edges: Vec<String> = (0..27)
        .map(|i| format!("'S:{}->S:{}'", 2 * i, 2 * i + 1))
        .collect();
    let text = format!(
        "{{signal: [{{name: 'S', wave: '{wave}', node: 'q'}}], edge: [{}]}}",
        edges.join(",")
    );
    assert_eq!(
        resolved(&text).err(),
        Some(ErrorKind::TooManyNodes {
            needed: 53,
            available: 51
        })
    );
}

#[test]
fn an_edge_to_a_missing_node_warns_and_is_dropped() {
    let result = resolved("{signal: [{name: 'A', wave: '01', node: '.a'}], edge: ['a~>z']}");
    let (resolved, warnings) = result.unwrap_or_default();
    assert!(resolved.arcs.is_empty());
    assert!(
        warnings
            .iter()
            .any(|warning| warning.kind == WarningKind::UnknownNode('z'))
    );
}

fn unknown_nodes(warnings: &[Warning]) -> Vec<char> {
    warnings
        .iter()
        .filter_map(|warning| match warning.kind {
            WarningKind::UnknownNode(letter) => Some(letter),
            _ => None,
        })
        .collect()
}

#[test]
fn automatic_letters_skip_letters_a_stock_edge_names() {
    let result = resolved(
        "{signal: [{name: 'req', wave: '01..'}, {name: 'ack', wave: '0.1.'}],
          edge: ['a~>b', 'req:1~>ack:2']}",
    );
    let (resolved, warnings) = result.unwrap_or_default();
    assert_eq!(unknown_nodes(&warnings), vec!['a', 'b']);
    assert_eq!(node_letters(&resolved), vec![('c', 0, 1), ('d', 1, 2)]);
    assert_eq!(
        resolved
            .arcs
            .iter()
            .map(|arc| (arc.from, arc.to))
            .collect::<Vec<_>>(),
        vec![('c', 'd')]
    );
}

#[test]
fn an_undefined_stock_letter_never_becomes_a_self_arc() {
    let result = resolved("{signal: [{name: 'ack', wave: '0.1.'}], edge: ['a~>ack:3']}");
    let (resolved, warnings) = result.unwrap_or_default();
    assert_eq!(unknown_nodes(&warnings), vec!['a']);
    assert_eq!(node_letters(&resolved), vec![('b', 0, 3)]);
    assert!(resolved.arcs.is_empty());
}

#[test]
fn an_unreadable_signal_cell_edge_is_an_error() {
    let result = resolved("{signal: [{name: 'A', wave: '01'}], edge: ['A:0 A:1']}");
    assert!(matches!(result.err(), Some(ErrorKind::InvalidEdge { .. })));
}
