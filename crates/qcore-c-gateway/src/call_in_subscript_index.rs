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

//! Card **K7-CALL-IN-SUBSCRIPT-INDEX**: Clang AST reading and admission
//! decision for a single scalar-result call inside a subscript index in a
//! scalar `return` (`return hdr->counts[f(hdr, b, s)];`).
//!
//! The gateway lowering half lives in `legacy_call_in_subscript_index.rs`.
//! The Lean model is `QCore.CallInSubscriptIndex`.

use serde_json::Value;

use crate::residual_access_reading::direct_callee;
use crate::typed_access_path::{StatementIndex, StatementPlan};
use crate::typed_c_ast::{children, kind};

/// The admission decision (`QCore.CallInSubscriptIndex.Decision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Admit,
    Decline,
}

impl Decision {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Admit => "admit",
            Self::Decline => "decline",
        }
    }
}

/// `QCore.CallInSubscriptIndex.decide`: admits only when every premise holds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn decide(
    scalar_return: bool,
    single_direct_subscript_call: bool,
    scalar_call: bool,
    read_admitted: bool,
    return_none: bool,
    all_borrowed: bool,
    custody_neutral: bool,
) -> Decision {
    if scalar_return
        && single_direct_subscript_call
        && scalar_call
        && read_admitted
        && return_none
        && all_borrowed
        && custody_neutral
    {
        Decision::Admit
    } else {
        Decision::Decline
    }
}

/// One row of the shared table (`QCore.CallInSubscriptIndex.decisionVectors`).
#[cfg(test)]
pub(crate) type DecisionVector = ((bool, bool, bool, bool, bool, bool, bool), &'static str);

/// `QCore.CallInSubscriptIndex.decisionVectors`, row for row.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[DecisionVector] = &[
    ((true, true, true, true, true, true, true), "admit"),
    ((false, true, true, true, true, true, true), "decline"),
    ((true, false, true, true, true, true, true), "decline"),
    ((true, true, false, true, true, true, true), "decline"),
    ((true, true, true, false, true, true, true), "decline"),
    ((true, true, true, true, false, true, true), "decline"),
    ((true, true, true, true, true, false, true), "decline"),
    ((true, true, true, true, true, true, false), "decline"),
];

/// The AST reading for `return ... arr[f(...)];`.
pub(crate) struct CallInSubscriptReading<'a> {
    /// The single `CallExpr` node inside the subscript index.
    pub(crate) call_node: &'a Value,
    /// The plain direct callee name.
    pub(crate) callee: String,
    /// The typed access-path plan of the return expression with `call_node`
    /// held opaque as a scalar.
    pub(crate) plan: StatementPlan,
}

/// Collect every `CallExpr` under `node`.
fn collect_calls<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    if kind(node) == "CallExpr" {
        out.push(node);
    }
    for child in children(node) {
        collect_calls(child, out);
    }
}

/// Whether `target` (by pointer identity) appears anywhere under `node`.
fn contains_node(node: &Value, target: &Value) -> bool {
    if std::ptr::eq(node, target) {
        return true;
    }
    children(node)
        .iter()
        .any(|child| contains_node(child, target))
}

/// Whether `target_call` lies strictly inside the index operand (`pair[1]`) of
/// an `ArraySubscriptExpr` in `node` (and never inside the base operand
/// `pair[0]`).
pub(crate) fn call_in_subscript_index(node: &Value, target_call: &Value) -> bool {
    if kind(node) == "ArraySubscriptExpr" {
        let pair = children(node);
        if pair.len() == 2 {
            if contains_node(&pair[1], target_call) {
                return true;
            }
            if contains_node(&pair[0], target_call) {
                // Inside the base of this subscript; only admitted if nested
                // inside an inner subscript's index (e.g. `a[f(x)][j]`).
                return call_in_subscript_index(&pair[0], target_call);
            }
        }
        return false;
    }
    children(node)
        .iter()
        .any(|child| call_in_subscript_index(child, target_call))
}

impl StatementIndex {
    /// Card **K7-CALL-IN-SUBSCRIPT-INDEX**: read a scalar `return` expression
    /// containing exactly one direct scalar-result call inside a subscript
    /// index, returning the call node, callee name, and the subscript's own
    /// `StatementPlan` (with that call opaque).
    pub(crate) fn call_in_subscript_index_return<'a>(
        &'a self,
        texts: &[&str],
        line: usize,
        never_bound: &'a dyn Fn(&str) -> bool,
        decisions: Option<&'a crate::consultation_decisions::Decisions>,
    ) -> Option<CallInSubscriptReading<'a>> {
        let node = self.expression_node(texts, line)?;
        let mut found = Vec::new();
        collect_calls(node, &mut found);
        let [call] = found.as_slice() else {
            return None;
        };
        let call = *call;
        let callee = direct_callee(call)?.to_owned();
        if !call_in_subscript_index(node, call) {
            return None;
        }
        let mut reader = self.reader(never_bound).recording(decisions);
        if !reader.scalar(node) || !reader.scalar(call) {
            return None;
        }
        reader.opaque_calls = vec![call];
        reader.expression(node)?;
        let plan = reader.plan;
        if plan.accesses == 0
            || plan.pointer_store.is_some()
            || plan.borrowed_destination
            || plan.readback.is_some()
        {
            return None;
        }
        Some(CallInSubscriptReading {
            call_node: call,
            callee,
            plan,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_hold() {
        for &((sr, sc, st, ra, rn, ab, cn), expected) in DECISION_VECTORS {
            assert_eq!(
                decide(sr, sc, st, ra, rn, ab, cn).code(),
                expected,
                "row ({sr}, {sc}, {st}, {ra}, {rn}, {ab}, {cn})"
            );
        }
    }

    #[test]
    fn decision_vectors_match_lean_table() {
        let lean = include_str!("../../../proof/QCore/CallInSubscriptIndex.lean");
        for &((sr, sc, st, ra, rn, ab, cn), expected) in DECISION_VECTORS {
            let needle = format!(
                "({sr},  {sc},  {st},  {ra},  {rn},  {ab},  {cn},  .{expected})"
            );
            // Normalize spacing when comparing with Lean's aligned table.
            let lean_compact: String = lean.chars().filter(|c| !c.is_whitespace()).collect();
            let needle_compact: String = needle.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(
                lean_compact.contains(&needle_compact),
                "Lean table missing vector {needle_compact}"
            );
        }
    }

    #[test]
    fn every_false_premise_declines() {
        for mask in 0u8..128u8 {
            let sr = (mask & 1) != 0;
            let sc = (mask & 2) != 0;
            let st = (mask & 4) != 0;
            let ra = (mask & 8) != 0;
            let rn = (mask & 16) != 0;
            let ab = (mask & 32) != 0;
            let cn = (mask & 64) != 0;
            let expected = if mask == 127 {
                Decision::Admit
            } else {
                Decision::Decline
            };
            assert_eq!(decide(sr, sc, st, ra, rn, ab, cn), expected);
        }
    }
}
