//! Expression evaluator.
//!
//! Walks the [`ExprNode`] tree and produces a [`Quantity`] with unit
//! checking on every operator. Names are looked up through a
//! [`Resolver`]. Cleanroom; no third-party expression-evaluator source
//! consulted.
//!
//! # Semantics summary
//!
//! - `Add` / `Sub` — operands must share a unit family (and, for derived
//!   units, a dimension). Length+Length converts RHS to LHS unit before
//!   adding; the result keeps LHS's unit. Same for Angle+Angle and
//!   Dimensionless+Dimensionless.
//! - `Mul` — a length or angle times a plain number keeps its unit, as
//!   does a plain number times a plain number. Every other product
//!   multiplies in base units and adds the dimension exponents, so
//!   `mm * mm` is an area and `V * A` is a power.
//! - `Div` — `Length / Length → Dimensionless`,
//!   `Length / Dimensionless → Length`, `Angle / Dimensionless → Angle`,
//!   `Dimensionless / Dimensionless → Dimensionless`. Every other quotient
//!   subtracts the dimension exponents (`3.3V / 10mA` is `330Ω`).
//! - `Mod` — needs equal dimensions or a plain divisor; the remainder keeps
//!   the dividend's unit (`5mm % 2mm` is `1mm`).
//! - `Pow` — the exponent must be dimensionless. A plain base takes any
//!   exponent; a base with a unit needs a whole exponent up to
//!   [`crate::MAX_DIM_EXPONENT`], and `x ^ 1` is `x` unchanged.
//! - Comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`) — operands must
//!   share a family and dimension; the result is a `Dimensionless` `0.0`
//!   or `1.0`. `==` and `!=` use a `1e-12` tolerance against the canonical
//!   value to avoid exact-equality footguns; the strict orderings use
//!   exact `f64` comparison.
//! - Logical (`&&`, `||`) — operands must be `Dimensionless`; any
//!   non-zero value is true.
//! - `Unary(Neg)` — negate the value, keep the unit.
//! - `Unary(Not)` — operand must be `Dimensionless`; result is the
//!   logical inverse as `Dimensionless` `0.0` or `1.0`.
//! - `Ternary` — condition must be `Dimensionless`.
//! - `Lookup` — match key against each entry of `keys` (same family +
//!   value within tolerance) and return `eval(values[i])`. Errors if
//!   no match or shapes differ.
//! - `Call` — see [`crate::Func`].
//! - `Ref` — resolved through the [`Resolver`]. A name met again while
//!   it is still being evaluated is [`ExprError::Cycle`]; a chain of more
//!   than [`MAX_EXPR_DEPTH`] references is [`ExprError::TooDeep`], and so is
//!   a walk deeper than [`MAX_EVAL_DEPTH`] tree levels summed over every
//!   body the references lead into.

use std::borrow::Cow;

use crate::ast::{BinOp, ExprNode, UnaryOp};
use crate::flat::{Flat, flatten_borrowed, flatten_owned};
use crate::resolver::{Binding, Resolver};
use crate::source::{FieldText, classify};
use crate::unit::{Quantity, Unit, UnitFamily, parse_quantity};
use crate::{ExprError, MAX_EVAL_DEPTH, MAX_EXPR_DEPTH};

/// Tolerance for `Eq`/`Ne` comparisons and `Lookup` key matching, in
/// canonical units (mm for Length, rad for Angle, raw for Count, base
/// units for a derived dimension).
pub(crate) const EQ_TOL: f64 = 1e-12;

/// Walk `node` and produce a [`Quantity`], looking names up in `resolver`.
///
/// Each operator is unit-checked before reduction. Errors are bubbled up as
/// [`ExprError`]. The walk, the bodies references lead into included, runs
/// on one work stack on the heap over bodies laid out flat ([`crate::flat`]),
/// so neither a deep tree nor a long reference chain costs thread stack
/// (#4302).
pub fn eval(node: &ExprNode, resolver: &dyn Resolver) -> Result<Quantity, ExprError> {
    Evaluator {
        resolver,
        active: Vec::new(),
        bodies: vec![flatten_borrowed(node)],
        steps: vec![Step::Enter(At { body: 0, node: 0 }, 0)],
        values: Vec::new(),
    }
    .run()
}

/// A node of one of the bodies of an evaluation: the body's place on the
/// body stack and the node's index in it.
#[derive(Debug, Clone, Copy)]
struct At {
    body: usize,
    node: usize,
}

impl At {
    /// The node `node` of the same body.
    fn to(self, node: usize) -> At {
        At { node, ..self }
    }
}

/// One evaluation: the resolver, the names being evaluated right now
/// (innermost last, for cycle detection), the bodies being walked (the
/// caller's first, then one per name in `active`), what is left to do and
/// the values computed.
struct Evaluator<'r> {
    resolver: &'r dyn Resolver,
    active: Vec<String>,
    bodies: Vec<Vec<Flat>>,
    steps: Vec<Step>,
    values: Vec<Quantity>,
}

/// What is left to do of the walk. A level is the tree levels above a
/// node, counted across every reference followed: the budget
/// [`MAX_EVAL_DEPTH`] bounds.
enum Step {
    /// Evaluate the node, entered at `level`.
    Enter(At, usize),
    /// The left operand's value is on the value stack: evaluate the right
    /// one at `level`, then apply the operator.
    Rhs(BinOp, At, usize),
    /// Both operands' values are on the value stack.
    Apply(BinOp),
    /// The operand's value is on the value stack.
    Unary(UnaryOp),
    /// The condition's value is on the value stack: evaluate one branch.
    Pick(At, At, usize),
    /// The call at `At`: its first `done` arguments' values are on the value
    /// stack.
    Args(At, usize, usize),
    /// The lookup at `At`: its key's value is on the value stack, then key
    /// `at`'s.
    LookupCmp(At, usize, usize),
    /// A node's value is on top of the value stack: it must be finite.
    Finite,
    /// The body of the innermost name in `active` is evaluated: the name is
    /// done and its body is dropped.
    EndRef,
}

impl Evaluator<'_> {
    /// Run the walk to its value: the walk a recursive interpreter makes, in
    /// the same order and with the same checks, its stack on the heap.
    fn run(mut self) -> Result<Quantity, ExprError> {
        while let Some(step) = self.steps.pop() {
            self.step(step)?;
        }
        Ok(self.values.pop().expect("a walk leaves its value"))
    }

    fn node(&self, at: At) -> &Flat {
        &self.bodies[at.body][at.node]
    }

    fn step(&mut self, step: Step) -> Result<(), ExprError> {
        match step {
            Step::Enter(at, level) => return self.enter(at, level),
            Step::Rhs(op, rhs, level) => {
                self.steps.push(Step::Apply(op));
                self.steps.push(Step::Enter(rhs, level));
            }
            Step::Apply(op) => {
                let rv = operand(&mut self.values);
                let lv = operand(&mut self.values);
                self.values.push(eval_binop(op, lv, rv)?);
            }
            Step::Unary(op) => {
                let v = operand(&mut self.values);
                self.values.push(eval_unaryop(op, v)?);
            }
            Step::Pick(then_branch, else_branch, level) => {
                let raw = operand(&mut self.values).as_count()?;
                let branch = if raw != 0.0 { then_branch } else { else_branch };
                self.steps.push(Step::Enter(branch, level));
            }
            Step::Args(at, done, level) => return self.call_step(at, done, level),
            Step::LookupCmp(at, key, level) => return self.lookup_step(at, key, level),
            Step::Finite => return finite(&self.values),
            Step::EndRef => {
                self.active.pop();
                self.bodies.pop();
            }
        }
        Ok(())
    }

    /// Start the node at `at` on `level`: refused past the budget, else its
    /// value checked finite once its children are done.
    fn enter(&mut self, at: At, level: usize) -> Result<(), ExprError> {
        if level >= MAX_EVAL_DEPTH {
            return Err(ExprError::TooDeep {
                max: MAX_EVAL_DEPTH,
            });
        }
        let below = level + 1;
        self.steps.push(Step::Finite);
        // The body by field, so the steps and values can be pushed while
        // the node is read.
        let push = match &self.bodies[at.body][at.node] {
            Flat::Literal(q) => {
                self.values.push(*q);
                return Ok(());
            }
            Flat::Ref(name) => {
                let name = name.clone();
                return self.enter_ref(name, below);
            }
            Flat::Binary(op, lhs, rhs) => [
                Step::Rhs(*op, at.to(*rhs), below),
                Step::Enter(at.to(*lhs), below),
            ],
            Flat::Unary(op, inner) => [Step::Unary(*op), Step::Enter(at.to(*inner), below)],
            Flat::Ternary(cond, then_branch, else_branch) => [
                Step::Pick(at.to(*then_branch), at.to(*else_branch), below),
                Step::Enter(at.to(*cond), below),
            ],
            Flat::Lookup { key, keys, values } => {
                if keys.len() != values.len() {
                    return Err(ExprError::LookupShapeMismatch);
                }
                let (key, first) = (at.to(*key), keys.first().map(|&first| at.to(first)));
                self.enter_lookup(at, key, first, below);
                return Ok(());
            }
            Flat::Call(..) => {
                self.steps.push(Step::Args(at, 0, below));
                return Ok(());
            }
        };
        self.steps.extend(push);
        Ok(())
    }

    /// Resolve `name` and evaluate what it is bound to, `depth` levels deep
    /// (the reference's own level and the ones above it): its body goes on
    /// the body stack, its name on `active`, and [`Step::EndRef`] takes both
    /// off once the body's value is computed.
    fn enter_ref(&mut self, name: String, depth: usize) -> Result<(), ExprError> {
        if self.active.contains(&name) {
            return Err(ExprError::Cycle(name));
        }
        if self.active.len() >= MAX_EXPR_DEPTH {
            return Err(ExprError::TooDeep {
                max: MAX_EXPR_DEPTH,
            });
        }
        let frames_left = MAX_EVAL_DEPTH.saturating_sub(depth);
        let binding = self
            .resolver
            .resolve_within(&name, frames_left)?
            .ok_or_else(|| ExprError::Unknown(name.clone()))?;
        let body = match binding {
            Binding::Value(q) => vec![Flat::Literal(q)],
            Binding::Expr(Cow::Borrowed(node)) => flatten_borrowed(node),
            Binding::Expr(Cow::Owned(node)) => flatten_owned(node),
            Binding::Text(text) => match classify(&text) {
                FieldText::Expression(body) => {
                    flatten_owned(crate::parse::parse_within(body, frames_left)?)
                }
                // A literal text is its value: no tree, no level.
                FieldText::Literal(literal) => {
                    self.values.push(parse_quantity(literal)?);
                    return Ok(());
                }
            },
        };
        self.active.push(name);
        self.bodies.push(body);
        let root = At {
            body: self.bodies.len() - 1,
            node: 0,
        };
        self.steps.push(Step::EndRef);
        self.steps.push(Step::Enter(root, depth));
        Ok(())
    }

    /// Start the lookup at `at`: its key `key`, then its first key `first`
    /// (none: no key matches once the key is evaluated).
    fn enter_lookup(&mut self, at: At, key: At, first: Option<At>, level: usize) {
        match first {
            Some(first) => {
                self.steps.push(Step::LookupCmp(at, 0, level));
                self.steps.push(Step::Enter(first, level));
            }
            None => self.steps.push(Step::LookupCmp(at, usize::MAX, level)),
        }
        self.steps.push(Step::Enter(key, level));
    }

    /// [`Step::Args`]: evaluate the call's next argument, or, with every
    /// argument's value on the value stack, apply the function.
    fn call_step(&mut self, at: At, done: usize, level: usize) -> Result<(), ExprError> {
        let Flat::Call(func, args) = self.node(at) else {
            unreachable!("Args steps name a call");
        };
        let (func, count, next) = (*func, args.len(), args.get(done).copied());
        match next {
            Some(arg) => {
                self.steps.push(Step::Args(at, done + 1, level));
                self.steps.push(Step::Enter(at.to(arg), level));
            }
            None => {
                let given = self.values.split_off(self.values.len() - count);
                self.values.push(crate::func::apply(func, &given)?);
            }
        }
        Ok(())
    }

    /// [`Step::LookupCmp`]: with key `key`'s value on top of the lookup
    /// key's, evaluate the matching entry, else go on to the next key; no
    /// key left is [`ExprError::LookupNoMatch`]. `usize::MAX` is a lookup
    /// with no key: only the key's value is on the stack.
    fn lookup_step(&mut self, at: At, key: usize, level: usize) -> Result<(), ExprError> {
        if key == usize::MAX {
            return Err(ExprError::LookupNoMatch);
        }
        let Flat::Lookup { keys, values, .. } = self.node(at) else {
            unreachable!("LookupCmp steps name a lookup");
        };
        let (entry, next) = (values[key], keys.get(key + 1).copied());
        let k_q = operand(&mut self.values);
        let key_q = *self.values.last().expect("the lookup key");
        if same_canonical(key_q, k_q)? {
            self.values.pop();
            self.steps.push(Step::Enter(at.to(entry), level));
        } else if let Some(next) = next {
            self.steps.push(Step::LookupCmp(at, key + 1, level));
            self.steps.push(Step::Enter(at.to(next), level));
        } else {
            return Err(ExprError::LookupNoMatch);
        }
        Ok(())
    }
}

/// The value a step reads off the top of the value stack; the walk pushes
/// one before every step that reads it.
fn operand(values: &mut Vec<Quantity>) -> Quantity {
    values.pop().expect("a step's operand")
}

/// [`Step::Finite`]: the value on top of the value stack must be finite.
/// `powf`, overflowing products and the like can yield NaN / inf with no
/// error of their own; refuse to hand those to the solver or bake.
fn finite(values: &[Quantity]) -> Result<(), ExprError> {
    let q = *values.last().expect("a node's value");
    if q.value.is_finite() {
        Ok(())
    } else {
        Err(ExprError::NonFinite(format!("{}", q.value)))
    }
}

/// Apply a binary operator to two already-evaluated quantities.
fn eval_binop(op: BinOp, lhs: Quantity, rhs: Quantity) -> Result<Quantity, ExprError> {
    match op {
        BinOp::Add => eval_add_sub(lhs, rhs, |a, b| a + b),
        BinOp::Sub => eval_add_sub(lhs, rhs, |a, b| a - b),
        BinOp::Mul => eval_mul(lhs, rhs),
        BinOp::Div => eval_div(lhs, rhs),
        BinOp::Mod => eval_mod(lhs, rhs),
        BinOp::Pow => eval_pow(lhs, rhs),
        BinOp::Eq => eval_compare(lhs, rhs, CompareOp::Eq),
        BinOp::Ne => eval_compare(lhs, rhs, CompareOp::Ne),
        BinOp::Lt => eval_compare(lhs, rhs, CompareOp::Lt),
        BinOp::Le => eval_compare(lhs, rhs, CompareOp::Le),
        BinOp::Gt => eval_compare(lhs, rhs, CompareOp::Gt),
        BinOp::Ge => eval_compare(lhs, rhs, CompareOp::Ge),
        BinOp::And => eval_logical(lhs, rhs, |a, b| a && b),
        BinOp::Or => eval_logical(lhs, rhs, |a, b| a || b),
    }
}

/// Apply `Neg` or `Not` to a single quantity.
fn eval_unaryop(op: UnaryOp, v: Quantity) -> Result<Quantity, ExprError> {
    match op {
        UnaryOp::Neg => Ok(Quantity {
            value: -v.value,
            unit: v.unit,
        }),
        UnaryOp::Not => {
            let raw = v.as_count()?;
            Ok(Quantity::count(if raw == 0.0 { 1.0 } else { 0.0 }))
        }
    }
}

/// Add / subtract — operands must share a family. RHS is converted to
/// LHS's unit before applying `f`; the result keeps LHS's unit.
fn eval_add_sub(
    lhs: Quantity,
    rhs: Quantity,
    f: fn(f64, f64) -> f64,
) -> Result<Quantity, ExprError> {
    let lf = lhs.unit.family();
    let rf = rhs.unit.family();
    if lf != rf {
        return Err(ExprError::UnitMismatch {
            lhs: lhs.unit,
            rhs: rhs.unit,
        });
    }
    if lf == UnitFamily::Derived {
        // Derived values are already in base units; only the dimensions
        // have to agree.
        if lhs.unit != rhs.unit {
            return Err(ExprError::UnitMismatch {
                lhs: lhs.unit,
                rhs: rhs.unit,
            });
        }
        return Ok(Quantity {
            value: f(lhs.value, rhs.value),
            unit: lhs.unit,
        });
    }
    // Both sides share a family; convert RHS into LHS's unit so the
    // result keeps LHS's unit.
    let rhs_in_lhs_unit = convert_to(rhs, lhs.unit)?;
    Ok(Quantity {
        value: f(lhs.value, rhs_in_lhs_unit),
        unit: lhs.unit,
    })
}

/// Multiplication. The scaling cases keep the operand's own unit, exactly
/// as before unit algebra; every other product is formed in base units.
fn eval_mul(lhs: Quantity, rhs: Quantity) -> Result<Quantity, ExprError> {
    let lf = lhs.unit.family();
    let rf = rhs.unit.family();
    match (lf, rf) {
        (UnitFamily::Length, UnitFamily::Count) => Ok(Quantity {
            value: lhs.value * rhs.value,
            unit: lhs.unit,
        }),
        (UnitFamily::Count, UnitFamily::Length) => Ok(Quantity {
            value: lhs.value * rhs.value,
            unit: rhs.unit,
        }),
        (UnitFamily::Angle, UnitFamily::Count) => Ok(Quantity {
            value: lhs.value * rhs.value,
            unit: lhs.unit,
        }),
        (UnitFamily::Count, UnitFamily::Angle) => Ok(Quantity {
            value: lhs.value * rhs.value,
            unit: rhs.unit,
        }),
        (UnitFamily::Count, UnitFamily::Count) => Ok(Quantity::count(lhs.value * rhs.value)),
        // Length × Length is an area, V × A a power: multiply in base
        // units and add the exponents. A host that only accepts lengths,
        // angles and counts (the sketch) rejects the result at its own
        // boundary.
        _ => {
            let (lv, ld) = lhs.to_base();
            let (rv, rd) = rhs.to_base();
            Ok(Quantity::from_base(lv * rv, ld.times(rd)?))
        }
    }
}

/// Quotient of two quantities outside the same-family cases of
/// [`eval_div`]: base units, exponents subtracted.
fn derived_quotient(lhs: Quantity, rhs: Quantity) -> Result<Quantity, ExprError> {
    let (lv, ld) = lhs.to_base();
    let (rv, rd) = rhs.to_base();
    check_nonzero(rv)?;
    Ok(Quantity::from_base(lv / rv, ld.per(rd)?))
}

/// Division. Length / Length collapses to Dimensionless; the scaling
/// cases mirror [`eval_mul`] and every other pair goes to
/// [`derived_quotient`]. A zero divisor on any branch surfaces
/// [`ExprError::Domain`] rather than producing inf / NaN — `1mm / 0`
/// would otherwise flow into the LM solver as a poisoned state and
/// silently break convergence.
fn eval_div(lhs: Quantity, rhs: Quantity) -> Result<Quantity, ExprError> {
    let lf = lhs.unit.family();
    let rf = rhs.unit.family();
    match (lf, rf) {
        (UnitFamily::Length, UnitFamily::Length) => {
            // Convert both to mm so the ratio is well-defined.
            let l_mm = lhs.as_mm()?;
            let r_mm = rhs.as_mm()?;
            check_nonzero(r_mm)?;
            Ok(Quantity::count(l_mm / r_mm))
        }
        (UnitFamily::Length | UnitFamily::Angle, UnitFamily::Count) => {
            check_nonzero(rhs.value)?;
            Ok(Quantity {
                value: lhs.value / rhs.value,
                unit: lhs.unit,
            })
        }
        (UnitFamily::Angle, UnitFamily::Angle) => {
            let l_rad = lhs.as_rad()?;
            let r_rad = rhs.as_rad()?;
            check_nonzero(r_rad)?;
            Ok(Quantity::count(l_rad / r_rad))
        }
        (UnitFamily::Count, UnitFamily::Count) => {
            check_nonzero(rhs.value)?;
            Ok(Quantity::count(lhs.value / rhs.value))
        }
        _ => derived_quotient(lhs, rhs),
    }
}

/// Remainder: a piece of the dividend, so it keeps the dividend's unit. A
/// plain divisor divides the written value (`7mm % 2` is `1mm`); a divisor
/// of the dividend's dimension is read in the dividend's unit
/// (`5mm % 2mm` is `1mm`, `370deg % 360deg` is `10deg`). Any other pair is
/// a mismatch, and a zero divisor is [`ExprError::Domain`] as for `/`.
fn eval_mod(lhs: Quantity, rhs: Quantity) -> Result<Quantity, ExprError> {
    let divisor = if rhs.unit == Unit::Dimensionless {
        rhs.value
    } else if lhs.dimension() == rhs.dimension() {
        convert_to(rhs, lhs.unit)?
    } else {
        return Err(ExprError::UnitMismatch {
            lhs: lhs.unit,
            rhs: rhs.unit,
        });
    };
    check_nonzero(divisor)?;
    Ok(Quantity {
        value: lhs.value.rem_euclid(divisor),
        unit: lhs.unit,
    })
}

/// Reject a zero divisor before we feed it to `/` or `%`. Pure-zero
/// equality is intentional; sub-ULP non-zero values still divide
/// cleanly under f64 (returning a large finite ratio rather than inf).
pub(crate) fn check_nonzero(divisor: f64) -> Result<(), ExprError> {
    if divisor == 0.0 {
        Err(ExprError::Domain("division by zero".into()))
    } else {
        Ok(())
    }
}

/// Power. A plain base takes any plain exponent. A base with a unit needs
/// a whole exponent (its dimension exponents are multiplied by it), except
/// that `x ^ 1` returns `x` with its own unit.
fn eval_pow(base: Quantity, exp: Quantity) -> Result<Quantity, ExprError> {
    // Exponent must be dimensionless.
    if exp.unit.family() != UnitFamily::Count {
        return Err(ExprError::UnitMismatch {
            lhs: base.unit,
            rhs: exp.unit,
        });
    }
    let e = exp.value;
    if base.unit.family() == UnitFamily::Count {
        return Ok(Quantity::count(base.value.powf(e)));
    }
    if (e - 1.0).abs() < EQ_TOL {
        return Ok(base);
    }
    let limit = f64::from(crate::MAX_DIM_EXPONENT);
    if e.fract() != 0.0 || e.abs() > limit {
        return Err(ExprError::Domain(format!(
            "{:?}^{e}: a value with a unit needs a whole exponent up to {limit}",
            base.unit
        )));
    }
    let n = e as i32;
    let (value, dim) = base.to_base();
    Ok(Quantity::from_base(value.powi(n), dim.raised_to(n)?))
}

/// Comparison operators classified for [`eval_compare`].
#[derive(Clone, Copy)]
enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Comparison — operands must share a family; canonicalise both sides
/// (mm, rad, or raw) and compare. Returns a `Dimensionless` `0.0` or
/// `1.0`.
fn eval_compare(lhs: Quantity, rhs: Quantity, op: CompareOp) -> Result<Quantity, ExprError> {
    let lf = lhs.unit.family();
    let rf = rhs.unit.family();
    if lf != rf {
        return Err(ExprError::UnitMismatch {
            lhs: lhs.unit,
            rhs: rhs.unit,
        });
    }
    let (l, r) = canonical_pair(lhs, rhs)?;
    let result = match op {
        CompareOp::Eq => (l - r).abs() <= EQ_TOL,
        CompareOp::Ne => (l - r).abs() > EQ_TOL,
        CompareOp::Lt => l < r,
        CompareOp::Le => l <= r,
        CompareOp::Gt => l > r,
        CompareOp::Ge => l >= r,
    };
    Ok(Quantity::count(if result { 1.0 } else { 0.0 }))
}

/// Logical `&&` / `||` — both operands must be `Dimensionless`; non-zero
/// is true.
fn eval_logical(
    lhs: Quantity,
    rhs: Quantity,
    f: fn(bool, bool) -> bool,
) -> Result<Quantity, ExprError> {
    let l = lhs.as_count()?;
    let r = rhs.as_count()?;
    let result = f(l != 0.0, r != 0.0);
    Ok(Quantity::count(if result { 1.0 } else { 0.0 }))
}

/// Convert `q` into the unit `target_unit`. Caller has already
/// verified that the families match.
fn convert_to(q: Quantity, target_unit: Unit) -> Result<f64, ExprError> {
    if q.unit == target_unit {
        return Ok(q.value);
    }
    match target_unit.family() {
        UnitFamily::Length => Ok(q.as_mm()? / target_unit.base_factor()),
        UnitFamily::Angle => Ok(q.as_rad()? / target_unit.base_factor()),
        UnitFamily::Count => Ok(q.as_count()?),
        // Derived values are stored in base units already.
        UnitFamily::Derived => Ok(q.value),
    }
}

/// Convert two same-family quantities to canonical units (mm / rad /
/// raw / base) and return the pair. Two derived quantities must share a
/// dimension.
fn canonical_pair(lhs: Quantity, rhs: Quantity) -> Result<(f64, f64), ExprError> {
    debug_assert_eq!(lhs.unit.family(), rhs.unit.family());
    Ok(match lhs.unit.family() {
        UnitFamily::Length => (lhs.as_mm()?, rhs.as_mm()?),
        UnitFamily::Angle => (lhs.as_rad()?, rhs.as_rad()?),
        UnitFamily::Count => (lhs.as_count()?, rhs.as_count()?),
        UnitFamily::Derived => {
            if lhs.unit != rhs.unit {
                return Err(ExprError::UnitMismatch {
                    lhs: lhs.unit,
                    rhs: rhs.unit,
                });
            }
            (lhs.value, rhs.value)
        }
    })
}

/// Two quantities count as equal for `Lookup` matching iff they share
/// a family and dimension and their canonical values are within
/// `EQ_TOL`.
fn same_canonical(a: Quantity, b: Quantity) -> Result<bool, ExprError> {
    if a.unit.family() != b.unit.family() || a.dimension() != b.dimension() {
        return Ok(false);
    }
    let (av, bv) = canonical_pair(a, b)?;
    Ok((av - bv).abs() <= EQ_TOL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::NoBindings;

    fn ctx() -> NoBindings {
        NoBindings
    }

    #[test]
    fn literal_passes_through() {
        let q = eval(&ExprNode::literal_mm(0.5), &ctx()).unwrap();
        assert_eq!(q, Quantity::length(0.5));
    }

    #[test]
    fn add_same_unit() {
        let e = ExprNode::Binary(
            BinOp::Add,
            Box::new(ExprNode::literal_mm(1.0)),
            Box::new(ExprNode::literal_mm(2.0)),
        );
        let q = eval(&e, &ctx()).unwrap();
        assert_eq!(q, Quantity::length(3.0));
    }

    #[test]
    fn add_mixed_lengths_uses_lhs_unit() {
        // 1mm + 100mil = 1mm + 2.54mm = 3.54mm (result keeps LHS unit)
        let e = ExprNode::Binary(
            BinOp::Add,
            Box::new(ExprNode::Literal(Quantity {
                value: 1.0,
                unit: Unit::Mm,
            })),
            Box::new(ExprNode::Literal(Quantity {
                value: 100.0,
                unit: Unit::Mil,
            })),
        );
        let q = eval(&e, &ctx()).unwrap();
        assert_eq!(q.unit, Unit::Mm);
        assert!((q.value - 3.54).abs() < 1e-10);
    }

    #[test]
    fn unit_mismatch_errors() {
        let e = ExprNode::Binary(
            BinOp::Add,
            Box::new(ExprNode::literal_mm(1.0)),
            Box::new(ExprNode::Literal(Quantity {
                value: 90.0,
                unit: Unit::Deg,
            })),
        );
        assert!(matches!(
            eval(&e, &ctx()),
            Err(ExprError::UnitMismatch { .. })
        ));
    }

    #[test]
    fn div_by_zero_length_returns_domain_error() {
        // 1mm / 0mm — Length / Length branch.
        let e = ExprNode::Binary(
            BinOp::Div,
            Box::new(ExprNode::literal_mm(1.0)),
            Box::new(ExprNode::literal_mm(0.0)),
        );
        assert!(matches!(eval(&e, &ctx()), Err(ExprError::Domain(_))));
    }

    #[test]
    fn div_by_zero_count_returns_domain_error() {
        // 5 / 0 — Count / Count branch.
        let e = ExprNode::Binary(
            BinOp::Div,
            Box::new(ExprNode::Literal(Quantity::count(5.0))),
            Box::new(ExprNode::Literal(Quantity::count(0.0))),
        );
        assert!(matches!(eval(&e, &ctx()), Err(ExprError::Domain(_))));
    }

    #[test]
    fn mod_by_zero_returns_domain_error() {
        // 0 % 0 — the prompt-named edge case.
        let e = ExprNode::Binary(
            BinOp::Mod,
            Box::new(ExprNode::Literal(Quantity::count(0.0))),
            Box::new(ExprNode::Literal(Quantity::count(0.0))),
        );
        assert!(matches!(eval(&e, &ctx()), Err(ExprError::Domain(_))));
    }

    #[test]
    fn mod_by_zero_length_returns_domain_error() {
        // 5mm % 0mm — Length / Length branch via the Mod operator.
        let e = ExprNode::Binary(
            BinOp::Mod,
            Box::new(ExprNode::literal_mm(5.0)),
            Box::new(ExprNode::literal_mm(0.0)),
        );
        assert!(matches!(eval(&e, &ctx()), Err(ExprError::Domain(_))));
    }

    #[test]
    fn div_by_zero_angle_returns_domain_error() {
        // 90deg / 0deg — Angle / Angle branch.
        let e = ExprNode::Binary(
            BinOp::Div,
            Box::new(ExprNode::Literal(Quantity {
                value: 90.0,
                unit: Unit::Deg,
            })),
            Box::new(ExprNode::Literal(Quantity {
                value: 0.0,
                unit: Unit::Deg,
            })),
        );
        assert!(matches!(eval(&e, &ctx()), Err(ExprError::Domain(_))));
    }

    #[test]
    fn nonzero_divisor_still_works() {
        // Sanity: the check doesn't accidentally reject finite divisors.
        let e = ExprNode::Binary(
            BinOp::Div,
            Box::new(ExprNode::literal_mm(10.0)),
            Box::new(ExprNode::literal_mm(2.0)),
        );
        let q = eval(&e, &ctx()).unwrap();
        assert_eq!(q, Quantity::count(5.0));
    }
}
