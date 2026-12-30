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

//! Card **K3-SELF-OR-LITERAL-ERRMSG-STORE** (gateway rule 10v amended): the
//! return `return (P = V), K;` read as the store `P = V;` then `return K;`.
//!
//! nanopb's `PB_RETURN_ERROR(stream, msg)` expands to `(stream->errmsg =
//! (stream)->errmsg ? (stream)->errmsg : (msg)), false`. The elaborator (rule
//! 10s) sequences a return's leading comma operands as pieces, but its event
//! graph refuses a pointer-valued store (card CG11's), so the whole return
//! kept the refusal even where the store alone is rule 10v's.
//!
//! C11 6.5.17p2: the left operand of a comma is evaluated as a void
//! expression, a sequence point follows, and the result is the right
//! operand's value. So with `K` an integer constant, which evaluates nothing,
//! the return is exactly the statement `P = V;` followed by `return K;`. The
//! reading here is consulted only from the elaborator's return hook, only
//! where its graph refused, and only for:
//!
//! * exactly two comma operands (through parentheses and the integral
//!   conversion C applies to the whole return value);
//! * a left operand that is a plain `=` into a place of pointer type;
//! * a right operand that is an integer constant (a literal, possibly
//!   negated, through parentheses and integral conversions);
//! * a function whose definition declares a scalar result, so the returned
//!   constant carries no custody and the exit escapes nothing;
//! * a store the statement lowering reads as a store (W45's sub-object store
//!   or rule 10v's `LegacyInstruction::PointerStore`), or else the typed
//!   statement reader reads from the store's own node as rule 10v's; its flow
//!   then decides it with every premise of rule 10v, and a failing premise
//!   makes the node the return's own refusal, so the return stays `Unknown`
//!   with its old reason.
//!
//! Every other return keeps the elaborator's refusal. The Lean model is
//! `QCore.PointerStoreSelfOrNeutral` (`commaReturn`).

use serde_json::Value;

use super::{LegacyInstruction, Parser, Statement, Token};
use crate::typed_c_ast::{children, kind};

/// Parentheses and the integral conversions C applies to a scalar value.
fn peel_integral(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(
                    node["castKind"].as_str()?,
                    "IntegralCast" | "IntegralToBoolean" | "NoOp"
                ) => {}
            _ => return Some(node),
        }
        node = children(node).first()?;
    }
}

/// An integer constant: a literal, possibly negated.
pub(super) fn integer_constant(node: &Value) -> bool {
    let Some(node) = peel_integral(node) else {
        return false;
    };
    match kind(node) {
        "IntegerLiteral" => true,
        "UnaryOperator" if node["opcode"].as_str() == Some("-") => children(node)
            .first()
            .and_then(peel_integral)
            .is_some_and(|inner| kind(inner) == "IntegerLiteral"),
        _ => false,
    }
}

/// The two operands of `(STORE), K` under the return value's integral
/// conversion, with the store a plain `=` into a pointer place.
pub(super) fn store_and_constant(value: &Value) -> Option<(&Value, &Value)> {
    let comma = peel_integral(value)?;
    if kind(comma) != "BinaryOperator" || comma["opcode"].as_str() != Some(",") {
        return None;
    }
    let [left, right] = children(comma) else {
        return None;
    };
    let store = crate::elaboration::strip_parens(left);
    let is_store = kind(store) == "BinaryOperator"
        && store["opcode"].as_str() == Some("=")
        && children(store)
            .first()
            .is_some_and(crate::pointer_store::is_pointer_place);
    (is_store && integer_constant(right)).then_some((store, right))
}

impl Parser<'_> {
    /// The lowering of `return (STORE), K;`: `store` is the store's node and
    /// `tokens` its own tokens (within `expression`), or `None` (the refusal
    /// stands; the probe state is then as it was).
    ///
    /// The store is lowered as the statement `STORE;` is: by the statement
    /// lowering when it reads it as a store (W45's sub-object store or rule
    /// 10v's), else by the typed statement reader over the store's own node
    /// (a return's operand is no statement candidate of the index), admitted
    /// only as rule 10v's store. That store's fallback, the node a failing
    /// flow premise makes it, is the return's own refusal.
    pub(super) fn store_comma_return(
        &mut self,
        index: &crate::typed_access_path::StatementIndex,
        store: &Value,
        tokens: &[Token],
        expression: &[Token],
        line: usize,
    ) -> Option<Vec<Statement>> {
        if !self.return_facts.scalar_result {
            return None;
        }
        let saved = self.probe_state();
        let lowered = match self
            .expression_statement(tokens, line, None)
            .take_instruction()
        {
            Some((
                instruction @ (LegacyInstruction::PointerStore { .. }
                | LegacyInstruction::SubObjectStore { .. }),
                _,
            )) => Some(instruction),
            _ => None,
        };
        let lowered = match lowered {
            Some(instruction) => instruction,
            None => {
                self.restore_probe_state(&saved);
                let Some(instruction) = self.typed_comma_store(index, store, tokens, expression)
                else {
                    self.restore_probe_state(&saved);
                    return None;
                };
                instruction
            }
        };
        Some(vec![
            Statement::Instruction(lowered, line),
            Statement::Return {
                line,
                writes: self.expression_writes(expression),
                expression_supported: true,
                returned_place: None,
                returned_evaluation: None,
                returned_evaluation_escapes: false,
                returns_null_constant: false,
            },
        ])
    }

    /// Rule 10v's reading of the store's own node, with the return's refusal
    /// as its fallback.
    fn typed_comma_store(
        &self,
        index: &crate::typed_access_path::StatementIndex,
        store: &Value,
        tokens: &[Token],
        expression: &[Token],
    ) -> Option<LegacyInstruction> {
        let line = tokens.first()?.line;
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let decisions = crate::consultation_decisions::Decisions::new();
        let plan = index.statement_of_node(
            store,
            |name| self.joined_never_bound(name),
            Some(&decisions),
        );
        decisions.record_classifications(&self.typed_path_function, line, &texts);
        let plan = plan.filter(|plan| plan.pointer_store.is_some())?;
        let fallback = LegacyInstruction::Unknown {
            description: RETURN_REFUSAL.to_owned(),
            writes: self.expression_writes(expression),
        };
        let instruction = self.typed_plan_instruction(tokens, plan, &fallback)?;
        matches!(instruction, LegacyInstruction::PointerStore { .. }).then_some(instruction)
    }
}

/// The return's refusal (`Statement::Return`'s, byte for byte).
const RETURN_REFUSAL: &str = "unmodeled call, aggregate or indirect access in return expression";

#[cfg(test)]
#[path = "../tests/unit/legacy_store_comma_return.rs"]
mod tests;
