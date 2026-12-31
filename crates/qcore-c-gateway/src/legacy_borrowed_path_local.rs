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

//! Card **K5-LOCAL-ORIGIN-ALIASES** (gateway rule 77): the parser's and the
//! transfer's adapter for [`crate::borrowed_path_local`].
//!
//! The reading is asked once per function, after the CFG is built, and only
//! where a null test or a `return` names a local the declaration reader does
//! not call a scalar, so a function with neither asks Clang for nothing more.
//! The transfer reads it at exactly two places: the edge refinement of a
//! `BranchOnNull` (work list and leak-witness census alike) and the
//! `EscapeIfOwned` of a `return`.

use std::collections::BTreeSet;

use qcore_schemas::contract::{
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};

use super::{AbstractState, LegacyCfg, LegacyInstruction, Parser, PointerRefinement};
use crate::borrowed_path_local::{
    BorrowedPathLocals, CallResultMode, admits_call_result_root, guard_reads_untracked, read,
    return_reads_untracked, untracked,
};

/// Whether `contract` has no hidden custody clauses beyond its parameter modes
/// and `result` (card **K5-CALL-RESULT-BASE-LOADS**).
fn contract_is_custody_free_call(
    contract: &ResourceFunctionContract,
    callee: &str,
    contracts: &qcore_schemas::contract::ResourceContracts,
) -> bool {
    contract
        .parameters
        .iter()
        .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
        && contract.struct_field_arena_return.is_none()
        && contract.multi_parent_borrow.is_none()
        && contract.ptr_nullness_handoffs.is_empty()
        && contract.conditional_releases.is_empty()
        && contract.callback_return_outs.is_empty()
        && contract.member_slot_outs.is_empty()
        && contract.container_effects.is_empty()
        && contract.link_members.is_empty()
        && contract.interior_limited.is_empty()
        && contracts.owned_unless(callee).is_none()
}

/// Whether `name` is never released, escaped, written, poisoned, or passed to
/// any non-`Borrowed` parameter anywhere in `cfg`.
fn cfg_name_never_released_or_written(cfg: &LegacyCfg, name: &str) -> bool {
    cfg.nodes.iter().all(|node| match &node.instruction {
        LegacyInstruction::ContractCall {
            destination,
            arguments,
            contract,
            ..
        } => {
            destination.as_deref() != Some(name)
                && arguments.iter().enumerate().all(|(idx, arg)| {
                    arg.as_deref() != Some(name)
                        || matches!(
                            contract.parameters.get(idx),
                            Some(ResourceParameterMode::Borrowed)
                        )
                })
        }
        LegacyInstruction::Release { source } | LegacyInstruction::Escape { source } => {
            source != name
        }
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::MoveOut { destination, .. }
        | LegacyInstruction::InteriorMoveOut { destination, .. }
        | LegacyInstruction::PointerStep { destination, .. } => destination != name,
        LegacyInstruction::IndirectScalarAccess { destination, .. } => {
            destination.as_deref() != Some(name)
        }
        LegacyInstruction::ElementRelease { base, .. } => base != name,
        LegacyInstruction::ElementStore { base, source, .. } => {
            base != name && source.as_deref() != Some(name)
        }
        LegacyInstruction::Unknown { writes, .. } => !writes.poisons(name),
        LegacyInstruction::CallbackFormalCall {
            destination,
            argument_names,
            writes,
            ..
        } => {
            destination.as_deref() != Some(name)
                && !argument_names.iter().any(|arg| arg == name)
                && !writes.poisons(name)
        }
        LegacyInstruction::EscapeIfOwned { .. }
        | LegacyInstruction::BranchOnNull { .. }
        | LegacyInstruction::BranchOnValidity { .. }
        | LegacyInstruction::BranchOnResult { .. }
        | LegacyInstruction::BranchOnDistinct { .. }
        | LegacyInstruction::BranchOnElementNull { .. }
        | LegacyInstruction::CellProtocolStep { .. }
        | LegacyInstruction::ScalarMemberStore { .. }
        | LegacyInstruction::CountedLoopHeader { .. }
        | LegacyInstruction::CountedLoopStep { .. }
        | LegacyInstruction::CountedLoopEntry { .. }
        | LegacyInstruction::DecrementLoopHeader { .. }
        | LegacyInstruction::ArgumentReads { .. }
        | LegacyInstruction::AggregateStore { .. }
        | LegacyInstruction::SubObjectStore { .. }
        | LegacyInstruction::PointerStore { .. }
        | LegacyInstruction::NoOp
        | LegacyInstruction::ExactFormalReturn { .. }
        | LegacyInstruction::SelfInitCall { .. }
        | LegacyInstruction::TrackedSelfInit { .. }
        | LegacyInstruction::DerivedMemberReturn { .. }
        | LegacyInstruction::OffsetReturn { .. } => true,
    })
}

impl Parser<'_> {
    /// Card **K5-CALL-RESULT-BASE-LOADS**: verify the CFG and contract side of
    /// a candidate call-result root `local` whose AST shows a single direct
    /// call binding to `callee` and only `Subject::Root`-admitted uses.
    fn call_result_root_admitted(&self, cfg: &LegacyCfg, local: &str, callee: &str) -> bool {
        let mut binding_call: Option<(&[Option<String>], &ResourceFunctionContract)> = None;
        let mut never_released = true;
        for node in &cfg.nodes {
            match &node.instruction {
                LegacyInstruction::ContractCall {
                    function,
                    destination,
                    arguments,
                    contract,
                    ..
                } => {
                    if destination.as_deref() == Some(local) {
                        if function != callee || binding_call.is_some() {
                            return false;
                        }
                        binding_call = Some((arguments.as_slice(), contract));
                    }
                    for (idx, arg) in arguments.iter().enumerate() {
                        if arg.as_deref() == Some(local)
                            && !matches!(
                                contract.parameters.get(idx),
                                Some(ResourceParameterMode::Borrowed)
                            )
                        {
                            never_released = false;
                        }
                    }
                }
                LegacyInstruction::Clear { destination } if destination == local => {}
                LegacyInstruction::Release { source } | LegacyInstruction::Escape { source }
                    if source == local =>
                {
                    never_released = false;
                }
                LegacyInstruction::Acquire { destination, .. }
                | LegacyInstruction::Alias { destination, .. }
                | LegacyInstruction::OpaqueValue { destination, .. }
                | LegacyInstruction::VaArgPointer { destination }
                | LegacyInstruction::ForgetScalar { destination }
                | LegacyInstruction::MoveOut { destination, .. }
                | LegacyInstruction::InteriorMoveOut { destination, .. }
                | LegacyInstruction::PointerStep { destination, .. }
                    if destination == local =>
                {
                    return false;
                }
                LegacyInstruction::IndirectScalarAccess { destination, .. }
                    if destination.as_deref() == Some(local) =>
                {
                    return false;
                }
                LegacyInstruction::ElementRelease { base, .. } if base == local => {
                    never_released = false;
                }
                LegacyInstruction::ElementStore { base, source, .. }
                    if base == local || source.as_deref() == Some(local) =>
                {
                    return false;
                }
                LegacyInstruction::Unknown { writes, .. } if writes.poisons(local) => {
                    return false;
                }
                LegacyInstruction::CallbackFormalCall {
                    destination,
                    argument_names,
                    writes,
                    ..
                } if destination.as_deref() == Some(local)
                    || argument_names.iter().any(|arg| arg == local)
                    || writes.poisons(local) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        let Some((arguments, contract)) = binding_call else {
            return false;
        };
        let all_borrowed_params = contract_is_custody_free_call(contract, callee, self.contracts);
        let mode = match contract.result {
            ResourceReturnMode::None => CallResultMode::None,
            ResourceReturnMode::Derived { parameter, .. } => {
                match arguments.get(parameter).and_then(Option::as_deref) {
                    Some(base)
                        if self.formal_parameters.contains(base)
                            && self.position_never_bound(base)
                            && cfg_name_never_released_or_written(cfg, base) =>
                    {
                        CallResultMode::DerivedLiveBase
                    }
                    _ => CallResultMode::DerivedReleasedBase,
                }
            }
            ResourceReturnMode::Owned { .. }
            | ResourceReturnMode::Reallocated { .. }
            | ResourceReturnMode::Removed { .. }
            | ResourceReturnMode::ArenaOrOwned { .. } => CallResultMode::OwnedOrOther,
        };
        admits_call_result_root(true, all_borrowed_params, mode, true, never_released)
    }

    pub(super) fn borrowed_path_locals(
        &self,
        cfg: &LegacyCfg,
        scalars: &BTreeSet<String>,
    ) -> BorrowedPathLocals {
        let asked = cfg.nodes.iter().any(|node| match &node.instruction {
            LegacyInstruction::BranchOnNull { source, .. }
            | LegacyInstruction::EscapeIfOwned { source } => {
                !scalars.contains(source) && !self.formal_parameters.contains(source)
            }
            _ => false,
        });
        if !asked {
            return BorrowedPathLocals::new();
        }
        let Some(index) = self.typed_positions_index() else {
            return BorrowedPathLocals::new();
        };
        let function = std::sync::Arc::clone(&index.function);
        read(
            &function,
            &|name| self.position_pointer_root(name),
            &|local, callee| self.call_result_root_admitted(cfg, local, callee),
        )
    }
}

/// Whether `name`'s binding in `state` is the untracked one rule 77 reads:
/// no target, the identity derivation, an unwidened state. An absent binding
/// is not (the older arms already decide it).
fn untracked_binding(state: &AbstractState, name: &str) -> bool {
    state.pointers.get(name).is_some_and(|pointer| {
        untracked(
            pointer.targets.is_empty(),
            pointer.derivation.is_identity(),
            state.widened,
        )
    })
}

/// The refinement of a null test's edge under rule 77: where the older arm
/// could not decide (rule 10b's identity refusal) a test of an admitted local
/// whose incoming binding is untracked, the narrowing it already applied
/// stands and the test is decided (`Refined`): no identity refusal, no
/// unmodelled edge. Rule 77a (`untracked_null_test_route::decides`) answers
/// the same way for an eligible local where no reaching path tracks a resource
/// or was refused. Every other refinement is returned unchanged.
pub(super) fn guard_refinement(
    refinement: PointerRefinement,
    instruction: &LegacyInstruction,
    before: &AbstractState,
    names: &super::TraversalNames,
) -> PointerRefinement {
    match (&refinement, instruction) {
        (PointerRefinement::Unknown, LegacyInstruction::BranchOnNull { source, .. })
            if !before.status_witnesses.contains_key(source)
                && !before.cell_witnesses.contains_key(source)
                && (guard_reads_untracked(
                    names.borrowed_path.contains(source),
                    untracked_binding(before, source),
                ) || super::untracked_null_test_route::decides(
                    before,
                    source,
                    &names.null_tested,
                )) =>
        {
            PointerRefinement::Refined
        }
        _ => refinement,
    }
}

/// Whether `return source;` escapes nothing under rule 77.
pub(super) fn return_escapes_nothing(
    state: &AbstractState,
    source: &str,
    admitted: &BorrowedPathLocals,
) -> bool {
    return_reads_untracked(admitted.contains(source), untracked_binding(state, source))
}
