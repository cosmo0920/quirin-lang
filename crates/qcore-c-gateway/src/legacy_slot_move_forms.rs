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

//! Card **CFL-SDS-PRINTF-SLOT-MOVE-FORMS** (gateway rule 12x, amended): the
//! route-G hooks of [`crate::slot_move_forms`]. Each is the identity on a
//! call to a slot mover that states no slot pointee result:
//!
//! 1. [`minted_contract`] (in `retaining_environment`): the minted custody
//!    contract of a slot mover with a slot pointee result reads its result as
//!    rule 12y's borrowed result of the slot, so the classifier's derived
//!    result reading (a store through a place refused, a discarded result
//!    binding nothing) and `after`'s borrow record apply to it.
//! 2. [`result_name`] (in `retaining_call`): how the call's result is used;
//!    every use but a discarded result or `r = call(...)` over `&L` is
//!    refused.
//! 3. [`bind_result`] (in rule 12x's `apply`): after the move, the result is
//!    bound to the slot's identity as a borrow; where nothing moved it is
//!    refused.
//! 4. [`slot_parent`] (in `after`): the borrow's parent is the slot's name.
//! 5. [`co_actual_borrow`] (in `before`): a borrow of the slot read by the
//!    moving call is refused before the call ends it.

use std::collections::BTreeSet;

use qcore_schemas::contract::{DerivedExtent, ResourceFunctionContract, ResourceReturnMode};
use qcore_schemas::retained_by::RetainingContract;

use super::slot_move_route::{SlotActual, SlotOperand, undecided_description};
use super::{
    AbstractState, LegacyCfgNode, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction,
};
use crate::slot_move_borrow::SlotOutcome;
use crate::slot_move_forms::{RESULT_UNDECIDED, ResultOutcome, ResultUse, decide_result};

/// Hook 1: `contract` (the minted custody contract of `declaration`) with a
/// slot pointee result read as a borrowed, nullable result of its slot.
#[must_use]
pub(super) fn minted_contract(
    declaration: &RetainingContract,
    mut contract: ResourceFunctionContract,
) -> ResourceFunctionContract {
    if let Some(moved) = declaration.slot_moves.iter().find(|moved| moved.result) {
        contract.result = ResourceReturnMode::Derived {
            parameter: moved.slot,
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
        };
    }
    contract
}

fn is_identifier(text: &str) -> bool {
    super::token_shapes::is_identifier(text)
}

/// How the result of the call at `call_index` in the statement `texts` is
/// used, given the destination the classifier named.
fn result_use(texts: &[&str], call_index: usize, destination: Option<&str>) -> ResultUse {
    match destination {
        Some(name) if is_identifier(name) => ResultUse::Name,
        Some(_) => ResultUse::Other,
        None => {
            let mut depth = 0usize;
            let close = texts
                .iter()
                .enumerate()
                .skip(call_index + 1)
                .find_map(|(at, text)| {
                    match *text {
                        "(" => depth += 1,
                        ")" => {
                            depth = depth.checked_sub(1)?;
                            if depth == 0 {
                                return Some(at);
                            }
                        }
                        _ => {}
                    }
                    None
                });
            let rest = close.map(|close| &texts[close + 1..]);
            if call_index == 0 && matches!(rest, Some([] | [";"])) {
                ResultUse::Discarded
            } else {
                ResultUse::Other
            }
        }
    }
}

/// Hook 2: at a call to `function` (its original name) classified with
/// `destination`, record the bound result on the slot operand that states
/// it, or answer the refusal's description. The decisions that need the
/// state (the table's outcome) are [`bind_result`]'s.
pub(super) fn result_name(
    function: &str,
    slots: &mut [SlotOperand],
    texts: &[&str],
    call_index: usize,
    destination: Option<&str>,
    declaration: &RetainingContract,
) -> Result<(), String> {
    let Some(stated) = declaration.slot_moves.iter().position(|moved| moved.result) else {
        return Ok(());
    };
    let used = result_use(texts, call_index, destination);
    let Some(SlotOperand::Move {
        text,
        actual,
        result,
        ..
    }) = slots
        .iter_mut()
        .filter(|operand| matches!(operand, SlotOperand::Move { .. }))
        .nth(stated)
    else {
        return Err(undecided_description(function, "?", RESULT_UNDECIDED));
    };
    // The outcome is the state's; here only what no state can change: a
    // caller's slot or a NULL slot moves nothing this body binds.
    let outcome = match actual {
        SlotActual::Local(_) => SlotOutcome::Move,
        SlotActual::CallerSlot(_) => SlotOutcome::Nothing,
        SlotActual::Null => SlotOutcome::Refuse,
    };
    let names_slot =
        matches!((&*actual, destination), (SlotActual::Local(slot), Some(name)) if slot == name);
    match decide_result(outcome, used, names_slot) {
        ResultOutcome::Unbound => Ok(()),
        ResultOutcome::Borrow => {
            *result = destination.map(str::to_owned);
            Ok(())
        }
        ResultOutcome::Refuse => Err(undecided_description(
            function,
            text,
            &format!(
                "{RESULT_UNDECIDED}: the result (the slot's object after the call, or NULL) \
                 is used where no borrow of the slot can be bound"
            ),
        )),
    }
}

/// Hook 3: after rule 12x decided `outcome` for the slot `slot` (holding
/// `site`), bind the call's result `result` to the slot's identity as a
/// borrow, or refuse where nothing moved. Answers the refusal's description.
pub(super) fn bind_result(
    function: &str,
    text: &str,
    outcome: SlotOutcome,
    slot: Option<&String>,
    result: Option<&String>,
    state: &mut AbstractState,
) -> Option<String> {
    let result = result?;
    match decide_result(outcome, ResultUse::Name, slot == Some(result)) {
        ResultOutcome::Borrow => {
            let base = slot.and_then(|slot| state.pointers.get(slot)).cloned();
            let derived =
                super::derive_pointer(base.as_ref(), DerivedExtent::Borrowed, true, false);
            state.invalidated.remove(result);
            state.pointers.insert(result.clone(), derived);
            None
        }
        ResultOutcome::Unbound => None,
        ResultOutcome::Refuse => {
            // Nothing moved here, so the result is not this body's borrow.
            state.pointers.remove(result);
            (outcome != SlotOutcome::Refuse).then(|| {
                undecided_description(
                    function,
                    text,
                    &format!(
                        "{RESULT_UNDECIDED}: the slot moved nothing this body tracks, so its \
                         result is no borrow of it"
                    ),
                )
            })
        }
    }
}

/// Hook 4: the slot's own name, when `parameter` of the call's retention
/// operands is a slot pointee result over `&L`.
pub(super) fn slot_parent(instruction: &LegacyInstruction, parameter: usize) -> Option<String> {
    let LegacyInstruction::ContractCall {
        retention: Some(operands),
        ..
    } = instruction
    else {
        return None;
    };
    let _ = parameter;
    operands.slots.iter().find_map(|operand| match operand {
        SlotOperand::Move {
            actual: SlotActual::Local(slot),
            result: Some(_),
            ..
        } => Some(slot.clone()),
        _ => None,
    })
}

/// Hook 5: before a slot-moving call's transfer, while the borrows it ends
/// are still recorded, a co-actual that is a borrow of the slot (its record's
/// parent is the slot's name, or its binding reaches the slot's identity)
/// refuses the call (`slot-move-alias`): the callee may read it after the
/// object moved.
pub(super) fn co_actual_borrow(
    function: &str,
    node: &LegacyCfgNode,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let LegacyInstruction::ContractCall {
        function: called,
        retention: Some(operands),
        ..
    } = &node.instruction
    else {
        return;
    };
    for operand in &operands.slots {
        let SlotOperand::Move {
            text,
            actual: SlotActual::Local(slot),
            co_actuals,
            ..
        } = operand
        else {
            continue;
        };
        let sites = state
            .pointers
            .get(slot)
            .map(|pointer| pointer.targets.clone())
            .unwrap_or_default();
        let borrowed = crate::slot_move_co_actual::first_alias(co_actuals, |name| {
            crate::slot_move_forms::borrows_from(
                &state.borrows,
                name,
                |record| &record.parent,
                slot,
            ) || (state.borrows.contains_key(name)
                && state
                    .pointers
                    .get(name)
                    .is_some_and(|pointer| !pointer.targets.is_disjoint(&sites)))
        });
        if let Some(name) = borrowed {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: undecided_description(
                        crate::retained_by::retained_callee(called).unwrap_or(called),
                        text,
                        &format!(
                            "{}: the actual `{name}` of the same call is a borrow of the object \
                             the call may move",
                            crate::slot_move_co_actual::CO_ACTUAL
                        ),
                    ),
                },
            });
            state.unmodeled = true;
        }
    }
}
