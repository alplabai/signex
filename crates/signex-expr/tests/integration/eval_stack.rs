//! #4302: the evaluator walks a body with a work stack on the heap, so the
//! evaluation budget's tree levels cost no thread stack. A tree exactly
//! [`MAX_EVAL_DEPTH`] levels deep evaluates, one level more is `TooDeep`,
//! and the deepest walks fit a 256 KiB thread on Linux (a margin check, so
//! a return to per-level recursion fails on Linux CI too, not only on a
//! Windows debug build).

use std::collections::BTreeMap;

use signex_expr::{
    ExprError, ExprNode, MAX_EVAL_DEPTH, MAX_EXPR_DEPTH, NoBindings, Quantity, UnaryOp, eval, parse,
};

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

/// `a0` to `a<count - 1>`, each naming the next, the last the number 1: a
/// chain of `count` references from `a0`.
fn links(count: usize) -> BTreeMap<String, String> {
    let last = count - 1;
    (0..=last)
        .map(|n| {
            let body = if n == last {
                "= 1".to_string()
            } else {
                format!("= a{}", n + 1)
            };
            (format!("a{n}"), body)
        })
        .collect()
}

/// The evaluator follows references on its heap stack (#4302): a chain of
/// [`MAX_EXPR_DEPTH`] references evaluates, one more is `TooDeep` at that
/// cap, and a name met again is a cycle, as before.
#[test]
fn a_reference_past_the_chain_cap_is_too_deep_and_a_loop_is_a_cycle() {
    let ok = eval(&parse("a0").unwrap(), &links(MAX_EXPR_DEPTH));
    assert_eq!(ok.map(|q| q.value), Ok(1.0));
    let past = eval(&parse("a0").unwrap(), &links(MAX_EXPR_DEPTH + 1));
    assert_eq!(
        past,
        Err(ExprError::TooDeep {
            max: MAX_EXPR_DEPTH
        })
    );
    let mut looped = links(3);
    looped.insert("a2".to_string(), "= a0 + 1".to_string());
    let cycle = eval(&parse("a0").unwrap(), &looped);
    assert_eq!(cycle, Err(ExprError::Cycle("a0".to_string())));
}

#[cfg(target_os = "linux")]
mod small_stack {
    use signex_expr::MAX_EXPR_CHAIN;

    use super::*;

    /// The tree at the budget, built and dropped outside the small thread.
    #[test]
    fn the_tree_at_the_budget_fits_a_256_kib_thread() {
        let tree = std::sync::Arc::new(negations(MAX_EVAL_DEPTH));
        let shared = std::sync::Arc::clone(&tree);
        let at_budget = on_small_stack(move || eval(&shared, &NoBindings).map(|q| q.value));
        assert!(at_budget.is_ok(), "{at_budget:?}");
    }

    /// Two full-chain references into a third full-chain body: the budget
    /// runs out in it.
    #[test]
    fn two_full_chain_references_fit_a_256_kib_thread() {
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
    }

    /// A chain of [`MAX_EXPR_DEPTH`] references, every one followed.
    #[test]
    fn a_chain_of_the_most_references_fits_a_256_kib_thread() {
        let links = super::links(MAX_EXPR_DEPTH);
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
