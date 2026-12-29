//! An expression tree laid out flat (#4302): every node in one `Vec`, its
//! children by index. The evaluator holds nodes by index, so it can follow
//! a reference into another body on the same heap work stack without a
//! borrow into a tree it owns, and a body is laid out and dropped without
//! recursion however deep it is.

use crate::ast::{BinOp, ExprNode, Func, UnaryOp};
use crate::unit::Quantity;

/// One node of a flat body; a child is the index of a node of the same
/// body.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Flat {
    Literal(Quantity),
    Ref(String),
    Binary(BinOp, usize, usize),
    Unary(UnaryOp, usize),
    Ternary(usize, usize, usize),
    Lookup {
        key: usize,
        keys: Vec<usize>,
        values: Vec<usize>,
    },
    Call(Func, Vec<usize>),
}

/// A node's own part, before its children have indices.
enum Shape {
    Literal(Quantity),
    Ref(String),
    Binary(BinOp),
    Unary(UnaryOp),
    Ternary,
    /// A lookup with `keys` keys; its children are the key, the keys, then
    /// the values.
    Lookup(usize),
    Call(Func),
}

impl Shape {
    /// The flat node, its children at `ids` in the order [`Split::split`]
    /// gave them.
    fn with(self, ids: &[usize]) -> Flat {
        match self {
            Shape::Literal(q) => Flat::Literal(q),
            Shape::Ref(name) => Flat::Ref(name),
            Shape::Binary(op) => Flat::Binary(op, ids[0], ids[1]),
            Shape::Unary(op) => Flat::Unary(op, ids[0]),
            Shape::Ternary => Flat::Ternary(ids[0], ids[1], ids[2]),
            Shape::Lookup(keys) => Flat::Lookup {
                key: ids[0],
                keys: ids[1..=keys].to_vec(),
                values: ids[keys + 1..].to_vec(),
            },
            Shape::Call(func) => Flat::Call(func, ids.to_vec()),
        }
    }
}

/// A tree node that can be taken apart into its own part and its children:
/// a borrowed one (the caller's tree), or an owned one (a body a resolver
/// gave or a text parsed), whose children are moved out so nothing is
/// dropped recursively.
trait Split: Sized {
    fn split(self) -> (Shape, Vec<Self>);
}

impl<'a> Split for &'a ExprNode {
    fn split(self) -> (Shape, Vec<&'a ExprNode>) {
        match self {
            ExprNode::Literal(q) => (Shape::Literal(*q), Vec::new()),
            ExprNode::Ref(name) => (Shape::Ref(name.clone()), Vec::new()),
            ExprNode::Binary(op, lhs, rhs) => (Shape::Binary(*op), vec![&**lhs, &**rhs]),
            ExprNode::Unary(op, inner) => (Shape::Unary(*op), vec![&**inner]),
            ExprNode::Ternary(cond, then_branch, else_branch) => (
                Shape::Ternary,
                vec![&**cond, &**then_branch, &**else_branch],
            ),
            ExprNode::Lookup { key, keys, values } => {
                let children = std::iter::once(&**key).chain(keys).chain(values);
                (Shape::Lookup(keys.len()), children.collect())
            }
            ExprNode::Call(func, args) => (Shape::Call(*func), args.iter().collect()),
        }
    }
}

impl Split for ExprNode {
    fn split(self) -> (Shape, Vec<ExprNode>) {
        match self {
            ExprNode::Literal(q) => (Shape::Literal(q), Vec::new()),
            ExprNode::Ref(name) => (Shape::Ref(name), Vec::new()),
            ExprNode::Binary(op, lhs, rhs) => (Shape::Binary(op), vec![*lhs, *rhs]),
            ExprNode::Unary(op, inner) => (Shape::Unary(op), vec![*inner]),
            ExprNode::Ternary(cond, then_branch, else_branch) => {
                (Shape::Ternary, vec![*cond, *then_branch, *else_branch])
            }
            ExprNode::Lookup { key, keys, values } => {
                let count = keys.len();
                let children = std::iter::once(*key).chain(keys).chain(values);
                (Shape::Lookup(count), children.collect())
            }
            ExprNode::Call(func, args) => (Shape::Call(func), args),
        }
    }
}

/// `root` laid out flat, the root at index 0. A work stack on the heap, so
/// a deep tree costs no thread stack.
fn flatten<S: Split>(root: S) -> Vec<Flat> {
    let placeholder = || Flat::Literal(Quantity::count(0.0));
    let mut flat = vec![placeholder()];
    let mut todo = vec![(root, 0_usize)];
    while let Some((node, at)) = todo.pop() {
        let (shape, children) = node.split();
        let first = flat.len();
        flat.extend(children.iter().map(|_| placeholder()));
        let ids: Vec<usize> = (first..flat.len()).collect();
        flat[at] = shape.with(&ids);
        todo.extend(children.into_iter().zip(ids));
    }
    flat
}

/// The caller's tree laid out flat.
pub(crate) fn flatten_borrowed(root: &ExprNode) -> Vec<Flat> {
    flatten(root)
}

/// An owned tree laid out flat and taken apart as it goes.
pub(crate) fn flatten_owned(root: ExprNode) -> Vec<Flat> {
    flatten(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_and_its_owned_copy_lay_out_alike() {
        let tree = crate::parse("lookup(2, [1, 2], [10, 20]) + min(1, 2) * -(3 > 2 ? a : 4)")
            .expect("parses");
        let flat = flatten_borrowed(&tree);
        assert_eq!(flatten_owned(tree), flat);
        assert!(matches!(flat[0], Flat::Binary(BinOp::Add, _, _)));
    }
}
