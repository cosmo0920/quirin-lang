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

//! Card **OUT-SLOT-REWRITE-AFTER-OWN-TEST** (gateway rule 74l, amended in
//! place): a slot the body wrote, then tested together with a scalar, then
//! re-stored.
//!
//! # Why
//!
//! `rd_kafka_assignment` and `rd_kafka_subscription` store the moved member
//! into `*partitions`, then `if (!*partitions && !err) *partitions =
//! rd_kafka_topic_partition_list_new(0); return err;`. Rule 85's validation
//! builds read a null test of the validated slot as a branch on the slot's
//! binding ([`Parser::slot_null_condition`]), but only when that test is the
//! whole controlling expression. `!*out && !err` is a call-free, supported
//! condition, so it lowered to one neutral branch: the re-store's arm did not
//! know the slot null and read the first object as overwritten. And the flow
//! joins the edges' states where they meet: at the one `return err;` the
//! re-store's fresh object met the first object (two sites, `Ambiguous`) or
//! null (a possibly-null site), which W4's reader refuses.
//!
//! # What this reads
//!
//! Only while rule 85 validates exactly this body's slot (`with_slot`), and
//! only in an `if`:
//!
//! 1. **The connective.** A call-free controlling expression with a
//!    top-level `&&` or `||` one of whose operands is that slot's null test
//!    is lowered by rule 5h's condition CFG ([`Parser::condition_plan`]),
//!    whose leaves each decide through the routes a whole condition does: the
//!    slot test leaf is the branch on the slot's binding, every other leaf
//!    keeps its own reading (a scalar test is `NoOp`). `A && B` evaluates `B`
//!    only on `A`'s true edge, so the re-store's arm knows the slot null.
//! 2. **The tail** ([`split_tail`]). An `if` read here (or a whole slot
//!    test) with no `else`, directly followed by the body's final statement,
//!    a `return`, takes a copy of that `return` on each edge: `if (C) S;
//!    return E;` is `if (C) { S; return E; } else return E;` in C. A
//!    two-operand `&&` whose other operand is a supported call-free condition
//!    is nested first (`if (A) { if (B) { S; return E; } else return E; }
//!    else return E;`), so no two edges meet before an exit.
//!
//! Nothing else changes. The two runs of rule 85 decide what is published: a
//! body whose every path ends with exactly one owned object or null in the
//! slot reads W4's `Out { nullable }` on the null entry; the first store
//! overwrote the caller's object, so the owned entry fails and mode (b) is
//! published. A body that overwrites a live owned object on some path (the
//! re-store when the slot is non-null, a test of another slot, no slot test)
//! fails the fully-`Safe` check, and a borrowed or released first value
//! reads no mode: nothing is published. The callee's own row keeps rule 74l
//! (2)'s refusal, since the reported run reads conditions as before
//! (`QCore.OutSlotRewriteAfterOwnTest`).

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::condition_desugar::{ConditionPlan, Position};
use super::{ExpressionRole, Parser, PointerNullCondition, RefusedWrites, Statement, Token};

/// How an `if` this rule read takes the final `return` on its edges.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
enum Tail {
    /// The whole condition is the slot test (rule 85's own reading).
    Whole,
    /// `A && B` with one operand the slot test and the other a supported,
    /// call-free condition: nested, the slot test first or second.
    Nested {
        slot_first: bool,
        slot: PointerNullCondition,
        slot_writes: RefusedWrites,
        other_writes: RefusedWrites,
    },
}

thread_local! {
    /// `(function, line)` of every `if` this rule read, taken once by
    /// [`split_tail`] after the body's statements are parsed.
    static READ: RefCell<BTreeMap<(String, usize), Tail>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// Card UNIT-CFG-BUILD-REUSE: whether no `if` waits for [`split_tail`]. A
/// parse that fails leaves its entries here, where a later build of the same
/// function reads them, so a build that starts or ends with one is not kept.
pub(super) fn idle() -> bool {
    READ.with(|read| read.borrow().is_empty())
}

/// After `function`'s body is parsed: give a copy of the final `return` to
/// each edge of an `if` this rule read, with no `else` and no cell test, that
/// directly precedes it. Every other body, and every other build, is
/// untouched.
pub(super) fn split_tail(function: &str, statements: &mut Vec<Statement>) {
    let read = READ.with(|read| {
        let mut read = read.borrow_mut();
        let mine = read
            .iter()
            .filter(|((name, _), _)| name == function)
            .map(|((_, line), tail)| (*line, tail.clone()))
            .collect::<BTreeMap<_, _>>();
        read.retain(|(name, _), _| name != function);
        mine
    });
    if read.is_empty() {
        return;
    }
    let [.., before, last] = statements.as_mut_slice() else {
        return;
    };
    let Statement::Return { .. } = last.unlocated() else {
        return;
    };
    let Statement::If {
        line,
        cell_test: None,
        then_body,
        else_body,
        ..
    } = before.unlocated_mut()
    else {
        return;
    };
    let Some(tail) = read.get(line).cloned() else {
        return;
    };
    if !else_body.is_empty() {
        return;
    }
    let line = *line;
    let returned = last.clone();
    let mut taken = std::mem::take(then_body);
    taken.push(returned.clone());
    let (slot_first, slot, slot_writes, other_writes) = match tail {
        Tail::Whole => {
            *then_body = taken;
            else_body.push(returned);
            statements.pop();
            return;
        }
        Tail::Nested {
            slot_first,
            slot,
            slot_writes,
            other_writes,
        } => (slot_first, slot, slot_writes, other_writes),
    };
    let branch = |null_condition: Option<PointerNullCondition>,
                  writes: RefusedWrites,
                  then_body: Vec<Statement>,
                  else_body: Vec<Statement>| Statement::If {
        line,
        condition_supported: null_condition.is_none(),
        condition_call: None,
        condition_access: None,
        writes,
        null_condition,
        distinct_condition: None,
        element_condition: None,
        condition_plan: None,
        cell_test: None,
        correlation: None,
        then_body,
        else_body,
    };
    let (outer, inner) = if slot_first {
        ((Some(slot), slot_writes), (None, other_writes))
    } else {
        ((None, other_writes), (Some(slot), slot_writes))
    };
    let inner = branch(inner.0, inner.1, taken, vec![returned.clone()]);
    let replacement = branch(outer.0, outer.1, vec![inner], vec![returned]);
    statements.pop();
    if let Some(last) = statements.last_mut() {
        *last = replacement;
    }
}

impl Parser<'_> {
    /// The condition CFG of a connective one of whose top-level operands is
    /// the validated slot's null test, or `None` (every other build, every
    /// other condition, and any condition the plan refuses). Records the
    /// `if` for [`split_tail`] where its shape allows.
    pub(super) fn slot_connective_plan(
        &mut self,
        line: usize,
        condition: &[Token],
        position: Position,
    ) -> Option<Box<ConditionPlan>> {
        if position != Position::Branch
            || super::condition_acquisition_route::holds_real_call(condition)
            || super::contains_braces(condition)
        {
            return None;
        }
        if self.slot_null_condition(condition).is_some() {
            // Rule 85's own whole-condition branch; only the tail is added.
            self.record_tail(line, Tail::Whole);
            return None;
        }
        let (operands, all_and) = top_level_operands(condition)?;
        let tests = operands
            .iter()
            .map(|operand| self.slot_null_condition(operand))
            .collect::<Vec<_>>();
        if tests.iter().all(Option::is_none) {
            return None;
        }
        let plan = self.condition_plan(condition, position).ok()?;
        if let ([first, second], [first_test, second_test]) =
            (operands.as_slice(), tests.as_slice())
            && all_and
        {
            let nested = match (first_test, second_test) {
                (Some(slot), None) => Some((true, slot.clone(), *first, *second)),
                (None, Some(slot)) => Some((false, slot.clone(), *second, *first)),
                _ => None,
            };
            if let Some((slot_first, slot, slot_tokens, other)) = nested
                && self.supported_expression(other, ExpressionRole::Decides)
            {
                let tail = Tail::Nested {
                    slot_first,
                    slot,
                    slot_writes: self.expression_writes(slot_tokens),
                    other_writes: self.expression_writes(other),
                };
                self.record_tail(line, tail);
            }
        }
        Some(Box::new(plan))
    }

    fn record_tail(&self, line: usize, tail: Tail) {
        READ.with(|read| {
            read.borrow_mut()
                .insert((self.typed_path_function.clone(), line), tail)
        });
    }
}

/// The operands of a top-level `&&` / `||` chain (outer parentheses
/// stripped), and whether every connective is `&&`; `None` when the
/// expression has no top-level connective or holds a top-level `?:` or `,`.
fn top_level_operands(condition: &[Token]) -> Option<(Vec<&[Token]>, bool)> {
    let mut tokens = condition;
    while let [first, inner @ .., last] = tokens
        && first.text == "("
        && last.text == ")"
        && closes_at_end(tokens)
    {
        tokens = inner;
    }
    let mut operands = Vec::new();
    let mut all_and = true;
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut index = 0usize;
    while index < tokens.len() {
        let text = tokens[index].text.as_str();
        match text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            _ if depth > 0 => {}
            "?" | "," => return None,
            "&&" | "||" => {
                all_and &= text == "&&";
                operands.push(&tokens[start..index]);
                start = index + 1;
            }
            "&" | "|"
                if tokens.get(index + 1).map(|t| t.text.as_str()) == Some(text)
                    && index + 1 < tokens.len() =>
            {
                all_and &= text == "&";
                operands.push(&tokens[start..index]);
                index += 1;
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    if operands.is_empty() || depth != 0 {
        return None;
    }
    operands.push(&tokens[start..]);
    operands
        .iter()
        .all(|operand| !operand.is_empty())
        .then_some((operands, all_and))
}

/// Whether the `(` at `tokens[0]` closes at the last token.
fn closes_at_end(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                let Some(next) = depth.checked_sub(1) else {
                    return false;
                };
                depth = next;
                if depth == 0 {
                    return index + 1 == tokens.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// The vectors shared with `proof/QCore/OutSlotRewriteAfterOwnTest.lean`
/// (`rewriteVectors`), one per `REWRITE_FILLS` fixture of
/// `tests/op_constructor_declarations.rs`, in that order: the fixture, the
/// distinct exits of rule 85's null run (spelled as `OUT_MODE_VECTORS`
/// spells them), whether a path overwrites a live owned object (the run is
/// then not fully `Safe`), and the mode published (`"null-only-out"`,
/// `"null-only-out-nullable"`, or `None`). The owned run never holds the
/// caller's object: the first store overwrote it.
#[cfg(test)]
pub(crate) const REWRITE_VECTORS: &[(&str, &[&str], bool, Option<&str>)] = &[
    (
        "nullable-slot-and-scalar",
        &["site-live", "null"],
        false,
        Some("null-only-out-nullable"),
    ),
    (
        "nullable-slot-only",
        &["site-live"],
        false,
        Some("null-only-out"),
    ),
    (
        "nonnull-slot-and-scalar",
        &["site-live"],
        false,
        Some("null-only-out"),
    ),
    (
        "nullable-nonnull-and-scalar",
        &["null", "site-live"],
        true,
        None,
    ),
    (
        "nullable-other-and-scalar",
        &["site-live", "null"],
        true,
        None,
    ),
    ("nonnull-scalar-only", &["site-live"], true, None),
    (
        "borrowed-slot-and-scalar",
        &["site-live", "ambiguous"],
        false,
        None,
    ),
    (
        "released-slot-and-scalar",
        &["site-live", "site-released"],
        false,
        None,
    ),
];

#[cfg(test)]
#[path = "../tests/unit/out_slot_rewrite.rs"]
mod tests;
