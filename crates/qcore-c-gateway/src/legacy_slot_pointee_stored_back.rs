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

//! Card **SLOT-POINTEE-RESULT-STORED-BACK** (gateway rule 12x, amended): the
//! route-G hooks of [`crate::slot_pointee_stored_back`]. Each is the identity
//! on every function that binds no slot pointee result:
//!
//! 1. [`is_pointee`] (in rule 12y's `after`, where a borrowed call records
//!    its borrow): the record of a slot pointee result is marked, so a copy
//!    carries the mark and a rule 12y borrowed result never has it.
//! 2. [`rewrite`] (in the transfer wrapper, after rule 12y's `before`): at
//!    `L = R`, where every record `R` holds is a live slot pointee borrow of
//!    `L`, `R` is proven non-null and `L` holds exactly the one identity `R`
//!    targets, the instruction is replaced by a no-op and `R`'s borrow ends.
//! 3. [`recorded_results`] (in rule 12y's `reads`): the result name a slot
//!    operand records is the call's destination, written, not read.

use super::slot_move_route::{Invalid, SlotActual, SlotOperand};
use super::{AbstractState, LegacyCfgNode, LegacyInstruction};
use crate::slot_pointee_stored_back::{StoreBackOutcome, StoredSource, decide_store_back};

fn is_identifier(text: &str) -> bool {
    super::token_shapes::is_identifier(text)
}

/// Hook 1: whether the borrowed call `instruction` binds `destination` as
/// the slot pointee result of a slot it moved over `&L`.
pub(super) fn is_pointee(instruction: &LegacyInstruction, destination: &str) -> bool {
    let LegacyInstruction::ContractCall {
        retention: Some(operands),
        ..
    } = instruction
    else {
        return false;
    };
    operands.slots.iter().any(|operand| {
        matches!(
            operand,
            SlotOperand::Move {
                actual: SlotActual::Local(_),
                result: Some(result),
                ..
            } if result == destination
        )
    })
}

/// Hook 3 (in rule 12y's `reads`): the bound results the call's slot
/// operands record. Each repeats the destination's name in the instruction,
/// which is a write, not a read: without this a name the store back ended
/// could never be bound again by the next call (`tmp = f(&s, ...)` in a loop).
pub(super) fn recorded_results(instruction: &LegacyInstruction) -> Vec<&str> {
    let LegacyInstruction::ContractCall {
        retention: Some(operands),
        ..
    } = instruction
    else {
        return Vec::new();
    };
    operands
        .slots
        .iter()
        .filter_map(|operand| match operand {
            SlotOperand::Move {
                result: Some(result),
                ..
            } => Some(result.as_str()),
            _ => None,
        })
        .collect()
}

/// Hook 2: `node` read against `state`. Returns the no-op node to transfer
/// instead, having ended the stored name's borrow, or `None` (the
/// instruction is transferred as before).
pub(super) fn rewrite(node: &LegacyCfgNode, state: &mut AbstractState) -> Option<LegacyCfgNode> {
    let LegacyInstruction::Alias {
        destination,
        source,
    } = &node.instruction
    else {
        return None;
    };
    if destination == source || !is_identifier(destination) || !is_identifier(source) {
        return None;
    }
    let records = state.borrows.get(source)?;
    let source_kind = if !records.is_empty()
        && records
            .iter()
            .all(|record| record.pointee && record.parent == *destination)
    {
        StoredSource::OwnSlotPointee
    } else {
        StoredSource::Other
    };
    let stored = state.pointers.get(source)?;
    let slot = state.pointers.get(destination)?;
    let non_null = !stored.unknown && !stored.may_be_null;
    let one_identity = !slot.unknown
        && slot.derivation.is_identity()
        && slot.targets.len() == 1
        && stored.targets == slot.targets
        && slot.targets.iter().all(|site| {
            state.resources.get(site) == Some(&super::LIVE)
                && !state.unresolved_effect_sites.contains(site)
        })
        && !state.borrows.contains_key(destination)
        && !state.invalidated.contains_key(destination);
    match decide_store_back(source_kind, non_null, one_identity) {
        StoreBackOutcome::Ordinary => None,
        StoreBackOutcome::NoOp => {
            // `R`'s borrow ends (rule 12y's `end`); `L` and every other
            // borrow of it are untouched.
            state.borrows.remove(source);
            state.pointers.remove(source);
            state
                .invalidated
                .insert(source.clone(), Invalid::BorrowEnded);
            Some(super::with_instruction(node, &LegacyInstruction::NoOp))
        }
    }
}
