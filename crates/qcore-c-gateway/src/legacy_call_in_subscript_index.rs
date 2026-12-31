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

//! Card **K7-CALL-IN-SUBSCRIPT-INDEX**: gateway lowering of a single
//! scalar-result call inside a subscript index in a scalar `return`
//! (`return hdr->counts[rd_hdr_countsIndex(hdr, bucketIdx, subBucketIdx)];`).
//!
//! Asked last in `Parser::parse_statement`'s `return` arm, only when every
//! older route and return fallback refused (`return_refused`), wrapped by
//! `unless_a_hidden_place`.
//!
//! The call is lowered once before the subscript read (an identity contract or
//! `Safe` same-unit summary: `ResourceReturnMode::None`, every formal
//! `Borrowed`, no container/retaining/relational/held effect; rule 63's
//! ordering argument), so every call-argument custody and nullness check
//! executes before the subscript read, and the subscript read then runs with
//! its own per-hop obligations and a scalar return that escapes nothing.
//!
//! The Lean model is `QCore.CallInSubscriptIndex`.

use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

use super::condition_desugar::is_identity_call;
use super::{
    LegacyInstruction, Parser, Statement, Token, contains_braces, contains_call,
    descriptor_custody, pin_hold, refuted_contract, return_call_access::is_gate_refusal,
    review_hold,
};
use crate::call_in_subscript_index::{Decision, decide};

/// Whether a pre-call W44 actual-access instruction leaves the abstract
/// custody state unchanged (rule 63's `all_identity`).
fn is_identity_read(instruction: &LegacyInstruction) -> bool {
    matches!(
        instruction,
        LegacyInstruction::IndirectScalarAccess {
            destination: None,
            frame: None,
            ..
        } | LegacyInstruction::ArgumentReads { .. }
    )
}

impl Parser<'_> {
    /// Card **K7-CALL-IN-SUBSCRIPT-INDEX**: lower a refused scalar `return`
    /// whose subscript index holds a single direct scalar-result identity call
    /// (contracted or `Safe` same-unit summary). Returns `None` (with probe
    /// state restored) on any refusal.
    pub(super) fn call_in_subscript_index_return(
        &mut self,
        expression: &[Token],
        line: usize,
    ) -> Option<Statement> {
        if !self.return_facts.scalar_result
            || expression.is_empty()
            || !contains_call(expression)
            || contains_braces(expression)
            || self.opaque_callee(expression)
        {
            return None;
        }
        let texts = expression
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && descriptor_custody::value_carries_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        if !self.list_frames.is_empty() && self.list_iteration_refusal(&texts).is_some() {
            return None;
        }
        let first_line = expression.first()?.line;
        let decisions = crate::consultation_decisions::Decisions::new();
        let (callee, call_texts, plan) = {
            let index = self.typed_positions_index()?;
            let never_bound = |name: &str| self.position_never_bound(name);
            let reading = index.call_in_subscript_index_return(
                &texts,
                first_line,
                &never_bound,
                Some(&decisions),
            );
            decisions.record_places(
                &self.typed_path_function,
                first_line,
                &texts,
                "return-subscript-call",
                reading.is_some(),
            );
            let reading = reading?;
            let call_texts = index.node_tokens(reading.call_node)?;
            (reading.callee, call_texts, reading.plan)
        };
        let consultations = qcore_schemas::contract_consultation::ConsultationScope::enter();
        let contract = self.contracts.contract(&callee)?;
        let return_none = contract.result == ResourceReturnMode::None;
        let all_borrowed = contract
            .parameters
            .iter()
            .all(|mode| matches!(mode, ResourceParameterMode::Borrowed));
        let custody_neutral = !contract.has_container_effect()
            && contract.counted_users.is_empty()
            && contract.interior_limited.is_empty()
            && self.contracts.retaining_contract(&callee).is_none()
            && self.contracts.relational_contract(&callee).is_none()
            && self.contracts.quant_variant_contract(&callee).is_none()
            && review_hold::held_callee(&callee).is_none()
            && pin_hold::held_callee(&callee).is_none()
            && refuted_contract::held_callee(&callee).is_none()
            && super::caller_frame_hold::held_callee(&callee).is_none()
            && super::conflict_hold::held_callee(&callee).is_none();
        if decide(
            self.return_facts.scalar_result,
            true,
            true,
            true,
            return_none,
            all_borrowed,
            custody_neutral,
        ) != Decision::Admit
        {
            return None;
        }
        let start = (0..expression.len()).find(|&start| {
            expression.len() - start >= call_texts.len()
                && expression[start..start + call_texts.len()]
                    .iter()
                    .zip(&call_texts)
                    .all(|(token, text)| token.text == *text)
        })?;
        let call_tokens = &expression[start..start + call_texts.len()];
        let saved = self.probe_state();
        let instruction = self.classify_simple(call_tokens);
        let accepted = |call: &LegacyInstruction| {
            matches!(
                call,
                LegacyInstruction::ContractCall {
                    function,
                    destination: None,
                    contract,
                    produced_sites,
                    aggregate_consumed,
                    aggregate_addresses,
                    nested,
                    ..
                } if function == &callee
                    && contract.result == ResourceReturnMode::None
                    && produced_sites.is_empty()
                    && aggregate_consumed.is_empty()
                    && aggregate_addresses.is_empty()
                    && nested.is_empty()
                    && is_identity_call(call)
            )
        };
        let lowered_call = if accepted(&instruction) {
            Some(vec![instruction])
        } else if is_gate_refusal(&instruction) {
            self.call_argument_access(call_tokens, &instruction)
                .filter(|sequence| {
                    sequence.last().is_some_and(accepted)
                        && sequence[..sequence.len() - 1].iter().all(is_identity_read)
                })
        } else {
            None
        };
        let Some(lowered_call) = lowered_call else {
            self.restore_probe_state(&saved);
            return None;
        };
        let read = LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .scalar
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.scalar.bases,
            destination: None,
            frame: None,
            chains: plan.chains,
            borrowed_destination: false,
            readback: None,
        };
        let mut statements = lowered_call
            .into_iter()
            .map(|instr| Statement::Instruction(instr, line))
            .collect::<Vec<_>>();
        statements.push(Statement::Return {
            line,
            writes: self.expression_writes(expression),
            expression_supported: true,
            returned_place: None,
            returned_evaluation: Some(Box::new(read)),
            returned_evaluation_escapes: false,
            returns_null_constant: false,
        });
        consultations.commit();
        Some(Statement::Block(statements))
    }
}
