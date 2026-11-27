//! The input caps (#678): length, nesting depth, operator chain, and the
//! reference-chain depth the evaluator follows.

use std::collections::BTreeMap;

use signex_expr::{
    ExprError, MAX_EVAL_DEPTH, MAX_EXPR_CHAIN, MAX_EXPR_DEPTH, MAX_EXPR_LEN, PARSE_FRAME_WEIGHT,
    eval, parse,
};

#[test]
fn source_longer_than_the_cap_is_refused() {
    let src = "1".repeat(MAX_EXPR_LEN + 1);
    assert!(matches!(parse(&src), Err(ExprError::TooLong { .. })));
}

#[test]
fn nesting_deeper_than_the_cap_is_refused() {
    let src = format!(
        "{}1{}",
        "(".repeat(MAX_EXPR_DEPTH + 1),
        ")".repeat(MAX_EXPR_DEPTH + 1)
    );
    assert!(matches!(parse(&src), Err(ExprError::TooDeep { .. })));
}

#[test]
fn a_chain_longer_than_the_cap_is_refused() {
    let src = ["1"; MAX_EXPR_CHAIN + 2].join("+");
    assert!(matches!(parse(&src), Err(ExprError::ChainTooLong { .. })));
}

#[test]
fn a_reference_chain_deeper_than_the_cap_is_refused() {
    // n0 = n1, n1 = n2, ... : no cycle, but deeper than the evaluator follows.
    let table: BTreeMap<String, String> = (0..=MAX_EXPR_DEPTH + 1)
        .map(|k| (format!("n{k}"), format!("= n{}", k + 1)))
        .collect();
    assert!(matches!(
        eval(&parse("n0").unwrap(), &table),
        Err(ExprError::TooDeep { .. })
    ));
}

#[test]
fn chained_references_with_full_chains_do_not_overflow_the_stack() {
    let mut table: BTreeMap<String, String> = (0..MAX_EXPR_DEPTH)
        .map(|k| {
            (
                format!("n{k}"),
                format!("= n{}{}", k + 1, "+0".repeat(MAX_EXPR_CHAIN - 1)),
            )
        })
        .collect(); // each body ~515 bytes, under MAX_EXPR_LEN
    table.insert(format!("n{MAX_EXPR_DEPTH}"), "1".to_string());
    let joined = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || eval(&parse("n0").unwrap(), &table).is_err())
        .unwrap()
        .join();
    assert!(
        joined.is_ok() && joined.unwrap(),
        "a 64-deep reference chain is refused"
    );
}

#[test]
fn an_expression_at_the_caps_naming_a_body_at_the_caps_still_evaluates() {
    // Two full-chain bodies, one reached through the other: inside the
    // budget, so the shared recursion budget does not refuse real input.
    let body = |next: &str| format!("= {next}{}", "+0".repeat(MAX_EXPR_CHAIN - 1));
    let table: BTreeMap<String, String> = [
        ("a".to_string(), body("b")),
        ("b".to_string(), body("c")),
        ("c".to_string(), "1".to_string()),
    ]
    .into_iter()
    .collect();
    let joined = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || eval(&parse("a").unwrap(), &table).map(|q| q.value))
        .unwrap()
        .join();
    assert_eq!(joined.ok(), Some(Ok(1.0)));
}

/// Evaluate `a0` over `table` on a 1 MiB thread, the CI test profile's
/// smallest main-thread stack. An overflow aborts the test binary.
fn eval_on_small_stack(table: BTreeMap<String, String>) -> Result<f64, ExprError> {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || eval(&parse("a0").unwrap(), &table).map(|q| q.value))
        .unwrap()
        .join()
        .expect("the evaluation returned instead of overflowing")
}

/// `a0` and `a1` are full-chain bodies; `a1` names `c`.
fn long_chain_to(c: String) -> BTreeMap<String, String> {
    let tail = "+0".repeat(MAX_EXPR_CHAIN - 1);
    [
        ("a0".to_string(), format!("= a1{tail}")),
        ("a1".to_string(), format!("= c{tail}")),
        ("c".to_string(), c),
    ]
    .into_iter()
    .collect()
}

#[test]
fn a_deep_to_parse_body_at_the_end_of_a_long_chain_is_too_deep() {
    // #2682: the parse of `c` is charged to the evaluation budget.
    let bodies = [
        format!("= {}1{}", "(".repeat(31), ")".repeat(31)),
        format!("= {}1{}", "abs(".repeat(31), ")".repeat(31)),
        format!("= {}1", "-".repeat(62)),
    ];
    for c in bodies {
        let result = eval_on_small_stack(long_chain_to(c.clone()));
        assert!(
            matches!(result, Err(ExprError::TooDeep { .. })),
            "{c}: {result:?}"
        );
    }
}

#[test]
fn a_chain_past_the_eval_budget_with_a_shallow_body_is_too_deep() {
    // The control: three full-chain bodies before `c = 1`.
    let tail = "+0".repeat(MAX_EXPR_CHAIN - 1);
    let mut table = long_chain_to(format!("= a2{tail}"));
    table.insert("a2".to_string(), format!("= d{tail}"));
    table.insert("d".to_string(), "= 1".to_string());
    assert_eq!(
        eval_on_small_stack(table),
        Err(ExprError::TooDeep {
            max: MAX_EVAL_DEPTH
        })
    );
}

#[test]
fn a_shallow_chain_to_a_deep_to_parse_body_still_evaluates() {
    let table: BTreeMap<String, String> = [
        ("a0".to_string(), "= c".to_string()),
        (
            "c".to_string(),
            format!("= {}1{}", "(".repeat(31), ")".repeat(31)),
        ),
    ]
    .into_iter()
    .collect();
    assert_eq!(eval_on_small_stack(table), Ok(1.0));
}

#[test]
fn a_full_chain_body_naming_a_body_at_the_depth_cap_still_evaluates() {
    // The weight leaves room for the deepest body the parser accepts
    // behind one full-chain body.
    let tail = "+0".repeat(MAX_EXPR_CHAIN - 1);
    let table: BTreeMap<String, String> = [
        ("a0".to_string(), format!("= c{tail}")),
        (
            "c".to_string(),
            format!("= {}1{}", "(".repeat(31), ")".repeat(31)),
        ),
    ]
    .into_iter()
    .collect();
    const { assert!(MAX_EXPR_DEPTH * PARSE_FRAME_WEIGHT + MAX_EXPR_CHAIN < MAX_EVAL_DEPTH) };
    assert_eq!(eval_on_small_stack(table), Ok(1.0));
}

#[test]
fn the_deepest_body_the_budget_accepts_evaluates_on_a_small_stack() {
    // #2682: where the budget left, not the parser's depth cap, decides how
    // deep a referenced body may nest, the deepest body it accepts still
    // evaluates on a 1 MiB thread. That holds only while PARSE_FRAME_WEIGHT
    // is at least the stack cost of a parser level over an evaluator level;
    // a smaller weight overflows here and aborts the test binary.
    let full = "+0".repeat(MAX_EXPR_CHAIN - 1);
    let forms = [("(", ")"), ("abs(", ")"), ("-", "")];
    let mut decided_by_budget = 0;
    for tail_len in [0, 64, 128, 192, 224] {
        let tail = "+0".repeat(tail_len);
        for (open, close) in forms {
            let table = |n: usize| -> BTreeMap<String, String> {
                [
                    ("a0".to_string(), format!("= a1{full}")),
                    ("a1".to_string(), format!("= c{tail}")),
                    (
                        "c".to_string(),
                        format!("= {}1{}", open.repeat(n), close.repeat(n)),
                    ),
                ]
                .into_iter()
                .collect()
            };
            let budget_refused = Err(ExprError::TooDeep {
                max: MAX_EVAL_DEPTH,
            });
            let mut refused_by_budget = false;
            let mut deepest = None;
            for n in (0..=MAX_EXPR_DEPTH).rev() {
                let result = eval_on_small_stack(table(n));
                if matches!(result, Ok(v) if v.abs() == 1.0) {
                    deepest = Some(n);
                    break;
                }
                refused_by_budget |= result == budget_refused;
            }
            assert!(
                deepest.is_some(),
                "tail {tail_len}, {open}: no body evaluates"
            );
            if refused_by_budget {
                decided_by_budget += 1;
            }
        }
    }
    assert!(decided_by_budget > 0, "no case reached the budget boundary");
}
