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

//! Card **SLOT-MOVE-SUMMARY-INFERENCE** (gateway rule 12x, amended): the
//! route-G reading of [`crate::slot_move_summary`]. [`infer`] is consulted
//! by the summary derivation (`legacy_summary::derive_custody_summaries`)
//! before every other inference route, for each undeclared body:
//!
//! 1. every mention of each formal in the body is read as rule 13a reads a
//!    declared slot mover's: a whole actual of a call whose callee (declared
//!    or already summarised in this unit) states a slot move at that
//!    position is a forward, with that clause's nullability; anything else
//!    (a mention after `.` or `->` is a member name, not the formal) is
//!    another mention;
//! 2. a body with a passed-through formal publishes its W4-validated summary
//!    (the caller's `validate`, the ordinary route) as a retaining
//!    declaration carrying `resource_slot_moved` on each such formal, which
//!    must read `Borrowed` there; or nothing.

use qcore_schemas::contract::{ResourceContracts, ResourceFunctionContract, ResourceParameterMode};
use qcore_schemas::retained_by::RetainingContract;

use super::Token;
use super::slot_move_route::{arrows, defined_body, moved_at, whole_actual};
use crate::slot_move_summary::{Mention, Publication, decide};

/// What the derivation does with a body.
#[derive(Debug)]
pub(crate) enum SlotSummary {
    /// No formal is passed through: every older route, unchanged.
    Ordinary,
    /// A formal is passed through and no summary validates: publish nothing.
    Nothing,
    /// Publish this retaining declaration.
    Published(Box<RetainingContract>),
}

/// The mentions `body` makes of `formal`.
fn mentions(body: &[&str], formal: &str, contracts: &ResourceContracts) -> Vec<Mention> {
    // As rule 13a's `only_slot_mentions` reads it: `-` `>` is one arrow.
    let body = &arrows(body)[..];
    body.iter()
        .enumerate()
        .filter(|(at, token)| {
            **token == formal && !matches!(at.checked_sub(1).map(|p| body[p]), Some("." | "->"))
        })
        .map(|(at, _)| {
            whole_actual(body, at)
                .and_then(|(callee, index)| {
                    contracts
                        .retaining_contract(callee)
                        .and_then(|declaration| moved_at(declaration, index))
                })
                .map_or(Mention::Other, |nullable| Mention::Forward { nullable })
        })
        .collect()
}

/// Rule 12x amended: the slot-move summary of `function`, if a formal is
/// passed through.
pub(crate) fn infer(
    tokens: &[Token],
    function: &str,
    environment: &ResourceContracts,
    recursive: bool,
    validate: impl Fn(&[Token], &str, &ResourceContracts) -> Option<ResourceFunctionContract>,
) -> SlotSummary {
    let Some((parameters, body)) = defined_body(tokens, function) else {
        return SlotSummary::Ordinary;
    };
    let formals = parameters
        .iter()
        .map(|formal| {
            if super::token_shapes::is_identifier(formal) && formal != "void" {
                mentions(&body, formal, environment)
            } else {
                Vec::new()
            }
        })
        .collect::<Vec<_>>();
    // Whether any formal is passed through, before validating anything.
    if decide(&formals, false, true) == Publication::Ordinary {
        return SlotSummary::Ordinary;
    }
    let contract = if recursive {
        None
    } else {
        validate(tokens, function, environment)
    };
    let borrowed = |contract: &ResourceFunctionContract, slot: usize| {
        contract.parameters.get(slot) == Some(&ResourceParameterMode::Borrowed)
    };
    let validated = contract.as_ref().is_some_and(|contract| {
        contract.parameters.len() == parameters.len()
            && formals.iter().enumerate().all(|(slot, mentions)| {
                crate::slot_move_summary::forwarded(mentions).is_none() || borrowed(contract, slot)
            })
    });
    match (decide(&formals, recursive, validated), contract) {
        (Publication::SlotMove(moves), Some(contract)) => {
            let mut retaining = RetainingContract::custody_only(contract);
            retaining.slot_moves = moves;
            SlotSummary::Published(Box::new(retaining))
        }
        (Publication::Ordinary, _) => SlotSummary::Ordinary,
        _ => SlotSummary::Nothing,
    }
}
