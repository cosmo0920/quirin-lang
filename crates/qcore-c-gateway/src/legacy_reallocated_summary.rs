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

//! Card **R134-3** (gateway rule **115**): inferred, validated summaries for
//! direct `return f(args);` wrappers of `ResourceReturnMode::Reallocated`
//! callees.
//!
//! # Why `Reallocated` stays refused on ordinary CFGs
//!
//! [`crate::legacy_c::return_call::escapes_only_fresh_custody`] refuses
//! `ResourceReturnMode::Reallocated` by name on every ordinary CFG, because
//! escaping a reallocated result carries the replaced argument's obligation out
//! of the body (`conditional_replacements[site] = old`). Without a matching
//! `Reallocated` summary in force for the wrapper itself, a caller would not
//! receive that obligation.
//!
//! # The rule
//!
//! A wrapper `return f(args);` where `f` carries
//! `ResourceReturnMode::Reallocated { parameter: k, nullable: true }` is
//! admitted only on a dedicated reallocated-return CFG
//! ([`build_reallocated_return_cfg`]) and only when this route validates and
//! publishes a matching `ResourceReturnMode::Reallocated { parameter: P, nullable: true }`
//! summary for the wrapper:
//!
//! 1. the `k`-th actual of every reallocated return call in the body is a bare
//!    formal `P` of the wrapper (checked syntactically at parse time without
//!    cast stripping, and checked structurally on the CFG);
//! 2. every reallocated return call targets the same wrapper formal `P`, takes
//!    no other custody-bearing parameter, carries no container/retention/nested/
//!    aggregate-access effect, and flows directly into the exit
//!    `EscapeIfOwned { source: RETURN_RESULT_PLACE }`;
//! 3. no other custody event precedes or accompanies the return (no formal
//!    reassignment, no pointer store, no out-slot write, no other call, no
//!    alias/clear/create/release; only pure non-custody instructions and
//!    null-constant exits are permitted);
//! 4. the candidate contract (`P`: `Owned { nullable: false }`, all other
//!    formals `Borrowed`, result `Reallocated { parameter: P, nullable: true }`)
//!    validates under [`observations_match_contract`] and
//!    [`super::premises::validates_under_reported_premises`].
//!
//! Callers of the wrapper then apply the published `Reallocated` summary
//! through the unchanged `apply_contract_call` reallocation transfer, seeing
//! the exact obligations they would see calling `f` directly.
//!
//! # Lean
//!
//! `QCore.ReallocatedReturnWrapper` models the pure-wrapper re-targeting and
//! proves that applying the wrapper's summary at any caller site is
//! observationally identical to calling `f` directly with the formal's actual.

use std::collections::BTreeSet;

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceKind, ResourceParameterMode,
    ResourceReturnMode,
};

use crate::legacy_c::{
    EntryCustody, LegacyCfg, LegacyInstruction, Token, analyze_cfg_with_entry,
    body_calls_reallocated_result, build_reallocated_return_cfg, function_parameters, return_call,
};

use super::{observations_match_contract, out_parameter_candidates};

/// Infer and validate a `Reallocated` return-call wrapper summary for
/// `function`, or return `None` (leaving the function without a summary).
pub(crate) fn infer_reallocated_wrapper(
    tokens: &[Token],
    function: &str,
    environment: &ResourceContracts,
) -> Option<ResourceFunctionContract> {
    let consultations = qcore_schemas::contract_consultation::ConsultationScope::enter();
    let result = infer_reallocated_wrapper_inner(tokens, function, environment);
    if result.is_some() {
        consultations.commit();
    }
    result
}

fn infer_reallocated_wrapper_inner(
    tokens: &[Token],
    function: &str,
    environment: &ResourceContracts,
) -> Option<ResourceFunctionContract> {
    if !body_calls_reallocated_result(tokens, function, environment) {
        return None;
    }
    let parameters = function_parameters(tokens, function)?;
    let cfg = build_reallocated_return_cfg(tokens, function, environment).ok()?;
    let formal_index = pure_reallocated_wrapper_formal(&cfg, &parameters)?;

    let mut modes = vec![ResourceParameterMode::Borrowed; parameters.len()];
    modes[formal_index] = ResourceParameterMode::Owned { nullable: false };
    let candidate = ResourceFunctionContract::new(
        modes,
        ResourceReturnMode::Reallocated {
            parameter: formal_index,
            nullable: true,
        },
    );

    let entry = EntryCustody::build(&cfg, &parameters, &candidate)?;
    let (summary, observations) = analyze_cfg_with_entry(cfg.clone(), &entry);
    if !observations_match_contract(&candidate, &entry, &summary, &observations) {
        return None;
    }
    super::premises::validates_under_reported_premises(
        tokens,
        function,
        environment,
        &parameters,
        &candidate,
        super::premises::Route::ReallocatedWrapper,
        &cfg,
    )
    .then_some(candidate)
}

/// Verify that `cfg` is a pure forwarding wrapper of one or more
/// `Reallocated { nullable: true }` return calls targeting a single bare formal
/// `P`, with no preceding or accompanying custody events. Returns `Some(P)`.
fn pure_reallocated_wrapper_formal(
    cfg: &LegacyCfg,
    parameters: &[Option<String>],
) -> Option<usize> {
    if crate::pointer_store::has_pointer_store(cfg) {
        return None;
    }
    if out_parameter_candidates(cfg, parameters)
        .into_iter()
        .any(|is_out| is_out)
    {
        return None;
    }

    let mut reachable: BTreeSet<usize> = BTreeSet::new();
    let mut worklist = vec![cfg.entry];
    while let Some(id) = worklist.pop() {
        if reachable.insert(id)
            && let Some(node) = cfg.nodes.get(id)
        {
            worklist.extend(node.successors.iter().copied());
        }
    }

    let mut target_formal: Option<usize> = None;
    let mut call_exits: BTreeSet<usize> = BTreeSet::new();
    let mut call_nodes: BTreeSet<usize> = BTreeSet::new();

    for &node_index in &reachable {
        let node = cfg.nodes.get(node_index)?;
        let LegacyInstruction::ContractCall {
            destination: Some(destination),
            arguments,
            contract,
            aggregate_reads,
            aggregate_consumed,
            aggregate_addresses,
            nested,
            container,
            retention,
            member_release_actuals,
            ..
        } = &node.instruction
        else {
            continue;
        };
        if destination != return_call::RETURN_RESULT_PLACE {
            return None;
        }
        let ResourceReturnMode::Reallocated {
            parameter,
            nullable: true,
        } = contract.result
        else {
            return None;
        };
        if contract.result_kind != ResourceKind::Heap
            || contract.has_container_effect()
            || container.is_some()
            || retention.is_some()
            || !aggregate_reads.is_empty()
            || !aggregate_consumed.is_empty()
            || !aggregate_addresses.is_empty()
            || !nested.is_empty()
            || !member_release_actuals.is_empty()
        {
            return None;
        }
        if !contract
            .parameters
            .iter()
            .enumerate()
            .all(|(i, mode)| i == parameter || matches!(mode, ResourceParameterMode::Borrowed))
        {
            return None;
        }
        let arg_name = arguments.get(parameter).and_then(Option::as_deref)?;
        let formal_index = parameters
            .iter()
            .position(|param| param.as_deref() == Some(arg_name))?;
        match target_formal {
            None => target_formal = Some(formal_index),
            Some(prev) if prev == formal_index => {}
            Some(_) => return None,
        }
        if node.is_exit {
            return None;
        }
        let [succ] = node.successors.as_slice() else {
            return None;
        };
        let exit_node = cfg.nodes.get(*succ)?;
        if !exit_node.is_exit
            || !matches!(
                &exit_node.instruction,
                LegacyInstruction::EscapeIfOwned { source }
                    if source == return_call::RETURN_RESULT_PLACE
            )
        {
            return None;
        }
        call_nodes.insert(node_index);
        call_exits.insert(*succ);
    }

    let formal_index = target_formal?;

    for &node_index in &reachable {
        if call_nodes.contains(&node_index) || call_exits.contains(&node_index) {
            continue;
        }
        let node = cfg.nodes.get(node_index)?;
        if node.is_exit {
            if !matches!(
                &node.instruction,
                LegacyInstruction::EscapeIfOwned { source }
                    if source == return_call::NULL_RETURN_PLACE
            ) {
                return None;
            }
            continue;
        }
        if !matches!(
            &node.instruction,
            LegacyInstruction::NoOp
                | LegacyInstruction::BranchOnNull { .. }
                | LegacyInstruction::BranchOnDistinct { .. }
                | LegacyInstruction::ForgetScalar { .. }
                | LegacyInstruction::IndirectScalarAccess { .. }
        ) {
            return None;
        }
    }

    Some(formal_index)
}

#[cfg(test)]
#[path = "../tests/unit/legacy_reallocated_summary.rs"]
mod tests;
