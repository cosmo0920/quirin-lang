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

//! Card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (rules 70, 38k): the parser's
//! adapter reading a same-unit rule-70 setter call `set(ctx, p)` handed the
//! caller's own allocation as rule 38k's hand-off store `ctx->m = p`.
//!
//! Asked immediately after [`Parser::member_handoff_statement`] for a direct
//! `ContractCall` with a derived rule-70 retention summary whose body
//! consists solely of its unconditional retained stores and whose every
//! formal is `Borrowed` with a `None` result.
//!
//! Every failing condition returns `None`, leaving the statement as the
//! original rule-12t retaining `ContractCall` (fail-closed). When admitted,
//! each retained store lowers to rule 38k's `PointerStore` (value class
//! [`crate::member_handoff::HANDOFF`]) with the original `ContractCall` as
//! its fallback, so rule 38k's flow checks (owner untracked, old value
//! unbound, H3 `value_live_owed`), `mes_caller_slot` premise carriage and
//! enforcement, and summary withholding all apply identically to a direct
//! store.

use std::collections::BTreeSet;

use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};
use serde_json::Value;

use super::{
    LegacyInstruction, Parser, Statement, Token, contains_braces,
    member_handoff_route::{direct_callee, held, lexical_value, peel_value},
    return_call_access::is_gate_refusal,
    strip_parentheses,
};
use crate::indirect_chain_access::AccessChain;
use crate::member_handoff::{self as handoff_rule, Facts as HandoffFacts, Reason, ValueKind};
use crate::setter_handoff::{self as rule, Facts as SetterFacts};
use crate::typed_access_path::{is_pointer_type, qual};
use crate::typed_c_ast::{children, kind};
use crate::typed_field_access::is_name;

/// Peel parentheses and rvalue/no-op implicit casts on a root argument
/// (`ParmVarDecl` of pointer type). Never peels a `BitCast`.
fn peel_root_formal(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" => match node["castKind"].as_str() {
                Some("LValueToRValue" | "NoOp") => {}
                _ => return None,
            },
            _ => return Some(node),
        }
        node = children(node).first()?;
    }
}

/// One admitted store lowered from a setter call's path retention.
struct LoweredStore {
    base: String,
    spelled: String,
    chain: AccessChain,
    read: LegacyInstruction,
    value_name: String,
    callee_tokens: Option<(usize, usize)>,
}

impl Parser<'_> {
    /// Card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (rules 70, 38k): lower a
    /// standalone call `set(ctx, p)` to a pure same-unit rule-70 setter into
    /// rule 38k's hand-off store(s), or `None` to keep the original retaining
    /// call.
    pub(super) fn setter_handoff_statement(
        &mut self,
        tokens: &[Token],
        line: usize,
        origin: Option<usize>,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let LegacyInstruction::ContractCall {
            function,
            destination: None,
            retention: Some(_),
            ..
        } = instruction
        else {
            return None;
        };
        if contains_braces(tokens) || held(function) {
            return None;
        }
        let origin = origin?;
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
        // The run must be the stream's own tokens at `origin`.
        if self
            .tokens
            .get(origin..origin + tokens.len())
            .is_none_or(|run| run.iter().zip(&texts).any(|(t, text)| t.text != *text))
        {
            return None;
        }
        // Standalone direct call `callee(arg0, arg1, ...)`.
        if texts.first().copied() != Some(function.as_str())
            || texts.get(1) != Some(&"(")
            || handoff_rule::matching(&texts, 1, "(", ")") != Some(texts.len() - 1)
        {
            return None;
        }
        let decl = self.contracts.retaining_contract(function)?.clone();
        let all_borrowed = decl.contract.result == ResourceReturnMode::None
            && decl
                .contract
                .parameters
                .iter()
                .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
            && decl.contract.container_effects.is_empty();
        let derived_rule70 = !decl.path_retentions.is_empty()
            && decl.path_retentions.len() == decl.overwritten_paths.len();
        if !derived_rule70 || !all_borrowed || !decl.pure_retention_setter {
            return None;
        }
        let spans = super::call_argument_spans(&texts, 0)?;
        if spans.len() != decl.contract.parameters.len() {
            return None;
        }
        // Fused body tokens, as in `member_handoff_reading`.
        let caller = self.typed_path_function.clone();
        let (body_start, _) = super::find_function_body(self.tokens, &caller)?;
        let body_end = super::matching(self.tokens, body_start, "{", "}")?;
        if origin <= body_start || origin + texts.len() >= body_end {
            return None;
        }
        let raw = self.tokens[body_start + 1..body_end]
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let fused = crate::legacy_c::container_publication::fuse(&raw);
        let body = fused
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>();
        let at = |raw_index: usize| {
            fused
                .iter()
                .position(|(_, original)| *original == raw_index)
        };
        let relative = origin - body_start - 1;
        let call_at = at(relative)?;
        let store_end = at(relative + texts.len())?;
        if body.get(store_end) != Some(&";") {
            return None;
        }
        let not_in_loop = handoff_rule::loop_ranges(&body).is_some_and(|ranges| {
            !ranges
                .iter()
                .any(|&(open, close)| open <= call_at && call_at <= close)
        });
        let calls_borrowed = handoff_rule::calls_after(&body, store_end)
            .iter()
            .all(|callee| {
                !held(callee)
                    && self.contracts.contract(callee).is_some_and(|contract| {
                        contract
                            .parameters
                            .iter()
                            .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
                            && contract.container_effects.is_empty()
                    })
            });
        // Clang AST of the call statement.
        let index = self.typed_positions_index()?;
        self.typed_place_origin.set(Some((origin, tokens.len())));
        let occurrence =
            || crate::typed_place::occurrence(self.tokens, self.typed_place_origin.get(), tokens);
        let node = index.statement_node(&texts, line, &occurrence);
        self.typed_place_origin.set(None);
        let node = node?;
        if kind(node) != "CallExpr" || direct_callee(node) != Some(function.as_str()) {
            return None;
        }
        let call_children = children(node);
        if call_children.len() != 1 + decl.contract.parameters.len() {
            return None;
        }

        let mut stores = Vec::with_capacity(decl.path_retentions.len());
        let mut seen_places = BTreeSet::new();
        let mut seen_locals = BTreeSet::new();
        let mut call_values = 0usize;

        for retention in &decl.path_retentions {
            let &(root_start, root_end) = spans.get(retention.root)?;
            let &(val_start, val_end) = spans.get(retention.retained)?;
            let root_slice = strip_parentheses(&texts[root_start..root_end]);
            let [base] = root_slice else {
                return None;
            };
            if !is_name(base) || retention.fields.is_empty() {
                return None;
            }
            let (value_offset, is_call, value_name) = lexical_value(&texts[val_start..val_end])?;
            if is_call {
                call_values += 1;
                if call_values > 1 {
                    return None;
                }
            }
            let spelled = format!("{base}->{}", retention.fields.join("."));
            if !seen_places.insert(spelled.clone()) {
                return None;
            }
            if !is_call && !seen_locals.insert(value_name.to_owned()) {
                return None;
            }

            // Classify value kind from contracts in force.
            let value_kind = if is_call {
                if held(value_name) {
                    return None;
                }
                match self.contracts.contract(value_name).map(|c| c.result) {
                    Some(ResourceReturnMode::Owned { .. }) => ValueKind::OwnedResult,
                    Some(ResourceReturnMode::Reallocated { nullable, .. }) => {
                        if nullable {
                            return None;
                        }
                        ValueKind::Reallocated
                    }
                    _ => ValueKind::Other,
                }
            } else if self.formal_parameters.contains(value_name) {
                ValueKind::Other
            } else {
                ValueKind::LocalAcquisition
            };

            let formal_param = self.formal_parameters.contains(*base);
            let root_arg_node = call_children.get(1 + retention.root)?;
            let root_decl = peel_root_formal(root_arg_node);
            let formal_root = formal_param
                && root_decl.is_some_and(|n| {
                    kind(n) == "DeclRefExpr"
                        && n["referencedDecl"]["kind"].as_str() == Some("ParmVarDecl")
                        && n["referencedDecl"]["name"].as_str() == Some(*base)
                        && qual(n).is_some_and(is_pointer_type)
                });

            let val_arg_node = call_children.get(1 + retention.retained)?;
            let (bare, pointer_casts) = peel_value(val_arg_node);
            let value_matches = match (value_kind, kind(bare)) {
                (ValueKind::OwnedResult | ValueKind::Reallocated, "CallExpr") => {
                    direct_callee(bare) == Some(value_name)
                }
                (ValueKind::LocalAcquisition, "DeclRefExpr") => {
                    let d = &bare["referencedDecl"];
                    d["kind"].as_str() == Some("VarDecl")
                        && d["name"].as_str() == Some(value_name)
                        && qual(bare).is_some_and(is_pointer_type)
                }
                _ => false,
            };
            let value = if value_matches {
                value_kind
            } else {
                ValueKind::Other
            };
            let pointer_casts = pointer_casts && qual(val_arg_node).is_some_and(is_pointer_type);

            let root_raw = relative
                + root_start
                + texts[root_start..root_end]
                    .iter()
                    .position(|t| *t == *base)?;
            let store_base = at(root_raw)?;
            let place_answer = handoff_rule::place_and_formal(
                &body,
                base,
                &retention.fields,
                store_base,
                store_end,
            );
            let local_kept = match value {
                ValueKind::LocalAcquisition => {
                    let val_raw = relative + val_start + value_offset;
                    let val_index = at(val_raw)?;
                    handoff_rule::local_kept(&body, value_name, val_index, store_end).is_ok()
                }
                _ => true,
            };
            let nothing_released_after = calls_borrowed
                && !handoff_rule::indirect_after(&body, base, store_end)
                && place_answer != Err(Reason::BorrowedUseAfter);

            let facts = SetterFacts {
                derived_rule70,
                all_borrowed,
                body_only_retained_stores: decl.pure_retention_setter,
                handoff: HandoffFacts {
                    value,
                    nonnull_clause: value == ValueKind::Reallocated,
                    pointer_casts,
                    formal_root,
                    place_shape: !retention.fields.is_empty(),
                    formal_kept: self.caller_formals.contains(*base),
                    not_in_loop,
                    place_only_at_store: place_answer != Err(Reason::PlaceUsed),
                    local_kept,
                    nothing_released_after,
                    // Decided on the flow (`legacy_member_handoff::transfer`).
                    untracked_owner: true,
                    old_value_unbound: true,
                    value_live_owed: true,
                },
            };
            if let Err(reason) = rule::decide(&facts) {
                if let rule::Reason::Handoff(h_reason) = reason {
                    handoff_rule::record(&self.typed_path_function, line, &spelled, Err(h_reason));
                }
                return None;
            }

            let base_owned = (*base).to_owned();
            let chain = AccessChain {
                root: base_owned.clone(),
                dereferenced_root: true,
                root_never_bound: self.joined_never_bound(&base_owned),
                root_bound_untracked: false,
                root_untracked_only: false,
                links: Vec::new(),
                member: retention.fields.join("."),
            };
            let read = LegacyInstruction::IndirectScalarAccess {
                typed_alternative: None,
                alias_reads: self.read_alias(Some(&base_owned)).into_iter().collect(),
                bases: Vec::new(),
                destination: None,
                frame: None,
                chains: vec![chain.clone()],
                borrowed_destination: false,
                readback: None,
            };
            let callee_tokens = if is_call {
                let start = val_start + value_offset;
                let close = handoff_rule::matching(
                    texts.get(start + 1..).unwrap_or_default(),
                    0,
                    "(",
                    ")",
                )?;
                Some((start, start + 2 + close))
            } else {
                None
            };
            stores.push(LoweredStore {
                base: base_owned,
                spelled,
                chain,
                read,
                value_name: value_name.to_owned(),
                callee_tokens,
            });
        }

        let saved = self.probe_state();
        let mut lowered = Vec::new();
        for store in stores {
            let (sequence, stored, name) = match store.callee_tokens {
                Some((start, end)) => {
                    let mut synthetic = vec![
                        Token {
                            text: handoff_rule::VALUE_NAME.to_owned(),
                            line,
                            separated_sign: false,
                            offset: None,
                        },
                        Token {
                            text: "=".to_owned(),
                            line,
                            separated_sign: false,
                            offset: None,
                        },
                    ];
                    synthetic.extend_from_slice(&tokens[start..end]);
                    let classified = self.classify_simple(&synthetic);
                    let mut sequence = match classified {
                        LegacyInstruction::ContractCall { .. } => vec![classified],
                        ref refused if is_gate_refusal(refused) => self
                            .call_argument_access(&synthetic, refused)
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    let call = sequence.pop();
                    let admitted = matches!(
                        &call,
                        Some(LegacyInstruction::ContractCall {
                            function,
                            destination,
                            contract,
                            container,
                            retention,
                            ..
                        }) if *function == store.value_name
                            && destination.as_deref() == Some(handoff_rule::VALUE_NAME)
                            && matches!(contract.result, ResourceReturnMode::Owned { .. })
                            && container.is_none()
                            && retention.is_none()
                    );
                    let Some(call) = call.filter(|_| admitted) else {
                        self.restore_probe_state(&saved);
                        handoff_rule::record(
                            &self.typed_path_function,
                            line,
                            &store.spelled,
                            Err(Reason::ValueShape),
                        );
                        return None;
                    };
                    (sequence, call, handoff_rule::VALUE_NAME.to_owned())
                }
                None => (Vec::new(), LegacyInstruction::NoOp, store.value_name),
            };
            handoff_rule::record(&self.typed_path_function, line, &store.spelled, Ok(()));
            lowered.push(store.read);
            lowered.extend(sequence);
            lowered.push(LegacyInstruction::PointerStore {
                store: crate::pointer_store::PointerStore {
                    root: store.base,
                    place: store.spelled,
                    owner: Some(store.chain),
                    value: handoff_rule::HANDOFF,
                    name: Some(name),
                },
                access: Box::new(stored),
                fallback: Box::new(instruction.clone()),
            });
        }
        Some(Statement::Block(
            lowered
                .into_iter()
                .map(|instruction| Statement::Instruction(instruction, line))
                .collect(),
        ))
    }
}
