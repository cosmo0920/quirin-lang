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

//! Card **CG10-INDIRECT-ACCESS-SOLE-RESIDUALS** round 5 (gateway rule 78a):
//! the integer an operator over two object pointers yields is a scalar whose
//! operands are read as pointer loads.
//!
//! `size_t n = (size_t)(h->end - h->start);`, `flag = (f->map != NULL);` and
//! `f(r->start, r->end - r->start)` kept the gate's refusal at a statement
//! and at a call actual, while `return r->end - r->start;` and
//! `if (r->end != r->start)` were read: the typed access-path reader's
//! [`Reader::expression`] admitted a binary operator over two scalars only.
//!
//! C11 6.5.6p9 makes `P - Q` the `ptrdiff_t` distance of two pointers into
//! one array object, and 6.5.8p6, 6.5.9p3 and 6.5.3.3p5 make `P < Q`,
//! `P == Q` and `!P` an `int` that is 0 or 1. None yields a pointer. A
//! truth value names no object. A difference is the same integer wherever the
//! one array lies, and adding it to `Q` gives a pointer into `Q`'s own
//! object, which the program could already name; so no identity leaves
//! through it. What the expression *does* do is read each operand from
//! memory, and every read carries exactly the per-hop obligations the pointer
//! load `p = h->end;` carries ([`Reader::path`]): a load through a released,
//! rebound or unproved root is decided, or refused, as it is there.
//!
//! An operand ([`Operand`]) is a pointer-valued member, subscript or
//! indirection path (`Load`), that pointer moved by an integer (`Q ± E`: the
//! same object), or the null pointer constant (`Null`). Object-pointer
//! conversions keep the pointer's object and are read through. Refused, so
//! the position keeps its older refusal: a difference with a null constant
//! (`P - (char *)0` is an address made an integer, rule 12h's
//! `pointer-to-integer`), a pointer variable (no load states its custody, and
//! its value may be a released pointer's, C11 6.2.4p2), a call, an address, a
//! decayed array, a conditional, an integer made a pointer, and a function,
//! `union`, `volatile` or `_Atomic` pointer.
//!
//! The Lean model is `QCore.PointerPairScalar`, bound to
//! `tests/vectors/pointer_pair_scalar.vectors.json`.

use serde_json::Value;

use crate::typed_access_path::{Reader, is_pointer_type, qual};
use crate::typed_c_ast::{children, kind};

/// The operator's class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operator {
    /// `P - Q`.
    Difference,
    /// `==`, `!=`, `<`, `>`, `<=`, `>=`, and `!P` read as `P == 0`.
    Comparison,
}

/// One operand's class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operand {
    /// A pointer read from a member, element or `*` place.
    Load,
    /// The null pointer constant.
    Null,
    /// Anything else, a pointer variable included.
    Other,
}

/// Rule 78a's decision, `QCore.PointerPairScalar.admitted`.
pub(crate) fn admitted(operator: Operator, left: Operand, right: Operand) -> bool {
    match (operator, left, right) {
        (_, Operand::Load, Operand::Load) => true,
        (Operator::Comparison, Operand::Load, Operand::Null)
        | (Operator::Comparison, Operand::Null, Operand::Load) => true,
        _ => false,
    }
}

/// The pointer under parentheses and conversions between object pointers,
/// which keep the object it points into (C11 6.3.2.3p1, p7). A conversion
/// from an integer, a decay, and an `_Atomic`, `volatile`, `union` or
/// function pointer end the walk.
fn uncast(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr" => match node["castKind"].as_str()? {
                "LValueToRValue" => {}
                "NoOp" | "BitCast" if qual(node).is_some_and(is_pointer_type) => {}
                _ => return Some(node),
            },
            _ => return Some(node),
        }
        node = children(node).first()?;
    }
}

/// The null pointer constant, under any conversions.
fn is_null(mut node: &Value) -> bool {
    let mut converted = false;
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr" => match node["castKind"].as_str() {
                Some("NullToPointer") => converted = true,
                Some("NoOp" | "BitCast") => {}
                _ => return false,
            },
            "IntegerLiteral" => return converted && node["value"].as_str() == Some("0"),
            "GNUNullExpr" => return converted,
            _ => return false,
        }
        let Some(inner) = children(node).first() else {
            return false;
        };
        node = inner;
    }
}

/// Read one operand: its class, with a `Load`'s obligations (and an offset's
/// integer) added to `reader`'s plan. `None` where a path the class names is
/// refused.
fn operand(reader: &mut Reader<'_>, node: &Value) -> Option<Operand> {
    if is_null(node) {
        return Some(Operand::Null);
    }
    let bare = uncast(node)?;
    if !crate::typed_const_pointer_value::pointer_value(bare) {
        return Some(Operand::Other);
    }
    // `Q ± E` points into `Q`'s object (C11 6.5.6p8).
    if let Some((pointer, offset)) = crate::pointer_offset_place::offset_operands(bare) {
        reader.expression(offset)?;
        return operand(reader, pointer).map(|class| match class {
            Operand::Null => Operand::Other,
            class => class,
        });
    }
    match kind(bare) {
        "MemberExpr" | "ArraySubscriptExpr" => {
            reader.path(bare, false, true)?;
            Some(Operand::Load)
        }
        "UnaryOperator" if bare["opcode"].as_str() == Some("*") => {
            reader.path(bare, false, true)?;
            Some(Operand::Load)
        }
        _ => Some(Operand::Other),
    }
}

/// The reader hook, asked before [`Reader::expression`]'s scalar arms:
/// `None` when `node` is no operator over object pointers (the older arms
/// decide), else whether the rule reads it, its operands' obligations added
/// to the plan.
pub(crate) fn read(reader: &mut Reader<'_>, node: &Value) -> Option<Option<()>> {
    let parts = children(node);
    let (operator, left, right) = match (kind(node), node["opcode"].as_str()?, parts) {
        ("BinaryOperator", "-", [left, right]) => (Operator::Difference, left, Some(right)),
        ("BinaryOperator", "==" | "!=" | "<" | ">" | "<=" | ">=", [left, right]) => {
            (Operator::Comparison, left, Some(right))
        }
        ("UnaryOperator", "!", [only]) => (Operator::Comparison, only, None),
        _ => return None,
    };
    let pointer = |node: &Value| qual(node).is_some_and(|text| text.trim_end().ends_with('*'));
    if !pointer(left) || right.is_some_and(|right| !pointer(right)) || !reader.scalar(node) {
        return None;
    }
    let mut both = || {
        let left = operand(reader, left)?;
        let right = match right {
            Some(right) => operand(reader, right)?,
            None => Operand::Null,
        };
        admitted(operator, left, right).then_some(())
    };
    Some(both())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::{CCompilerDialect, tokenize};
    use crate::typed_access_path::{StatementIndex, StatementPlan, enter_source};

    /// `tests/vectors/pointer_pair_scalar.vectors.json`, bound to
    /// `QCore.Vectors.PointerPairScalarVectors`.
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/pointer_pair_scalar.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "admitted",
            |row| {
                let operand = |field: &str| match row.str(field) {
                    "load" => Operand::Load,
                    "null" => Operand::Null,
                    "other" => Operand::Other,
                    other => panic!("unknown Operand `{other}`"),
                };
                let operator = match row.str("operator") {
                    "difference" => Operator::Difference,
                    "comparison" => Operator::Comparison,
                    other => panic!("unknown Operator `{other}`"),
                };
                admitted(operator, operand("left"), operand("right"))
            },
            |row| row.expected_bool(),
        );
        assert_eq!(rows.len(), 18);
        harness.finish();
    }

    fn plan(statement: &str) -> Option<StatementPlan> {
        let source = format!(
            "union V {{ char *p; long n; }}; struct R {{ char *start; char *end; long n; \
             struct R *next; char buf[8]; char *volatile v; void (*cb)(void); union V u; }}; \
             char *g(void); void f(struct R *r, char *q, struct R *s) {{ long d; {statement}; }}"
        );
        let _scope = enter_source(&source, CCompilerDialect::C11, None);
        let index = StatementIndex::read("f").expect("typed function");
        let wanted = tokenize(statement);
        let texts = wanted
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        index.statement(&texts, 1, |_| true)
    }

    #[test]
    fn a_pair_reads_each_operand_with_the_loads_obligations() {
        for (statement, roots) in [
            ("d = r->end - r->start", vec!["r", "r"]),
            ("d = (long)(r->end - r->next->start)", vec!["r", "r"]),
            ("d = r->end != 0", vec!["r"]),
            ("d = ((void *)0) == r->end", vec!["r"]),
            ("d = !r->end", vec!["r"]),
            ("d = r->end >= s->start", vec!["r", "s"]),
            ("d = (r->start + r->n) - r->end", vec!["r", "r", "r"]),
            ("d = (void *)r->end == (void *)r->next", vec!["r", "r"]),
            ("r->n = r->end - r->start", vec!["r", "r", "r"]),
        ] {
            let plan = plan(statement).unwrap_or_else(|| panic!("{statement}"));
            let read = plan
                .chains
                .iter()
                .map(|chain| chain.root.as_str())
                .collect::<Vec<_>>();
            assert_eq!(read, roots, "{statement}");
            assert!(!plan.borrowed_destination, "{statement}");
        }
    }

    #[test]
    fn every_other_operand_keeps_the_refusal() {
        for statement in [
            "d = r->end - (char *)0",
            "d = r->end - g()",
            "d = r->end - r->buf",
            "d = r->end == &r->buf[1]",
            "d = r->end == (char *)r->n",
            "d = r->end == (r->n ? q : 0)",
            "d = r->v == 0",
            "d = r->cb == 0",
            "d = (long)r->end",
            // A pointer variable: no load states its custody.
            "d = r->end - q",
            "d = q == r->end",
            "d = q - q",
            "d = (q + 1) != r->end",
        ] {
            assert!(plan(statement).is_none(), "{statement}");
        }
    }
}
