// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The §G02t value statement's decision, shared by every route that has one
//! (cards `W48-QR-SCALAR-TYPES-R3` and `W48-QR-SCALAR-TYPES-R4`).
//!
//! A value statement performs exactly one §G02t operation — `a OP b`,
//! `a CMP b`, `-a` or `a as TYPE` — over operands that are either values a
//! route has already typed (with their number when it is known at check time)
//! or literals typed by their context. Card `W48-QR-SCALAR-TYPES-R3` wrote this
//! decision for the extern route's value namespace; card
//! `W48-QR-SCALAR-TYPES-R4` moved it here, unchanged, so the task route's
//! workers decide their value statements with the same function rather than a
//! second copy of it. `QCore.ScalarPositions` states it in Lean
//! (`decideBinary`, `decideBinary_refusal_is_raise`,
//! `decideBinary_raises_needs_permission`, …).
//!
//! What it decides, for one statement:
//!
//! * **Typing.** Operands of a binary operation or comparison have one type; a
//!   literal takes the other operand's type, `i32` when both are literals; two
//!   typed operands of different types refuse ([`ValueRefusal::MixedTypes`]).
//!   `bool` has no arithmetic, no negation, no ordering and no conversion.
//! * **Folding.** When every operand's number is known the operation is
//!   computed now; a fault is refused whatever the function permits
//!   ([`ValueRefusal::StaticFault`], naming the variant the typed path would
//!   raise).
//! * **Raising.** When an operand is known only at run time and the operation
//!   can fault (arithmetic, negation, a conversion that is not total), the
//!   statement raises `ArithmeticError` on a fault — admitted only when the
//!   caller says its row permits it ([`ValueRefusal::NeedsPermission`]).
//! * **Width.** `isize`/`usize` need the recorded target
//!   ([`ValueRefusal::NoRecordedTarget`]); [`Decider::used_target`] records
//!   that a width was read, so the route can publish the assumption.

use std::collections::BTreeSet;
use std::fmt;

use crate::scalar_floats::{FloatLiteral, LiteralError};
use crate::scalar_types::{
    self as st, ArithmeticError, Cmp, FloatEffect, FloatEffects, Op, RecordedTarget, ScalarType,
};

/// One operand as the decision sees it: a value its route already typed, with
/// its number when that is known at check time, or a literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Typed {
        ty: ScalarType,
        known: Option<i128>,
    },
    /// An integer literal, typed by its context (`i32` when there is none).
    Integer(i128),
    Bool(bool),
    /// A float literal (card `W48-QR-FLOATING-POINT`), typed by its context
    /// (`f64` when there is none) and read once at that type. Only a route
    /// whose reader admits floats produces one.
    Float(FloatLiteral),
}

/// The one operation a value statement performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Binary(Op, Operand, Operand),
    Compare(Cmp, Operand, Operand),
    Negate(Operand),
    Convert(Operand, ScalarType),
}

/// A nested §G02t value expression (card `W48-QR-VALUE-STATEMENT-EXPRESSIONS`),
/// typed bidirectionally and flattened to checked temporary steps in
/// left-to-right post-order by [`Decider::decide_expr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr<V = ()> {
    /// A route-typed value (with its route handle `V` and check-time number
    /// when known).
    Value {
        id: V,
        ty: ScalarType,
        known: Option<i128>,
    },
    /// An integer literal, typed by its context (`i32` when there is none).
    Integer(i128),
    /// A boolean literal (`bool`).
    Bool(bool),
    /// A float literal, typed by its context (`f64` when there is none).
    Float(FloatLiteral),
    Binary(Op, Box<Self>, Box<Self>),
    Compare(Cmp, Box<Self>, Box<Self>),
    Negate(Box<Self>),
    Convert(Box<Self>, ScalarType),
}

/// One operand of a flattened checked step (card
/// `W48-QR-VALUE-STATEMENT-EXPRESSIONS`): an original route value, an earlier
/// step's temporary result, or a typed constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOperand<V> {
    /// An original bound value from the route's environment.
    Value(V),
    /// The result of step `usize` in the same [`ExprDecision::steps`] vector.
    Temp(usize),
    /// A typed constant (a literal at its decided type).
    Constant { ty: ScalarType, value: i128 },
}

/// One atomic operation in a flattened expression step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOp<V> {
    Binary(Op, StepOperand<V>, StepOperand<V>),
    Compare(Cmp, StepOperand<V>, StepOperand<V>),
    Negate(StepOperand<V>),
    Convert(StepOperand<V>, ScalarType),
    /// A bare value or constant copy (e.g. parenthesized `(a)` or `(5)`).
    Copy(StepOperand<V>),
}

/// One checked, flattened step of a nested value expression, in left-to-right
/// post-order evaluation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckedStep<V> {
    pub op: StepOp<V>,
    /// The result's type (`bool` for a comparison).
    pub ty: ScalarType,
    /// The operation's own operand type (`ty` for everything except a
    /// comparison or conversion).
    pub operand_ty: ScalarType,
    /// The folded number when every operand of this step is known at check time.
    pub known: Option<i128>,
    /// Whether a run can raise `ArithmeticError` at this step.
    pub raises: bool,
}

/// The complete decision for a nested value expression (card
/// `W48-QR-VALUE-STATEMENT-EXPRESSIONS`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExprDecision<V> {
    /// The overall result's type.
    pub ty: ScalarType,
    /// The final step's operand type.
    pub operand_ty: ScalarType,
    /// The folded number when every operand in the expression is known at
    /// check time.
    pub known: Option<i128>,
    /// Whether any step in the expression can raise `ArithmeticError` at run
    /// time.
    pub raises: bool,
    /// Checked steps in left-to-right post-order evaluation order. Always
    /// non-empty: the last step produces the expression's final result.
    pub steps: Vec<CheckedStep<V>>,
}

/// What the decision says about one admitted statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    /// The result's type (`bool` for a comparison).
    pub ty: ScalarType,
    /// The operation's own type — its operands' — which is the result's for
    /// everything but a comparison and a conversion.
    pub operand_ty: ScalarType,
    /// The number, when every operand is known at check time.
    pub known: Option<i128>,
    /// Whether a run can raise `ArithmeticError` here.
    pub raises: bool,
}

/// Why a value is refused at a position. Each route reports these under its
/// own existing code; none allocates one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueRefusal {
    /// Two operands of different types: there is no implicit conversion.
    MixedTypes { left: ScalarType, right: ScalarType },
    /// Arithmetic, negation or an ordering on `bool`.
    NotAnInteger { operation: &'static str },
    /// A literal that is not a value of the type its context gives it.
    LiteralOutOfRange { literal: i128, ty: ScalarType },
    /// A declared `succeeds INTEGER` that is not a value of the declared result.
    OutcomeOutOfRange {
        callee: String,
        outcome: i128,
        ty: ScalarType,
    },
    /// A conversion to or from `bool`.
    NoConversion { from: ScalarType, to: ScalarType },
    /// `isize`/`usize` in a value statement with no recorded target.
    NoRecordedTarget { ty: ScalarType },
    /// An operation on known operands that faults: decided — and refused — at
    /// check time, whatever the row permits.
    StaticFault {
        error: ArithmeticError,
        ty: ScalarType,
    },
    /// An operation on an operand not known until run time that can fault, in
    /// a function whose row does not permit `throws<ArithmeticError>`.
    NeedsPermission { ty: ScalarType },
    /// A value of one type at a declared parameter of another.
    ArgumentType {
        parameter: usize,
        declared: ScalarType,
        supplied: ScalarType,
    },
    /// An integer literal where a float is wanted, or a float literal where
    /// an integer or `bool` is (card `W48-QR-FLOATING-POINT`): there is no
    /// implicit conversion between them.
    LiteralKind { ty: ScalarType, float: bool },
    /// A float literal that is no value of its type: it rounds to infinity,
    /// or a nonzero one rounds to zero.
    FloatLiteral { ty: ScalarType, error: LiteralError },
    /// `%` of a float: a float has `+ - * /` and unary `-` only.
    NoFloatRemainder { ty: ScalarType },
    /// A float comparison in a function whose row does not declare its effect
    /// (`partial_eq` for `==`/`!=`, `partial_ord` for the orderings), which is
    /// never inferred.
    NeedsFloatEffect { effect: FloatEffect, ty: ScalarType },
}

impl fmt::Display for ValueRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MixedTypes { left, right } => write!(
                f,
                "the operands are a `{left}` and a `{right}`; there is no implicit conversion, so \
                 convert one with `as` first"
            ),
            Self::NotAnInteger { operation } => {
                write!(f, "`bool` is not an integer and has no {operation}")
            }
            Self::LiteralOutOfRange { literal, ty } => write!(
                f,
                "`{literal}` is not a value of `{ty}`; a literal is range-checked against the type \
                 its context gives it, the minimum included"
            ),
            Self::OutcomeOutOfRange {
                callee,
                outcome,
                ty,
            } => write!(
                f,
                "`{callee}` declares a `{ty}` result and `succeeds {outcome}` is not a value of \
                 `{ty}`, so no run could return it"
            ),
            Self::NoConversion { from, to } => write!(
                f,
                "`{from} as {to}` is not a conversion: `bool` is not an integer, so nothing \
                 converts to or from it"
            ),
            Self::NoRecordedTarget { ty } => write!(
                f,
                "`{ty}` takes its width from a recorded target, none of which was supplied; the \
                 width is never guessed (supply one with `--recorded-target FILE`)"
            ),
            Self::StaticFault { error, ty } => write!(
                f,
                "this `{ty}` operation on values known at check time raises `{error}`, so it is \
                 refused now rather than run"
            ),
            Self::NeedsPermission { ty } => write!(
                f,
                "this `{ty}` operation reads a value known only at run time and can fault; the \
                 entry's row must declare `throws<ArithmeticError>` for the fault to take the \
                 typed error path (the program then exits `80 + tag`), and without it the \
                 operation is refused"
            ),
            Self::ArgumentType {
                parameter,
                declared,
                supplied,
            } => write!(
                f,
                "argument {parameter} is a `{supplied}` and the parameter is declared `{declared}`; \
                 there is no implicit conversion, so bind `let v = NAME as {declared};` first"
            ),
            Self::LiteralKind { ty, float: true } => write!(
                f,
                "a float literal is not a `{ty}`; a float is never implicitly an integer, so \
                 convert with `as`"
            ),
            Self::LiteralKind { ty, float: false } => write!(
                f,
                "an integer literal is not a `{ty}`; an integer is never implicitly a float, so \
                 write a float literal (`1.0`) or convert with `as`"
            ),
            Self::FloatLiteral { ty, error } => write!(f, "this `{ty}` literal {error}"),
            Self::NoFloatRemainder { ty } => write!(
                f,
                "`%` is an integer operation; `{ty}` has `+ - * /` and unary `-` only"
            ),
            Self::NeedsFloatEffect { effect, ty } => write!(
                f,
                "a `{ty}` comparison needs the `{}` effect, and the row does not declare it; float \
                 comparisons are partial (a NaN is unordered and `x == x` can be false), so `{}` is \
                 never inferred",
                effect.name(),
                effect.name()
            ),
        }
    }
}

/// The decision's one piece of state: whether any check read the width of
/// `isize`/`usize`, which is when the route's result depends on the recorded
/// target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decider {
    pub used_target: bool,
    /// The comparison effects the function's row declares (card
    /// `W48-QR-FLOATING-POINT`): empty by default, so a route that does not
    /// set them admits no float comparison.
    pub permitted: FloatEffects,
    /// The comparison effects the decided statements used.
    pub used: FloatEffects,
}

impl Decider {
    /// The width-bearing range check of `ty`, recording that the target was
    /// read, or the refusal when it is needed and absent.
    pub fn range(
        &mut self,
        ty: ScalarType,
        target: Option<&RecordedTarget>,
    ) -> Result<(i128, i128), ValueRefusal> {
        if ty.is_platform_width() {
            let range = ty
                .range(target)
                .map_err(|_| ValueRefusal::NoRecordedTarget { ty })?;
            self.used_target = true;
            return Ok(range);
        }
        Ok(ty.range(target).expect("a width is known here"))
    }

    /// The width check of `ty` when it has one: an integer's range (and, for
    /// `isize`/`usize`, the record); nothing for `bool` or a float.
    fn width(
        &mut self,
        ty: ScalarType,
        target: Option<&RecordedTarget>,
    ) -> Result<(), ValueRefusal> {
        if ty.is_integer() {
            self.range(ty, target)?;
        }
        Ok(())
    }

    /// A literal at `ty`: its number when it is a value of `ty`.
    pub fn literal_at(
        &mut self,
        literal: i128,
        ty: ScalarType,
        target: Option<&RecordedTarget>,
    ) -> Result<i128, ValueRefusal> {
        if ty == ScalarType::Bool {
            return Err(ValueRefusal::LiteralOutOfRange { literal, ty });
        }
        if ty.is_float() {
            return Err(ValueRefusal::LiteralKind { ty, float: false });
        }
        let (low, high) = self.range(ty, target)?;
        if low <= literal && literal <= high {
            Ok(literal)
        } else {
            Err(ValueRefusal::LiteralOutOfRange { literal, ty })
        }
    }

    /// The type and known number of one operand, a literal typed by `context`
    /// (`i32` when there is none).
    fn operand(
        &mut self,
        operand: Operand,
        context: Option<ScalarType>,
        target: Option<&RecordedTarget>,
    ) -> Result<(ScalarType, Option<i128>), ValueRefusal> {
        match operand {
            Operand::Typed { ty, known } => Ok((ty, known)),
            Operand::Bool(value) => Ok((ScalarType::Bool, Some(i128::from(value)))),
            Operand::Integer(literal) => {
                let ty = context.unwrap_or(ScalarType::I32);
                Ok((ty, Some(self.literal_at(literal, ty, target)?)))
            }
            Operand::Float(literal) => {
                let ty = context.unwrap_or(ScalarType::F64);
                if !ty.is_float() {
                    return Err(ValueRefusal::LiteralKind { ty, float: true });
                }
                let value = literal
                    .at(ty)
                    .map_err(|error| ValueRefusal::FloatLiteral { ty, error })?;
                Ok((ty, Some(value)))
            }
        }
    }

    /// The type of a binary operation's operands: a typed operand's type
    /// decides a literal's; two typed operands must agree; two literals are
    /// `i32`.
    fn pair(
        &mut self,
        left: Operand,
        right: Operand,
        target: Option<&RecordedTarget>,
    ) -> Result<(ScalarType, Option<i128>, Option<i128>), ValueRefusal> {
        let declared = |operand: Operand| match operand {
            Operand::Typed { ty, .. } => Some(ty),
            Operand::Bool(_) => Some(ScalarType::Bool),
            Operand::Integer(_) | Operand::Float(_) => None,
        };
        let context = declared(left).or(declared(right));
        let (lt, lk) = self.operand(left, context, target)?;
        let (rt, rk) = self.operand(right, context, target)?;
        if lt != rt {
            return Err(ValueRefusal::MixedTypes {
                left: lt,
                right: rt,
            });
        }
        Ok((lt, lk, rk))
    }

    /// Decide one value statement against the function's permission to raise
    /// `ArithmeticError`.
    pub fn decide(
        &mut self,
        operation: Operation,
        raises_permitted: bool,
        target: Option<&RecordedTarget>,
    ) -> Result<Decision, ValueRefusal> {
        let (ty, operand_ty, known, can_fault) = match operation {
            Operation::Binary(op, left, right) => {
                let (ty, a, b) = self.pair(left, right, target)?;
                if ty == ScalarType::Bool {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "arithmetic",
                    });
                }
                if ty.is_float() && op == Op::Rem {
                    return Err(ValueRefusal::NoFloatRemainder { ty });
                }
                self.width(ty, target)?;
                let known = match (a, b) {
                    (Some(a), Some(b)) => Some(
                        st::checked_error(op, ty, a, b, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty })?,
                    ),
                    _ => None,
                };
                // Card `W48-QR-FLOATING-POINT`: IEEE arithmetic never faults.
                (ty, ty, known, !ty.is_float())
            }
            Operation::Compare(cmp, left, right) => {
                let (ty, a, b) = self.pair(left, right, target)?;
                if ty == ScalarType::Bool && cmp.is_ordering() {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "ordering",
                    });
                }
                if ty.is_integer() {
                    self.range(ty, target)?;
                }
                // Card `W48-QR-FLOATING-POINT`: a float comparison needs its
                // effect in the row, which is never inferred.
                if ty.is_float() {
                    let effect = FloatEffect::of(cmp);
                    if !self.permitted.contains(effect) {
                        return Err(ValueRefusal::NeedsFloatEffect { effect, ty });
                    }
                    self.used.insert(effect);
                }
                let known = match (a, b) {
                    (Some(a), Some(b)) => st::compare(cmp, ty, a, b).map(i128::from),
                    _ => None,
                };
                (ScalarType::Bool, ty, known, false)
            }
            Operation::Negate(operand) => {
                let (ty, a) = self.operand(operand, None, target)?;
                if ty == ScalarType::Bool {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "negation",
                    });
                }
                self.width(ty, target)?;
                let known = match a {
                    Some(a) => Some(
                        st::negate_error(ty, a, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty })?,
                    ),
                    None => None,
                };
                (ty, ty, known, !ty.is_float())
            }
            Operation::Convert(operand, to) => {
                // Card `W48-QR-FLOATING-POINT`: a float literal converted to a
                // float type is read at that type, so it is rounded once.
                let context = matches!(operand, Operand::Float(_) if to.is_float()).then_some(to);
                let (from, a) = self.operand(operand, context, target)?;
                if from == ScalarType::Bool || to == ScalarType::Bool {
                    return Err(ValueRefusal::NoConversion { from, to });
                }
                self.width(from, target)?;
                self.width(to, target)?;
                let known = match a {
                    Some(a) => Some(
                        st::convert_error(from, to, a, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty: to })?,
                    ),
                    None => None,
                };
                let total = st::conversion_is_total(from, to, target).unwrap_or(false);
                (to, from, known, !total)
            }
        };
        let raises = known.is_none() && can_fault;
        if raises && !raises_permitted {
            return Err(ValueRefusal::NeedsPermission { ty: operand_ty });
        }
        Ok(Decision {
            ty,
            operand_ty,
            known,
            raises,
        })
    }

    /// Synthesize the type of a nested expression, or `None` when the
    /// expression is made of untyped numeric literals alone (matching
    /// `source.scalar-calls.v1`'s bidirectional `synth`).
    fn synth<V>(expr: &Expr<V>) -> Result<Option<ScalarType>, ValueRefusal> {
        match expr {
            Expr::Value { ty, .. } => Ok(Some(*ty)),
            Expr::Bool(_) => Ok(Some(ScalarType::Bool)),
            Expr::Integer(_) | Expr::Float(_) => Ok(None),
            Expr::Compare(..) => Ok(Some(ScalarType::Bool)),
            Expr::Convert(_, to) => Ok(Some(*to)),
            Expr::Negate(x) => {
                let ty = Self::synth(x)?;
                if ty == Some(ScalarType::Bool) {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "negation",
                    });
                }
                Ok(ty)
            }
            Expr::Binary(_, a, b) => {
                let lt = Self::synth(a)?;
                let rt = Self::synth(b)?;
                if lt == Some(ScalarType::Bool) || rt == Some(ScalarType::Bool) {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "arithmetic",
                    });
                }
                match (lt, rt) {
                    (Some(left), Some(right)) if left != right => {
                        Err(ValueRefusal::MixedTypes { left, right })
                    }
                    (Some(ty), _) | (_, Some(ty)) => Ok(Some(ty)),
                    (None, None) => Ok(None),
                }
            }
        }
    }

    /// Default type for an expression composed purely of untyped numeric
    /// literals: `f64` if any leaf is a float literal, `i32` otherwise.
    fn literal_default<V>(expr: &Expr<V>) -> ScalarType {
        fn has_float<V>(expr: &Expr<V>) -> bool {
            match expr {
                Expr::Float(_) => true,
                Expr::Negate(x) => has_float(x),
                Expr::Binary(_, a, b) => has_float(a) || has_float(b),
                _ => false,
            }
        }
        if has_float(expr) {
            ScalarType::F64
        } else {
            ScalarType::I32
        }
    }

    /// Check, fold, and flatten `expr` at expected type `want` into `steps`
    /// in left-to-right post-order.
    fn elab_expr<V: Copy>(
        &mut self,
        expr: &Expr<V>,
        want: ScalarType,
        raises_permitted: bool,
        target: Option<&RecordedTarget>,
        steps: &mut Vec<CheckedStep<V>>,
    ) -> Result<(StepOperand<V>, Option<i128>), ValueRefusal> {
        match expr {
            Expr::Value { id, ty, known } => {
                if *ty != want {
                    return Err(ValueRefusal::MixedTypes {
                        left: want,
                        right: *ty,
                    });
                }
                self.width(*ty, target)?;
                Ok((StepOperand::Value(*id), *known))
            }
            Expr::Integer(literal) => {
                let value = self.literal_at(*literal, want, target)?;
                Ok((StepOperand::Constant { ty: want, value }, Some(value)))
            }
            Expr::Bool(value) => {
                if want != ScalarType::Bool {
                    return Err(ValueRefusal::MixedTypes {
                        left: want,
                        right: ScalarType::Bool,
                    });
                }
                let encoded = i128::from(*value);
                Ok((
                    StepOperand::Constant {
                        ty: ScalarType::Bool,
                        value: encoded,
                    },
                    Some(encoded),
                ))
            }
            Expr::Float(literal) => {
                if !want.is_float() {
                    return Err(ValueRefusal::LiteralKind {
                        ty: want,
                        float: true,
                    });
                }
                let value = literal
                    .at(want)
                    .map_err(|error| ValueRefusal::FloatLiteral { ty: want, error })?;
                Ok((StepOperand::Constant { ty: want, value }, Some(value)))
            }
            Expr::Negate(x) => {
                if want == ScalarType::Bool {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "negation",
                    });
                }
                self.width(want, target)?;
                let (op_x, known_x) = self.elab_expr(x, want, raises_permitted, target, steps)?;
                let known = match known_x {
                    Some(a) => Some(
                        st::negate_error(want, a, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty: want })?,
                    ),
                    None => None,
                };
                let raises = known.is_none() && !want.is_float();
                if raises && !raises_permitted {
                    return Err(ValueRefusal::NeedsPermission { ty: want });
                }
                let idx = steps.len();
                steps.push(CheckedStep {
                    op: StepOp::Negate(op_x),
                    ty: want,
                    operand_ty: want,
                    known,
                    raises,
                });
                Ok((StepOperand::Temp(idx), known))
            }
            Expr::Binary(op, a, b) => {
                if want == ScalarType::Bool {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "arithmetic",
                    });
                }
                if want.is_float() && *op == Op::Rem {
                    return Err(ValueRefusal::NoFloatRemainder { ty: want });
                }
                self.width(want, target)?;
                let (op_a, known_a) = self.elab_expr(a, want, raises_permitted, target, steps)?;
                let (op_b, known_b) = self.elab_expr(b, want, raises_permitted, target, steps)?;
                let known = match (known_a, known_b) {
                    (Some(va), Some(vb)) => Some(
                        st::checked_error(*op, want, va, vb, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty: want })?,
                    ),
                    _ => None,
                };
                let raises = known.is_none() && !want.is_float();
                if raises && !raises_permitted {
                    return Err(ValueRefusal::NeedsPermission { ty: want });
                }
                let idx = steps.len();
                steps.push(CheckedStep {
                    op: StepOp::Binary(*op, op_a, op_b),
                    ty: want,
                    operand_ty: want,
                    known,
                    raises,
                });
                Ok((StepOperand::Temp(idx), known))
            }
            Expr::Compare(cmp, a, b) => {
                if want != ScalarType::Bool {
                    return Err(ValueRefusal::MixedTypes {
                        left: want,
                        right: ScalarType::Bool,
                    });
                }
                let lt = Self::synth(a)?;
                let rt = Self::synth(b)?;
                let ty = match (lt, rt) {
                    (Some(left), Some(right)) if left != right => {
                        return Err(ValueRefusal::MixedTypes { left, right });
                    }
                    (Some(ty), _) | (_, Some(ty)) => ty,
                    (None, None) => {
                        let left = Self::literal_default(a);
                        let right = Self::literal_default(b);
                        if left != right {
                            return Err(ValueRefusal::LiteralKind {
                                ty: left,
                                float: right.is_float(),
                            });
                        }
                        left
                    }
                };
                if ty == ScalarType::Bool && cmp.is_ordering() {
                    return Err(ValueRefusal::NotAnInteger {
                        operation: "ordering",
                    });
                }
                if ty.is_integer() {
                    self.range(ty, target)?;
                }
                if ty.is_float() {
                    let effect = FloatEffect::of(*cmp);
                    if !self.permitted.contains(effect) {
                        return Err(ValueRefusal::NeedsFloatEffect { effect, ty });
                    }
                    self.used.insert(effect);
                }
                let (op_a, known_a) = self.elab_expr(a, ty, raises_permitted, target, steps)?;
                let (op_b, known_b) = self.elab_expr(b, ty, raises_permitted, target, steps)?;
                let known = match (known_a, known_b) {
                    (Some(va), Some(vb)) => st::compare(*cmp, ty, va, vb).map(i128::from),
                    _ => None,
                };
                let idx = steps.len();
                steps.push(CheckedStep {
                    op: StepOp::Compare(*cmp, op_a, op_b),
                    ty: ScalarType::Bool,
                    operand_ty: ty,
                    known,
                    raises: false,
                });
                Ok((StepOperand::Temp(idx), known))
            }
            Expr::Convert(a, to) => {
                if want != *to {
                    return Err(ValueRefusal::MixedTypes {
                        left: want,
                        right: *to,
                    });
                }
                let from = Self::synth(a)?.unwrap_or_else(|| {
                    let default = Self::literal_default(a);
                    if to.is_float() && default.is_float() {
                        *to
                    } else {
                        default
                    }
                });
                if from == ScalarType::Bool || *to == ScalarType::Bool {
                    return Err(ValueRefusal::NoConversion { from, to: *to });
                }
                self.width(from, target)?;
                self.width(*to, target)?;
                let (op_a, known_a) = self.elab_expr(a, from, raises_permitted, target, steps)?;
                let known = match known_a {
                    Some(va) => Some(
                        st::convert_error(from, *to, va, target)
                            .map_err(|error| ValueRefusal::StaticFault { error, ty: *to })?,
                    ),
                    None => None,
                };
                let total = st::conversion_is_total(from, *to, target).unwrap_or(false);
                let raises = known.is_none() && !total;
                if raises && !raises_permitted {
                    return Err(ValueRefusal::NeedsPermission { ty: from });
                }
                let idx = steps.len();
                steps.push(CheckedStep {
                    op: StepOp::Convert(op_a, *to),
                    ty: *to,
                    operand_ty: from,
                    known,
                    raises,
                });
                Ok((StepOperand::Temp(idx), known))
            }
        }
    }

    /// Decide a nested value expression against the function's permission to
    /// raise `ArithmeticError`, folding known subexpressions and flattening
    /// every operation into checked temporary steps in left-to-right
    /// evaluation order (card `W48-QR-VALUE-STATEMENT-EXPRESSIONS`).
    pub fn decide_expr<V: Copy>(
        &mut self,
        expr: &Expr<V>,
        raises_permitted: bool,
        target: Option<&RecordedTarget>,
    ) -> Result<ExprDecision<V>, ValueRefusal> {
        let want = Self::synth(expr)?.unwrap_or_else(|| Self::literal_default(expr));
        let mut steps = Vec::new();
        let (operand, known) = self.elab_expr(expr, want, raises_permitted, target, &mut steps)?;
        if steps.is_empty() {
            steps.push(CheckedStep {
                op: StepOp::Copy(operand),
                ty: want,
                operand_ty: want,
                known,
                raises: false,
            });
        }
        let last = steps.last().expect("steps is non-empty");
        let raises = steps.iter().any(|step| step.raises);
        Ok(ExprDecision {
            ty: last.ty,
            operand_ty: last.operand_ty,
            known: last.known,
            raises,
            steps,
        })
    }
}

/// The `ArithmeticError` variants a raising statement's error edge carries:
/// the classification `checked_error`, `negate_error` and `convert_error`
/// apply — `DivisionByZero` or `Overflow` for `/` and `%`, `Overflow` for the
/// other arithmetic and negation, `OutOfRange` for a conversion; nothing for a
/// comparison. For an unsigned `/` or `%` the `Overflow` is unreachable and
/// kept anyway: a wider edge only adds checked alternatives. Stated in Lean as
/// `QCore.ScalarTasks.raisable` with `raised_variant_is_raisable`.
#[must_use]
pub fn raisable(operation: Operation) -> BTreeSet<ArithmeticError> {
    match operation {
        Operation::Binary(Op::Div | Op::Rem, ..) => {
            BTreeSet::from([ArithmeticError::DivisionByZero, ArithmeticError::Overflow])
        }
        Operation::Binary(..) | Operation::Negate(_) => BTreeSet::from([ArithmeticError::Overflow]),
        Operation::Convert(..) => BTreeSet::from([ArithmeticError::OutOfRange]),
        Operation::Compare(..) => BTreeSet::new(),
    }
}
