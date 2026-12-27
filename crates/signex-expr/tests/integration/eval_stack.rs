//! #4302: the evaluator walks a body with a work stack on the heap, so the
//! evaluation budget's tree levels cost no thread stack. A tree exactly
//! [`MAX_EVAL_DEPTH`] levels deep evaluates, one level more is `TooDeep`,
//! and the deepest walks fit a 256 KiB thread on Linux (a margin check, so
//! a return to per-level recursion fails on Linux CI too, not only on a
//! Windows debug build).

use signex_expr::{ExprError, ExprNode, MAX_EVAL_DEPTH, NoBindings, Quantity, UnaryOp, eval};

/// A tree `levels` deep: negations around the plain number 1.
fn negations(levels: usize) -> ExprNode {
    let mut node = ExprNode::literal_count(1.0);
    for _ in 1..levels {
        node = ExprNode::Unary(UnaryOp::Neg, Box::new(node));
    }
    node
}

#[test]
fn a_tree_exactly_at_the_budget_evaluates() {
    let value = eval(&negations(MAX_EVAL_DEPTH), &NoBindings).expect("within the budget");
    let negated = (MAX_EVAL_DEPTH - 1) % 2 == 1;
    let want = if negated { -1.0 } else { 1.0 };
    assert_eq!(value, Quantity::count(want));
}

#[test]
fn a_tree_one_level_past_the_budget_is_too_deep() {
    let refused = eval(&negations(MAX_EVAL_DEPTH + 1), &NoBindings);
    assert_eq!(
        refused,
        Err(ExprError::TooDeep {
            max: MAX_EVAL_DEPTH
        })
    );
}

#[cfg(target_os = "linux")]
mod small_stack {
    use std::collections::BTreeMap;

    use signex_expr::{MAX_EXPR_CHAIN, MAX_EXPR_DEPTH, parse};

    use super::*;

    /// The deepest walks run on a 256 KiB thread: the tree at the budget,
    /// two full-chain references into a third full-chain body (the budget
    /// runs out in it), and a chain of [`MAX_EXPR_DEPTH`] references, the
    /// one recursion left and so the most thread stack. Each tree is built
    /// and dropped outside the small thread.
    #[test]
    fn the_deepest_walks_fit_a_256_kib_thread() {
        let tree = std::sync::Arc::new(negations(MAX_EVAL_DEPTH));
        let shared = std::sync::Arc::clone(&tree);
        let at_budget = on_small_stack(move || eval(&shared, &NoBindings).map(|q| q.value));
        assert!(at_budget.is_ok(), "{at_budget:?}");

        let tail = "+0".repeat(MAX_EXPR_CHAIN - 1);
        let table: BTreeMap<String, String> = [
            ("a0".to_string(), format!("= a1{tail}")),
            ("a1".to_string(), format!("= a2{tail}")),
            ("a2".to_string(), format!("= 1{tail}")),
        ]
        .into_iter()
        .collect();
        let chained = on_small_stack(move || eval(&parse("a0").unwrap(), &table).map(|q| q.value));
        assert!(
            matches!(chained, Err(ExprError::TooDeep { .. })),
            "{chained:?}"
        );

        let last = MAX_EXPR_DEPTH - 1;
        let links: BTreeMap<String, String> = (0..=last)
            .map(|n| {
                let body = if n == last {
                    "= 1".to_string()
                } else {
                    format!("= a{}", n + 1)
                };
                (format!("a{n}"), body)
            })
            .collect();
        let linked = on_small_stack(move || eval(&parse("a0").unwrap(), &links).map(|q| q.value));
        assert_eq!(linked, Ok(1.0), "every link is followed");
    }

    /// `run` on a 256 KiB thread; an overflow aborts the test binary.
    fn on_small_stack(
        run: impl FnOnce() -> Result<f64, ExprError> + Send + 'static,
    ) -> Result<f64, ExprError> {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(run)
            .unwrap()
            .join()
            .expect("the evaluation returned instead of overflowing")
    }
}
