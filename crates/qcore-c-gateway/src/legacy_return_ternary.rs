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

//! Card **R134-2** (gateway rule 114): direct, fail-closed CFG desugaring of
//! top-level `return C ? E1 : E2;` into `if (C) { return E1; } else { return E2; }`.
//!
//! # Soundness and boundary
//!
//! In C11 §6.5.15p4, `C ? E1 : E2` evaluates `C` once, inserts a sequence
//! point, and evaluates only `E1` (when `C != 0`) or only `E2` (when
//! `C == 0`). Returning its value therefore evaluates `C` and then executes
//! either `return E1;` or `return E2;` on the corresponding refined branch,
//! identical to `if (C) { return E1; } else { return E2; }`.
//!
//! This route admits a top-level `return C ? E1 : E2;` **only** when:
//! 1. `C` is side-effect-free (no calls, assignments, increments/decrements,
//!    commas, braces, nested `?`, or tracked descriptor names) and admitted by
//!    the `if` statement's branch routes, carrying `C`'s exact branch
//!    refinements (`null_condition`, `distinct_condition`, `element_condition`,
//!    `condition_plan`, etc.) into each arm;
//! 2. both `E1` and `E2` are non-empty (excluding GNU `X ?: B`) and each arm
//!    lowers to an admitted return statement (no generic return refusal and no
//!    `Unknown` instruction), recursively up to [`MAX_NESTING_DEPTH`];
//! 3. there are no side effects or operators outside the top-level `C ? E1 : E2`.
//!
//! Anything outside these premises restores the full [`ParserProbeState`] and
//! returns `None`, leaving the expression to the existing return routes and
//! fallbacks (including rule 10z for embedded or call-bearing connectives)
//! byte for byte.
//!
//! # Lean parity
//!
//! Modeled and proved in `proof/QCore/ReturnTernary.lean` (audited by
//! `proof/AuditReturnTernary.lean`).

use super::condition_desugar::Position;
use super::{
    LegacyInstruction, Parser, Statement, Token, contains_braces, contains_call, is_identifier,
};
use crate::neutral_position::ExpressionRole;

/// Maximum nested top-level ternary depth (e.g. `c1 ? e1 : c2 ? e2 : e3`),
/// bounding the generated branch tree.
const MAX_NESTING_DEPTH: usize = 4;

/// Strip matching outer parentheses that enclose the entire token slice.
fn strip_outer_parens(mut tokens: &[Token]) -> &[Token] {
    while tokens.first().map(|t| t.text.as_str()) == Some("(")
        && tokens.last().map(|t| t.text.as_str()) == Some(")")
    {
        let mut depth = 0usize;
        let mut closes_at_end = false;
        for (index, token) in tokens.iter().enumerate() {
            match token.text.as_str() {
                "(" => depth += 1,
                ")" => {
                    depth = match depth.checked_sub(1) {
                        Some(next) => next,
                        None => return tokens,
                    };
                    if depth == 0 {
                        closes_at_end = index + 1 == tokens.len();
                        break;
                    }
                }
                _ => {}
            }
        }
        if closes_at_end {
            tokens = &tokens[1..tokens.len() - 1];
        } else {
            break;
        }
    }
    tokens
}

/// Whether `tokens[index]` is a C assignment operator (`=`, `+=`, `<<=`, ...),
/// excluding `==`, `!=`, `<=`, `>=`.
fn is_assignment_token(tokens: &[Token], index: usize) -> bool {
    if tokens[index].text != "=" {
        return false;
    }
    if tokens.get(index + 1).is_some_and(|t| t.text == "=") {
        return false;
    }
    let prev = index.checked_sub(1).map(|i| tokens[i].text.as_str());
    match prev {
        Some("=" | "!") => false,
        Some("<" | ">") => {
            // `<<=` and `>>=` are compound assignments; `<=` and `>=` are relational.
            index.checked_sub(2).map(|i| tokens[i].text.as_str()) == prev
        }
        _ => true,
    }
}

/// Split a top-level `C ? E1 : E2` into `(C, E1, E2)`.
///
/// Returns `None` if `?` is not the top-level operator (e.g. top-level `,` or
/// assignment before `?`, unbalanced delimiters, or GNU omitted-middle `X ?: B`).
pub(super) fn split_top_level_ternary(tokens: &[Token]) -> Option<(&[Token], &[Token], &[Token])> {
    let tokens = strip_outer_parens(tokens);
    if tokens.len() < 5 {
        return None;
    }

    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut q_index = None;

    for (index, token) in tokens.iter().enumerate() {
        match token.text.as_str() {
            "(" => paren += 1,
            ")" => paren = paren.checked_sub(1)?,
            "[" => bracket += 1,
            "]" => bracket = bracket.checked_sub(1)?,
            "{" => brace += 1,
            "}" => brace = brace.checked_sub(1)?,
            "," if paren == 0 && bracket == 0 && brace == 0 => return None,
            "=" if paren == 0
                && bracket == 0
                && brace == 0
                && q_index.is_none()
                && is_assignment_token(tokens, index) =>
            {
                return None;
            }
            "?" if paren == 0 && bracket == 0 && brace == 0 && q_index.is_none() => {
                q_index = Some(index);
            }
            _ => {}
        }
    }
    if paren != 0 || bracket != 0 || brace != 0 {
        return None;
    }
    let q_index = q_index?;

    let mut ternary_depth = 0usize;
    let mut colon_index = None;
    for (index, token) in tokens.iter().enumerate().skip(q_index + 1) {
        match token.text.as_str() {
            "(" => paren += 1,
            ")" => paren = paren.checked_sub(1)?,
            "[" => bracket += 1,
            "]" => bracket = bracket.checked_sub(1)?,
            "{" => brace += 1,
            "}" => brace = brace.checked_sub(1)?,
            "?" if paren == 0 && bracket == 0 && brace == 0 => {
                ternary_depth += 1;
            }
            ":" if paren == 0 && bracket == 0 && brace == 0 => {
                if ternary_depth == 0 {
                    colon_index = Some(index);
                    break;
                }
                ternary_depth -= 1;
            }
            _ => {}
        }
    }
    let colon_index = colon_index?;

    let cond = &tokens[..q_index];
    let then_expr = &tokens[q_index + 1..colon_index];
    let else_expr = &tokens[colon_index + 1..];
    if cond.is_empty() || then_expr.is_empty() || else_expr.is_empty() {
        return None;
    }
    Some((cond, then_expr, else_expr))
}

/// Whether `cond` is syntactically free of side effects outside the arms.
fn condition_is_pure(cond: &[Token]) -> bool {
    if cond.is_empty() || contains_braces(cond) || contains_call(cond) {
        return false;
    }
    if cond.windows(2).any(|pair| {
        matches!(
            (pair[0].text.as_str(), pair[1].text.as_str()),
            ("+", "+") | ("-", "-")
        )
    }) {
        return false;
    }
    for (index, token) in cond.iter().enumerate() {
        if matches!(token.text.as_str(), "," | "?") || is_assignment_token(cond, index) {
            return false;
        }
    }
    true
}

/// Whether a lowered statement contains any `Unknown` refusal node.
fn statement_refuses(statement: &Statement) -> bool {
    match statement {
        Statement::Instruction(LegacyInstruction::Unknown { .. }, _) => true,
        Statement::Return {
            expression_supported,
            returned_evaluation,
            ..
        } => {
            if let Some(evaluation) = returned_evaluation {
                matches!(**evaluation, LegacyInstruction::Unknown { .. })
            } else {
                !*expression_supported
            }
        }
        Statement::Block(statements) => statements.iter().any(statement_refuses),
        Statement::If {
            then_body,
            else_body,
            ..
        } => then_body.iter().any(statement_refuses) || else_body.iter().any(statement_refuses),
        _ => false,
    }
}

impl Parser<'_> {
    /// Hook (rule 114): desugar a top-level `return C ? E1 : E2;` into
    /// `Statement::If { ... then_body: [return E1], else_body: [return E2] }`.
    ///
    /// Restores full probe state and returns `None` if any premise fails.
    pub(super) fn return_ternary_desugar(
        &mut self,
        expression: &[Token],
        line: usize,
    ) -> Option<Statement> {
        self.return_ternary_desugar_at(expression, line, 0)
    }

    fn return_ternary_desugar_at(
        &mut self,
        expression: &[Token],
        line: usize,
        depth: usize,
    ) -> Option<Statement> {
        if depth >= MAX_NESTING_DEPTH {
            return None;
        }
        let (cond, then_expr, else_expr) = split_top_level_ternary(expression)?;
        if !condition_is_pure(cond)
            || cond.iter().any(|token| {
                is_identifier(&token.text) && self.descriptor_names.contains(&token.text)
            })
        {
            return None;
        }

        let saved = self.probe_state();

        let condition_supported = self.supported_expression(cond, ExpressionRole::Decides);
        let condition_access = (!condition_supported)
            .then(|| self.condition_access(cond))
            .flatten();
        let null_condition = self.null_condition(cond);
        let element_condition =
            (!condition_supported && condition_access.is_none() && null_condition.is_none())
                .then(|| self.element_condition(cond))
                .flatten();
        if element_condition.is_some() {
            self.element_lowerings += 1;
        }
        let distinct_condition = self.distinct_condition(cond);
        let condition_plan = self.planned_condition(
            line,
            cond,
            Position::Branch,
            !condition_supported
                && condition_access.is_none()
                && element_condition.is_none()
                && null_condition.is_none()
                && distinct_condition.is_none(),
        );
        let decided = condition_supported
            || condition_access.is_some()
            || element_condition.is_some()
            || null_condition.is_some()
            || distinct_condition.is_some()
            || condition_plan.is_some();
        if !decided {
            self.restore_probe_state(&saved);
            return None;
        }

        let Some(then_stmt) = self.lower_ternary_return_arm(then_expr, line, depth + 1) else {
            self.restore_probe_state(&saved);
            return None;
        };
        let Some(else_stmt) = self.lower_ternary_return_arm(else_expr, line, depth + 1) else {
            self.restore_probe_state(&saved);
            return None;
        };

        Some(Statement::If {
            line,
            writes: self.expression_writes(cond),
            condition_supported,
            condition_call: None,
            condition_access,
            null_condition,
            distinct_condition,
            element_condition,
            condition_plan,
            cell_test: None,
            correlation: None,
            then_body: vec![then_stmt],
            else_body: vec![else_stmt],
        })
    }

    fn lower_ternary_return_arm(
        &mut self,
        arm: &[Token],
        line: usize,
        depth: usize,
    ) -> Option<Statement> {
        if let Some(nested) = self.return_ternary_desugar_at(arm, line, depth) {
            return Some(nested);
        }
        if let Some(tested) = self.pointer_test_return(arm, line) {
            return (!statement_refuses(&tested)).then_some(tested);
        }
        let statement = self.return_statement(arm.to_vec(), line);
        (!super::return_refused(&statement) && !statement_refuses(&statement)).then_some(statement)
    }
}
