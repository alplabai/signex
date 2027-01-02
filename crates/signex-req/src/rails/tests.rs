//! Rail budgets (#2943): the rails, their sources and loads from the parts'
//! parameters, and what keeps a budget from being told.

use signex_bom::{BomRow, BomTable};

use super::*;

fn part(designator: &str, fitted: u32, parameters: &[(&str, &str)]) -> BomRow {
    BomRow {
        references: vec![designator.to_string()],
        qty: 1,
        fitted_qty: fitted,
        custom: parameters
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        ..BomRow::default()
    }
}

fn table(rows: Vec<BomRow>) -> BomTable {
    BomTable {
        rows,
        ..BomTable::default()
    }
}

fn spec(voltage: f64, tolerance_percent: Option<f64>) -> RailSpec {
    RailSpec {
        voltage,
        tolerance_percent,
        current_limit_a: None,
    }
}

/// #3052: the listed limit wins over `Rail Supply`, as in the power tree;
/// without one the parameter is the supply.
#[test]
fn a_listed_current_limit_beats_the_rail_supply_parameter() {
    let parts = table(vec![
        part("U1", 1, &[("Rail Supply +3V3", "1A")]),
        part("U2", 1, &[("Rail Supply +3V3", "lots")]),
        part("U3", 1, &[("Rail Load +3V3", "0.4")]),
    ]);
    let listed = RailSpec {
        current_limit_a: Some(2.0),
        ..spec(3.3, None)
    };
    let rails = BTreeMap::from([("+3V3".to_string(), listed)]);
    let budget = &rail_budgets(&rails, &parts)[0];
    assert_eq!(budget.supply_a(), Some(2.0));
    assert_eq!(budget.to_json()["current_limit_a"], json!(2.0));
    assert!(
        budget.missing_data().is_empty(),
        "{:?}",
        budget.missing_data()
    );

    let one = table(vec![
        part("U1", 1, &[("Rail Supply +3V3", "1A")]),
        part("U3", 1, &[("Rail Load +3V3", "0.4")]),
    ]);
    let rails = BTreeMap::from([("+3V3".to_string(), spec(3.3, None))]);
    let budget = &rail_budgets(&rails, &one)[0];
    assert_eq!(budget.supply_a(), Some(1.0));
    assert_eq!(budget.to_json()["current_limit_a"], Value::Null);

    let over = RailSpec {
        current_limit_a: Some(0.3),
        ..spec(3.3, None)
    };
    let rails = Ok(BTreeMap::from([("+3V3".to_string(), over)]));
    let misses = rail_budget(&rails, Some(&Ok(one)), None, &wanted("+3V3"));
    assert_eq!(misses.len(), 1, "0.4 A draws over the listed 0.3 A");
}

#[test]
fn a_current_reads_in_amps_with_or_without_a_unit() {
    assert_eq!(parse_current_a("0.25"), Some(0.25));
    assert_eq!(parse_current_a(" 1.5 A "), Some(1.5));
    assert_eq!(parse_current_a("250mA"), Some(0.25));
    assert_eq!(parse_current_a("500 uA"), Some(0.0005));
    assert_eq!(parse_current_a("500µA"), Some(0.0005));
    for bad in ["", "a lot", "-1", "NaN", "inf", "1 kA"] {
        assert_eq!(parse_current_a(bad), None, "{bad}");
    }
}

#[test]
fn every_rail_listed_or_named_gets_its_source_and_fitted_loads() {
    let rails = BTreeMap::from([("+3V3".to_string(), spec(3.3, Some(5.0)))]);
    let parts = table(vec![
        part(
            "U1",
            1,
            &[("Rail Supply +3V3", "1A"), ("Rail Load +5V", "1.2")],
        ),
        part("U2", 1, &[("Rail Load +3V3", "250mA")]),
        part("U3", 1, &[("Rail Load +3V3", "0.1"), ("MPN", "X")]),
        part("U4", 0, &[("Rail Load +3V3", "5")]),
        part("U5", 1, &[("Rail Load +5V", "lots")]),
    ]);
    let budgets = rail_budgets(&rails, &parts);
    let names: Vec<&str> = budgets.iter().map(|b| b.net.as_str()).collect();
    assert_eq!(names, ["+3V3", "+5V"]);
    let rail = &budgets[0];
    assert_eq!(rail.supply_a(), Some(1.0));
    assert!(
        (rail.total_a() - 0.35).abs() < 1e-12,
        "a part not fitted draws nothing"
    );
    assert!(rail.missing_data().is_empty(), "{:?}", rail.missing_data());
    let answer = rail.to_json();
    assert_eq!(
        answer["source"],
        json!({"designator": "U1", "current_a": 1.0})
    );
    assert!((answer["headroom_a"].as_f64().unwrap() - 0.65).abs() < 1e-12);

    let five = &budgets[1];
    let missing = five.missing_data();
    assert_eq!(missing.len(), 3, "{missing:?}");
    assert!(missing[0].contains("no voltage"), "{missing:?}");
    assert!(missing[1].contains("no source"), "{missing:?}");
    assert!(missing[2].contains("`lots`"), "{missing:?}");
    assert_eq!(five.to_json()["source"], Value::Null);
}

#[test]
fn two_sources_or_none_leave_the_supply_untold() {
    let parts = table(vec![
        part("U1", 1, &[("Rail Supply VBAT", "1")]),
        part("U2", 1, &[("Rail Supply VBAT", "2")]),
        part("U3", 1, &[("Rail Load VBAT", "0.5")]),
    ]);
    let rails = BTreeMap::from([("VBAT".to_string(), spec(3.7, None))]);
    let budget = &rail_budgets(&rails, &parts)[0];
    assert_eq!(budget.supply_a(), None);
    assert!(budget.missing_data()[0].contains("2 sources"));
}

/// Without the board the figures stay, and each says it may be too high; the
/// rail has no headroom and a problem, so nothing reads it as met.
#[test]
fn an_unread_board_leaves_a_rail_with_parts_uncertain_and_without_headroom() {
    let parts = table(vec![
        part("U1", 1, &[("Rail Supply +3V3", "1A")]),
        part(
            "U2",
            1,
            &[("Rail Load +3V3", "0.25"), ("Rail Load +5V", "0.5")],
        ),
    ]);
    let listed = RailSpec {
        current_limit_a: Some(2.0),
        ..spec(5.0, None)
    };
    let rails = BTreeMap::from([
        ("+3V3".to_string(), spec(3.3, None)),
        ("+5V".to_string(), listed),
        ("+9V".to_string(), spec(9.0, None)),
    ]);
    let of = |net: &str, board_unread| {
        let budgets = rail_budgets(&rails, &parts);
        let found = budgets.iter().find(|budget| budget.net == net);
        found.expect("the rail").to_answer(board_unread)
    };

    let three = of("+3V3", true);
    assert_eq!(three["total_a"], json!(0.25), "{three}");
    assert_eq!(three["supply_a"], json!(1.0), "{three}");
    assert_eq!(three["headroom_a"], Value::Null, "{three}");
    assert_eq!(three["incomplete"], json!(true), "{three}");
    let all = [
        "source",
        "sources",
        "supply_a",
        "loads",
        "total_a",
        "headroom_a",
        "problems",
    ];
    assert_eq!(three["uncertain"], json!(all), "{three}");
    let problems = three["problems"].to_string();
    assert!(problems.contains("The board was not read"), "{problems}");

    let five = of("+5V", true);
    assert_eq!(five["supply_a"], json!(2.0), "the listed limit is sure");
    let drawn = ["loads", "total_a", "headroom_a", "problems"];
    assert_eq!(five["uncertain"], json!(drawn), "{five}");
    assert_eq!(five["headroom_a"], Value::Null, "{five}");

    for sure in [of("+9V", true), of("+3V3", false)] {
        assert_eq!(sure["incomplete"], json!(false), "{sure}");
        assert_eq!(sure["uncertain"], json!([]), "{sure}");
        assert!(!sure["problems"].to_string().contains("board"), "{sure}");
    }
    assert_eq!(of("+3V3", false)["headroom_a"], json!(0.75));
}

fn wanted(net: &str) -> RailWanted<'_> {
    RailWanted {
        net,
        voltage: None,
        tolerance_percent: None,
        max_current_a: None,
        margin_percent: None,
    }
}

#[test]
fn a_rail_passes_within_its_supply_less_the_margin_and_its_voltage() {
    let rails = Ok(BTreeMap::from([("+3V3".to_string(), spec(3.3, Some(2.0)))]));
    let parts = Ok(table(vec![
        part("U1", 1, &[("Rail Supply +3V3", "1")]),
        part("U2", 1, &[("Rail Load +3V3", "0.85")]),
    ]));
    let pass = RailWanted {
        voltage: Some(3.3),
        tolerance_percent: Some(5.0),
        margin_percent: Some(10.0),
        ..wanted("+3V*")
    };
    assert!(rail_budget(&rails, Some(&parts), None, &pass).is_empty());

    let tight = RailWanted {
        margin_percent: Some(20.0),
        ..wanted("+3V3")
    };
    let misses = rail_budget(&rails, Some(&parts), None, &tight);
    assert_eq!(misses.len(), 1);
    let evidence = &misses[0].evidence;
    assert!((evidence["limit_a"].as_f64().unwrap() - 0.8).abs() < 1e-12);
    assert_eq!(evidence["rail"]["loads"][0]["designator"], "U2");
    assert_eq!(evidence["rail"]["source"]["designator"], "U1");

    let capped = RailWanted {
        max_current_a: Some(0.5),
        ..wanted("+3V3")
    };
    assert_eq!(rail_budget(&rails, Some(&parts), None, &capped).len(), 1);

    let other_voltage = RailWanted {
        voltage: Some(5.0),
        ..wanted("+3V3")
    };
    let misses = rail_budget(&rails, Some(&parts), None, &other_voltage);
    assert!(
        misses[0].message.contains("not 5 V"),
        "{}",
        misses[0].message
    );
    let too_loose = RailWanted {
        voltage: Some(3.3),
        tolerance_percent: Some(1.0),
        ..wanted("+3V3")
    };
    assert_eq!(rail_budget(&rails, Some(&parts), None, &too_loose).len(), 1);
}

/// Each rail with a part on it was worked out without the board, so it is not
/// checked, whether it comes out within its limit or over it. A rail no part
/// is on misses what it missed with the board read.
#[test]
fn an_unread_board_leaves_only_the_rails_with_parts_unchecked() {
    let rails = Ok(BTreeMap::from([
        ("+3V3".to_string(), spec(3.3, None)),
        ("+9V".to_string(), spec(9.0, None)),
    ]));
    let parts = Ok(table(vec![
        part("U1", 1, &[("Rail Supply +3V3", "1")]),
        part("U2", 1, &[("Rail Load +3V3", "0.25")]),
    ]));
    let board = UnreadBoard {
        path: "/p/demo.snxpcb".into(),
        reason: "missing".into(),
        words: "missing".into(),
        told: None,
    };
    let of = |unread, wanted: &RailWanted| rail_budget(&rails, Some(&parts), unread, wanted);

    let met = wanted("+3V3");
    assert!(of(None, &met).is_empty());
    let misses = of(Some(&board), &met);
    assert_eq!(misses.len(), 1);
    assert!(misses[0].unchecked, "it could not be checked");
    let evidence = &misses[0].evidence;
    assert_eq!(evidence["board"], json!("/p/demo.snxpcb"));
    assert_eq!(evidence["reason"], json!("missing"));
    assert_eq!(evidence["rail"]["headroom_a"], Value::Null);
    assert_eq!(evidence["rail"]["incomplete"], json!(true));

    let over = RailWanted {
        max_current_a: Some(0.1),
        ..wanted("+3V3")
    };
    let unchecked = |unread| -> Vec<bool> {
        let misses = of(unread, &over);
        misses.iter().map(|miss| miss.unchecked).collect()
    };
    assert_eq!(unchecked(None), [false], "with the board it is measured");
    assert_eq!(unchecked(Some(&board)), [true, true]);

    let said = |misses: Vec<Miss>| -> Vec<(String, Value)> {
        let said = misses.into_iter();
        said.map(|miss| (miss.message, Value::Object(miss.evidence)))
            .collect()
    };
    let empty = wanted("+9V");
    assert_eq!(said(of(Some(&board), &empty)), said(of(None, &empty)));
}

#[test]
fn missing_data_and_an_unreadable_ask_are_findings_never_a_pass() {
    let parts = Ok(table(vec![part("U2", 1, &[("Rail Load +3V3", "0.1")])]));
    let none = Ok(BTreeMap::new());
    let misses = rail_budget(&none, Some(&parts), None, &wanted("+3V3"));
    assert_eq!(misses.len(), 2, "no voltage and no source");
    assert_eq!(
        rail_budget(&none, Some(&parts), None, &wanted("VBUS")).len(),
        1
    );
    let unread = Err("bad".to_string());
    assert_eq!(
        rail_budget(&unread, Some(&parts), None, &wanted("*")).len(),
        1
    );
    assert_eq!(rail_budget(&none, None, None, &wanted("*")).len(), 1);
    let ask = RailWanted {
        tolerance_percent: Some(5.0),
        margin_percent: Some(100.0),
        ..wanted(" ")
    };
    assert_eq!(rail_budget(&none, Some(&parts), None, &ask).len(), 3);
}

#[test]
fn a_current_drops_trailing_zeros_and_a_bare_minus() {
    assert_eq!(amps(0.5), "0.5");
    assert_eq!(amps(2.0), "2");
    assert_eq!(amps(-0.00001), "0");
}
