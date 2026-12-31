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

//! Card **K3-STATIC-RESULT-POINTER-STORES** (gateway rule 10v amended):
//! parser lowering for a pointer-valued sub-object store whose RHS is a direct
//! call to a contracted `ResourceReturnMode::None` callee with borrowed,
//! custody-free actuals (e.g. `rk->rk_conf.sasl.scram_evp = EVP_sha256();`).
//!
//! Lowering emits the verified `ContractCall` (and any borrowed-argument
//! access checks) followed by rule 10v's `LegacyInstruction::PointerStore` of
//! value class `ValueClass::StaticResultCall` (`"static-result-call"`). Every
//! destination, owner, old-value, and const-dropped obligation is enforced by
//! rule 10v's existing flow (`pointer_store_flow::transfer`); any failure falls
//! back to the statement's original refusal byte-for-byte.

use serde_json::Value;

use super::{
    LegacyInstruction, Parser, Statement, TYPED_SCALAR_CONSULTED, Token, contains_braces,
    contains_call, return_call_access::is_gate_refusal,
};
use crate::pointer_store_static_call::{
    CallContractKind, classify_contract, contract_is_static_none, peel_direct_call,
};
use crate::typed_c_ast::{children, kind};

fn pointer_store_sides(node: &Value) -> Option<(&Value, &Value)> {
    match kind(node) {
        "BinaryOperator" if node["opcode"].as_str() == Some("=") => {
            let pair = children(node);
            if pair.len() == 2 && crate::pointer_store::is_pointer_place(&pair[0]) {
                Some((&pair[0], &pair[1]))
            } else {
                None
            }
        }
        "ParenExpr" => crate::pointer_store::parenthesised_store(node),
        _ => None,
    }
}

impl Parser<'_> {
    /// Card **K3-STATIC-RESULT-POINTER-STORES** (rule 10v amended): lower a
    /// refused pointer-valued store `place = callee(args...);` whose RHS is a
    /// custody-free `ResourceReturnMode::None` call into a `Statement::Block`
    /// of `[argument-reads..., ContractCall, PointerStore]`, or return `None`
    /// to keep the original refusal untouched.
    pub(super) fn static_result_pointer_store_statement(
        &mut self,
        tokens: &[Token],
        line: usize,
        origin: Option<usize>,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        if !TYPED_SCALAR_CONSULTED.contains(&description.as_str())
            || !contains_call(tokens)
            || contains_braces(tokens)
        {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && super::descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let first_line = tokens.first()?.line;
        let occurrence_origin = origin.map(|start| (start, tokens.len()));

        // Phase 1: locate the AST node and verify the RHS is a direct call
        // whose contract is strictly `StaticNone`.
        let consultations = qcore_schemas::contract_consultation::ConsultationScope::enter();
        let (callee_name, call_token_texts) = {
            let index = self
                .typed_path_index
                .get_or_init(|| {
                    crate::typed_access_path::StatementIndex::read(&self.typed_path_function)
                })
                .as_ref()?;
            let node = index.statement_node(&texts, first_line, &|| {
                crate::typed_place::occurrence(self.tokens, occurrence_origin, tokens)
            })?;
            let (_, value) = pointer_store_sides(node)?;
            let (call_node, callee) = peel_direct_call(value)?;
            if classify_contract(callee, self.contracts) != CallContractKind::StaticNone {
                return None;
            }
            let call_texts = index.node_tokens(call_node)?;
            (callee.to_owned(), call_texts)
        };

        // Phase 2: classify the call itself so every actual argument keeps its
        // full liveness, non-null, arity, and descriptor obligations.
        let call_tokens = call_token_texts
            .iter()
            .map(|text| Token {
                text: text.clone(),
                line: first_line,
                separated_sign: false,
                offset: None,
            })
            .collect::<Vec<_>>();
        let saved = self.probe_state();
        let classified = self.classify_simple(&call_tokens);
        let mut sequence = match classified {
            LegacyInstruction::ContractCall { .. } => vec![classified],
            ref refused if is_gate_refusal(refused) => self
                .call_argument_access(&call_tokens, refused)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let call_ok = matches!(
            sequence.last(),
            Some(LegacyInstruction::ContractCall {
                function,
                destination: None,
                contract,
                produced_sites,
                aggregate_consumed,
                nested,
                container: None,
                retention: None,
                ..
            }) if function == &callee_name
                && produced_sites.is_empty()
                && aggregate_consumed.is_empty()
                && nested.is_empty()
                && contract_is_static_none(contract, function, self.contracts)
        );
        if !call_ok {
            self.restore_probe_state(&saved);
            return None;
        }

        // Phase 3: run rule 10v's typed reader over the store with the
        // verified call node marked as a `StaticResultCall`.
        let decisions = crate::consultation_decisions::Decisions::new();
        let plan = {
            let index = self.typed_path_index.get()?.as_ref()?;
            let node = index.statement_node(&texts, first_line, &|| {
                crate::typed_place::occurrence(self.tokens, occurrence_origin, tokens)
            })?;
            let (_, value) = pointer_store_sides(node)?;
            let (call_node, _) = peel_direct_call(value)?;
            index.statement_with_static_result_call(
                node,
                call_node,
                |name| self.joined_never_bound(name),
                Some(&decisions),
            )
        };
        decisions.record_places(
            &self.typed_path_function,
            first_line,
            &texts,
            "statement",
            plan.is_some(),
        );
        decisions.record_classifications(&self.typed_path_function, first_line, &texts);
        let Some(plan) = plan else {
            self.restore_probe_state(&saved);
            return None;
        };
        let Some(store_instruction) = self.typed_plan_instruction(tokens, plan, instruction) else {
            self.restore_probe_state(&saved);
            return None;
        };
        if !matches!(
            &store_instruction,
            LegacyInstruction::PointerStore { store, .. } if store.value == "static-result-call"
        ) {
            self.restore_probe_state(&saved);
            return None;
        }
        consultations.commit();
        sequence.push(store_instruction);
        Some(Statement::Block(
            sequence
                .into_iter()
                .map(|inst| Statement::Instruction(inst, line))
                .collect(),
        ))
    }
}
