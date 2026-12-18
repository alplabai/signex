use signex_types::net_class::{NetClass, NetClassStyle, NetLineStyle};
use signex_types::theme::Color;

use super::*;

fn add(name: &str) -> NetClassCommand {
    NetClassCommand::Add {
        class: NetClass::named(name),
    }
}

fn names(classes: &[NetClass]) -> Vec<&str> {
    classes.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn add_appends_and_undo_redo_round_trip() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    history.apply(&mut classes, add("Clock")).unwrap();
    assert_eq!(names(&classes), ["Power", "Clock"]);

    assert!(history.undo(&mut classes));
    assert_eq!(names(&classes), ["Power"]);
    assert!(history.redo(&mut classes));
    assert_eq!(names(&classes), ["Power", "Clock"]);
    assert!(!history.redo(&mut classes));
}

#[test]
fn a_new_edit_clears_the_redo_stack() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("A")).unwrap();
    assert!(history.undo(&mut classes));
    history.apply(&mut classes, add("B")).unwrap();
    assert!(!history.can_redo());
}

#[test]
fn empty_and_duplicate_names_are_refused_and_leave_no_history() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    assert_eq!(
        history.apply(&mut classes, add("  ")),
        Err(NetClassError::EmptyName)
    );
    assert_eq!(
        history.apply(&mut classes, add("Power")),
        Err(NetClassError::DuplicateName("Power".into()))
    );
    assert_eq!(classes.len(), 1);
    assert!(history.undo(&mut classes));
    assert!(!history.can_undo());
}

#[test]
fn the_no_class_picker_entry_cannot_be_a_class_name() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    assert_eq!(
        history.apply(&mut classes, add("(none)")),
        Err(NetClassError::ReservedName("(none)".into()))
    );
    assert_eq!(
        history.apply(
            &mut classes,
            NetClassCommand::Rename {
                from: "Power".into(),
                to: "(none)".into()
            }
        ),
        Err(NetClassError::ReservedName("(none)".into()))
    );
    assert_eq!(names(&classes), ["Power"]);
}

#[test]
fn rename_keeps_position_and_members() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("A")).unwrap();
    history.apply(&mut classes, add("B")).unwrap();
    history
        .apply(
            &mut classes,
            NetClassCommand::SetMembers {
                name: "A".into(),
                nets: vec!["GND".into(), " GND ".into(), "".into()],
                patterns: vec!["VCC*".into()],
            },
        )
        .unwrap();
    history
        .apply(
            &mut classes,
            NetClassCommand::Rename {
                from: "A".into(),
                to: "Rail".into(),
            },
        )
        .unwrap();
    assert_eq!(names(&classes), ["Rail", "B"]);
    assert_eq!(classes[0].nets, ["GND"]);
    assert_eq!(classes[0].patterns, ["VCC*"]);
}

#[test]
fn set_style_validates_the_width() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    let style = NetClassStyle {
        color: Some(Color::new(255, 0, 0, 255)),
        wire_width_mm: Some(0.4),
        line: Some(NetLineStyle::Dashed),
    };
    history
        .apply(
            &mut classes,
            NetClassCommand::SetStyle {
                name: "Power".into(),
                style,
            },
        )
        .unwrap();
    assert_eq!(classes[0].style, style);

    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let result = history.apply(
            &mut classes,
            NetClassCommand::SetStyle {
                name: "Power".into(),
                style: NetClassStyle {
                    wire_width_mm: Some(bad),
                    ..style
                },
            },
        );
        assert_eq!(result, Err(NetClassError::InvalidWidth), "{bad}");
    }
    assert_eq!(classes[0].style, style);
}

#[test]
fn move_reorders_precedence_and_clamps() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    for n in ["A", "B", "C"] {
        history.apply(&mut classes, add(n)).unwrap();
    }
    history
        .apply(
            &mut classes,
            NetClassCommand::Move {
                name: "C".into(),
                to_index: 0,
            },
        )
        .unwrap();
    assert_eq!(names(&classes), ["C", "A", "B"]);
    history
        .apply(
            &mut classes,
            NetClassCommand::Move {
                name: "C".into(),
                to_index: 99,
            },
        )
        .unwrap();
    assert_eq!(names(&classes), ["A", "B", "C"]);
}

#[test]
fn unknown_class_is_an_error_and_remove_is_undoable() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    assert_eq!(
        history.apply(&mut classes, NetClassCommand::Remove { name: "X".into() }),
        Err(NetClassError::Unknown("X".into()))
    );
    history.apply(&mut classes, add("A")).unwrap();
    history
        .apply(&mut classes, NetClassCommand::Remove { name: "A".into() })
        .unwrap();
    assert!(classes.is_empty());
    assert!(history.undo(&mut classes));
    assert_eq!(names(&classes), ["A"]);
}

#[test]
fn a_no_op_command_adds_no_history_step() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("A")).unwrap();
    history
        .apply(
            &mut classes,
            NetClassCommand::Rename {
                from: "A".into(),
                to: "A".into(),
            },
        )
        .unwrap();
    assert!(history.undo(&mut classes));
    assert!(classes.is_empty());
    assert!(!history.can_undo());
}

#[test]
fn commands_round_trip_through_json() {
    let command = NetClassCommand::SetStyle {
        name: "Power".into(),
        style: NetClassStyle {
            color: Some(Color::new(0x12, 0x34, 0x56, 255)),
            wire_width_mm: Some(0.5),
            line: Some(NetLineStyle::Dotted),
        },
    };
    let json = serde_json::to_string(&command).unwrap();
    assert!(json.contains("\"command\":\"set_style\""), "{json}");
    assert!(json.contains("#123456"), "{json}");
    assert_eq!(
        serde_json::from_str::<NetClassCommand>(&json).unwrap(),
        command
    );
}

#[test]
fn undo_depth_is_bounded() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    for i in 0..(HISTORY_LIMIT + 20) {
        history.apply(&mut classes, add(&format!("C{i}"))).unwrap();
    }
    let mut steps = 0;
    while history.undo(&mut classes) {
        steps += 1;
    }
    assert_eq!(steps, HISTORY_LIMIT);
}

fn with_nets(name: &str, nets: &[&str]) -> NetClass {
    let mut class = NetClass::named(name);
    class.nets = nets.iter().map(|n| n.to_string()).collect();
    class
}

#[test]
fn assign_net_moves_a_net_between_classes_in_one_undo_step() {
    let mut classes = vec![with_nets("Power", &["VCC"]), with_nets("Clock", &[])];
    let mut history = NetClassHistory::default();

    history
        .apply(
            &mut classes,
            NetClassCommand::AssignNet {
                net: "VCC".into(),
                class: Some("Clock".into()),
            },
        )
        .unwrap();

    assert!(classes[0].nets.is_empty());
    assert_eq!(classes[1].nets, ["VCC"]);
    assert!(history.undo(&mut classes));
    assert_eq!(classes[0].nets, ["VCC"]);
    assert!(classes[1].nets.is_empty());
    assert!(!history.can_undo(), "the move was a single step");
}

/// #3682: a legacy padded member (" VCC ") is the net VCC, so assigning VCC
/// elsewhere takes it out of its old class.
#[test]
fn assign_net_removes_a_padded_member_of_another_class() {
    let mut classes = vec![with_nets("A", &[" VCC ", "TX _CH1"]), with_nets("B", &[])];
    let mut history = NetClassHistory::default();
    history
        .apply(
            &mut classes,
            NetClassCommand::AssignNet {
                net: "VCC".into(),
                class: Some("B".into()),
            },
        )
        .unwrap();
    assert_eq!(classes[0].nets, ["TX _CH1"]);
    assert_eq!(classes[1].nets, ["VCC"]);
}

#[test]
fn assign_net_to_none_removes_it_from_every_class() {
    let mut classes = vec![with_nets("A", &["X"]), with_nets("B", &["X"])];
    let mut history = NetClassHistory::default();

    history
        .apply(
            &mut classes,
            NetClassCommand::AssignNet {
                net: " X ".into(),
                class: None,
            },
        )
        .unwrap();

    assert!(classes.iter().all(|c| c.nets.is_empty()));
}

#[test]
fn assign_net_to_an_unknown_class_is_refused_and_changes_nothing() {
    let mut classes = vec![with_nets("A", &["X"])];
    let before = classes.clone();
    let mut history = NetClassHistory::default();

    let result = history.apply(
        &mut classes,
        NetClassCommand::AssignNet {
            net: "X".into(),
            class: Some("Nope".into()),
        },
    );

    assert_eq!(result, Err(NetClassError::Unknown("Nope".into())));
    assert_eq!(classes, before);
    assert!(!history.can_undo());
}

#[test]
fn assigning_a_net_already_in_the_class_is_a_no_op() {
    let mut classes = vec![with_nets("A", &["X", "Y"])];
    let mut history = NetClassHistory::default();

    history
        .apply(
            &mut classes,
            NetClassCommand::AssignNet {
                net: "X".into(),
                class: Some("A".into()),
            },
        )
        .unwrap();

    assert!(!history.can_undo());
}

#[test]
fn assign_net_round_trips_through_json() {
    let command = NetClassCommand::AssignNet {
        net: "VCC".into(),
        class: Some("Power".into()),
    };
    let json = serde_json::to_string(&command).unwrap();
    assert_eq!(
        serde_json::from_str::<NetClassCommand>(&json).unwrap(),
        command
    );
}

#[test]
fn step_ids_are_never_reused_across_eviction_undo_and_redo() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    let mut seen = std::collections::HashSet::new();
    for i in 0..(HISTORY_LIMIT + 20) {
        history.apply(&mut classes, add(&format!("C{i}"))).unwrap();
        let id = history.top_undo_id().unwrap();
        assert!(seen.insert(id), "id {id} was minted twice");
    }
    // The oldest 20 steps were evicted, their ids stay spent.
    assert!(history.undo(&mut classes));
    let redo_id = history.top_redo_id().unwrap();
    assert!(history.redo(&mut classes));
    assert_eq!(
        history.top_undo_id(),
        Some(redo_id),
        "an id travels with its step"
    );
    history.apply(&mut classes, add("Fresh")).unwrap();
    assert!(
        seen.insert(history.top_undo_id().unwrap()),
        "a new step is a new id"
    );
    // Undoing everything leaves the oldest kept step's id below the newest.
    while history.undo(&mut classes) {}
    assert!(history.top_redo_id().is_some());
    assert!(!history.can_undo());
}

#[test]
fn the_depth_is_a_parameter_and_lowering_it_trims_the_oldest() {
    let mut classes = Vec::new();
    let mut history = NetClassHistory::with_depth(3);
    for i in 0..5 {
        history.apply(&mut classes, add(&format!("C{i}"))).unwrap();
    }
    let mut steps = 0;
    while history.undo(&mut classes) {
        steps += 1;
    }
    assert_eq!((steps, classes.len()), (3, 2), "depth 3 keeps three steps");
    while history.redo(&mut classes) {}

    history.set_undo_depth(1);
    assert!(history.undo(&mut classes));
    assert!(!history.undo(&mut classes), "one step left after lowering");
    assert_eq!(classes.len(), 4);
}

#[test]
fn depth_one_and_a_thousand_are_honoured() {
    for depth in [1, 1000] {
        let mut classes = Vec::new();
        let mut history = NetClassHistory::with_depth(depth);
        for i in 0..depth + 2 {
            history.apply(&mut classes, add(&format!("C{i}"))).unwrap();
        }
        let mut steps = 0;
        while history.undo(&mut classes) {
            steps += 1;
        }
        assert_eq!(steps, depth);
    }
}

/// #2400: a class's board rules are set as one undo step; a negative or
/// non-finite value is refused and leaves the table as it was.
#[test]
fn board_rules_are_one_step_and_checked() {
    use signex_types::net_class::NetClassBoardRules;
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    let rules = NetClassBoardRules {
        clearance: 0.3,
        trace_width: 0.5,
        via_diameter: 0.8,
        via_drill: 0.4,
        diff_pair_gap: 0.0,
        diff_pair_width: 0.0,
    };
    let set = |rules| NetClassCommand::SetBoardRules {
        name: "Power".into(),
        rules,
    };
    history.apply(&mut classes, set(rules)).unwrap();
    assert_eq!(classes[0].board_rules(), rules);
    assert_eq!((classes[0].clearance, classes[0].trace_width), (0.3, 0.5));
    assert!(history.undo(&mut classes));
    assert_eq!(classes[0].board_rules(), NetClassBoardRules::default());
    assert!(history.redo(&mut classes));

    let bad = NetClassBoardRules {
        via_drill: -0.1,
        ..rules
    };
    assert_eq!(
        history.apply(&mut classes, set(bad)),
        Err(NetClassError::InvalidBoardRule("via_drill"))
    );
    let nan = NetClassBoardRules {
        clearance: f64::NAN,
        ..rules
    };
    assert!(history.apply(&mut classes, set(nan)).is_err());
    assert_eq!(classes[0].board_rules(), rules);
    let unknown = NetClassCommand::SetBoardRules {
        name: "Clock".into(),
        rules,
    };
    assert_eq!(
        history.apply(&mut classes, unknown),
        Err(NetClassError::Unknown("Clock".into()))
    );
}

/// #2400: a batch is one undo step, and one refused edit refuses it all.
#[test]
fn a_batch_is_one_step_and_all_or_nothing() {
    use signex_types::net_class::NetClassBoardRules;
    let mut classes = Vec::new();
    let mut history = NetClassHistory::default();
    history.apply(&mut classes, add("Power")).unwrap();
    let rules = NetClassBoardRules {
        trace_width: 0.5,
        ..NetClassBoardRules::default()
    };
    let style = NetClassStyle {
        color: Some(Color::new(0x12, 0x34, 0x56, 0xFF)),
        ..NetClassStyle::default()
    };
    let batch = NetClassCommand::Batch {
        commands: vec![
            NetClassCommand::SetStyle {
                name: "Power".into(),
                style,
            },
            NetClassCommand::SetBoardRules {
                name: "Power".into(),
                rules,
            },
        ],
    };
    history.apply(&mut classes, batch).unwrap();
    assert_eq!((classes[0].style, classes[0].trace_width), (style, 0.5));
    assert!(history.undo(&mut classes));
    assert_eq!(
        classes[0],
        NetClass::named("Power"),
        "one undo takes both back"
    );

    let refused = NetClassCommand::Batch {
        commands: vec![
            NetClassCommand::SetBoardRules {
                name: "Power".into(),
                rules,
            },
            NetClassCommand::Remove {
                name: "Clock".into(),
            },
        ],
    };
    assert!(apply_net_class_command(&mut classes, refused).is_err());
    assert_eq!(
        classes[0],
        NetClass::named("Power"),
        "nothing of a refused batch lands"
    );
}
