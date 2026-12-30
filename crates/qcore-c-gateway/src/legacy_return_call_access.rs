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

//! Card **CG10-INDIRECT-ACCESS-SOLE-BLOCKERS** (gateway rule 12i): a `return`
//! whose one call's actuals the lexical gate refused is read with rule W44's
//! call-argument access, exactly as the same call as a statement.
//!
//! ## The gap
//!
//! The return position decides `return f(args);` by classifying the synthetic
//! statement `PLACE = f(args)` (card C-GATEWAY-RETURN-CALL-W4) and B01's
//! `return E(f(args))` by classifying the call alone. The lexical gate refuses
//! both as soon as an actual reads memory (`f(p->name)`, `f(&rk->lock)`), and
//! W43-RETURN-EXPRESSION re-attributes the refusal to the return. The statement
//! position reads exactly those actuals with rule W44
//! ([`super::Parser::call_argument_access`]); the return position never asked
//! it. Measured on the base: 19 such leaves on 19 corpus functions, 15 of which
//! carry no other refusal.
//!
//! ## The rule
//!
//! Asked after every older route of the position declined or only
//! re-attributed the gate's refusal (hard invariant 3), for
//!
//! 1. **a whole-call return**: the synthetic `PLACE = f(args)` (the reserved
//!    place unspelled in the stream) refused by the gate, which W44 lowers to
//!    its block (the typed reads over the bases the used actuals dereference,
//!    their second obligation, then the call) whose call is a contracted call
//!    into exactly `PLACE` with a result the return position already accepts
//!    (`escapes_only_fresh_custody`; a derived result only in the CFG a derived
//!    summary is validated on). The return is then the existing pair
//!    `PLACE = f(args); return PLACE;`, with the reads before the call;
//! 2. **B01's one call in a scalar expression**: an externally declared callee
//!    whose call is the expression's only unconditional call and whose
//!    surrounding operands are scalar, the call refused by the gate, which W44
//!    lowers to a block whose call is a contracted call with no destination and
//!    a `None` result. The return then escapes nothing.
//!
//! Card **FQ-82** (`W48-RETURN-CALL-DECAYED-MEMBER`, rule 12i amended) adds
//! a third form, extended by card **RETURN-CAST-CALL-OWNED-RESULT-ACTUALS**:
//!
//! 3. **family K's cast of a whole call**: `return (T1) … (Tn) f(args);`
//!    (`legacy_return_family::cast_call` with at least one cast: every `Ti` a
//!    type name the reader resolves, possibly parenthesised, no actual hiding
//!    a place), an externally declared callee, the synthetic `PLACE = f(args)`
//!    refused by the gate, which W44 lowers to a block whose call is a
//!    contracted call into exactly `PLACE` with:
//!    - a `None` result (carries no custody whatever the casts convert it to,
//!      so the exit escapes nothing), or
//!    - an `Owned` result when family K's pointer-conversion premises hold —
//!      every cast targets a pointer type and the unit's own declaration of
//!      `f` returns an object pointer
//!      (`declared_abi::declares_object_pointer_result`) — so the pointer
//!      conversion designates the same object (C11 6.3.2.3p7) and the exit
//!      escapes exactly the fresh site the call produced into `PLACE`.
//!
//!    An `Owned` result under an integer cast or without a declared
//!    object-pointer result, and every reallocated, derived or removed result
//!    under a cast, keep the refusal.
//!
//! The reads precede the call because C evaluates every actual before the
//! call (C11 6.5.2.2p10), and the call precedes the return's exit because the
//! value returned is the call's. Every premise of W44 holds unchanged (an
//! actual at a custody-taking position, an uncontracted callee, an
//! unrecognised actual or a declined probe keeps the refusal byte for byte),
//! and so does the return position's acceptance (a reallocated result stays
//! refused). A declined probe restores the site and element counters, so a
//! refusal is observationally the old one.
//!
//! The Lean model is `QCore.ReturnCallActuals`.

use qcore_schemas::contract::ResourceReturnMode;

use super::{
    LegacyInstruction, Parser, Statement, Token, canonical_place, find_function_body, return_call,
};

/// Rule 12i's decision for one refused `return`, as recorded in parity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// `return f(args);`
    WholeCall,
    /// `return E(f(args));` with `E` scalar (B01).
    ScalarCall,
    /// Card CG10-READER-GAPS (rule 71a): `return f((T *)p->m);` read as its
    /// uncast call.
    Uncast,
    /// Card FQ-82: `return (T) f(args);`, family K's cast of a whole call,
    /// read as B01's form with the casts as its scalar context.
    CastCall,
}

impl Form {
    fn code(self) -> &'static str {
        match self {
            Self::WholeCall => "whole-call",
            Self::ScalarCall => "scalar-call",
            Self::Uncast => "uncast-whole-call",
            Self::CastCall => "cast-call",
        }
    }
}

/// The class of a contracted call's result, as [`accepts`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResultClass {
    None,
    Owned,
    Reallocated,
    Derived,
    Removed,
    ArenaOrOwned,
}

impl ResultClass {
    pub(super) fn of(result: ResourceReturnMode) -> Self {
        match result {
            ResourceReturnMode::None => Self::None,
            ResourceReturnMode::Owned { .. } => Self::Owned,
            ResourceReturnMode::Reallocated { .. } => Self::Reallocated,
            ResourceReturnMode::Derived { .. } => Self::Derived,
            ResourceReturnMode::Removed { .. } => Self::Removed,
            ResourceReturnMode::ArenaOrOwned { .. } => Self::ArenaOrOwned,
        }
    }
}

/// The return position's acceptance of the lowered call's result, per form
/// (`QCore.ReturnCallActuals.acceptsClass`, bound by
/// `tests/vectors/return_call_actuals.vectors.json`). A whole call (and rule
/// 71a's uncast whole call) takes what `escapes_only_fresh_custody` takes,
/// and a derived result only in the CFG a derived summary is validated on;
/// B01's scalar form takes only a `None` result; the cast form takes a `None`
/// result, or an `Owned` result when every cast targets a pointer type and
/// the unit declares the callee to return an object pointer (family K's
/// pointer-conversion premise).
pub(super) fn accepts(
    form: Form,
    result: ResultClass,
    admit_derived: bool,
    all_pointer_casts: bool,
    object_pointer_decl: bool,
) -> bool {
    match form {
        Form::WholeCall | Form::Uncast => {
            matches!(result, ResultClass::None | ResultClass::Owned)
                || (admit_derived && result == ResultClass::Derived)
        }
        Form::ScalarCall => result == ResultClass::None,
        Form::CastCall => match result {
            ResultClass::None => true,
            ResultClass::Owned => all_pointer_casts && object_pointer_decl,
            ResultClass::Reallocated
            | ResultClass::Derived
            | ResultClass::Removed
            | ResultClass::ArenaOrOwned => false,
        },
    }
}

/// Whether `instruction` is exactly the lexical gate's access refusal.
pub(super) fn is_gate_refusal(instruction: &LegacyInstruction) -> bool {
    matches!(instruction, LegacyInstruction::Unknown { description, .. }
        if description == super::call_argument_access::GATE_REFUSAL)
}

impl Parser<'_> {
    /// Rule 12i: the block a refused `return` lowers to, or `None` (the
    /// refusal stands and every counter is as before).
    pub(super) fn return_call_argument_access(
        &mut self,
        expression: &[Token],
        line: usize,
    ) -> Option<Statement> {
        if self.opaque_callee(expression)
            || !return_call::place_is_unspelled(self.tokens, return_call::RETURN_RESULT_PLACE)
        {
            return None;
        }
        let texts = expression
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        // Card GAPO-RETURN-CORRECTNESS (rule 15z): W44's re-classification
        // is not asked rule 12h's H-U0, so a returned call whose actual is an
        // identity-preserving cast of a place is never read as spelled. Card
        // CG10-READER-GAPS (rule 71a): a whole-call return is read as its
        // uncast call, every such view removed; anything else keeps the
        // refusal.
        if return_call::whole_expression_call(expression, &texts).is_some() {
            let uncast = if self.returned_call_hides_a_place(expression) {
                Some(self.uncast_returned_views(expression)?)
            } else {
                None
            };
            let mut synthetic = Vec::with_capacity(expression.len() + 2);
            synthetic.extend(return_call::assignment_prefix(line));
            synthetic.extend_from_slice(uncast.as_deref().unwrap_or(expression));
            let _transparent = uncast
                .is_some()
                .then(crate::return_cast_view::Transparent::enter);
            let admit_derived = self.admit_derived_returns;
            let accept = |instruction: &LegacyInstruction| {
                matches!(instruction, LegacyInstruction::ContractCall {
                    destination: Some(destination),
                    contract,
                    ..
                } if destination == return_call::RETURN_RESULT_PLACE
                    && accepts(
                        Form::WholeCall,
                        ResultClass::of(contract.result),
                        admit_derived,
                        false,
                        false,
                    ))
            };
            // Rule 71a: the uncast call is decided as W4's whole-call return
            // decides an uncast spelling (its own classification), else as
            // rule 12i (W44's block).
            let accepted = if uncast.is_some() {
                self.lowered_uncast_call(&synthetic, accept)
            } else {
                self.lowered_call(&synthetic, accept)
            };
            let form = if uncast.is_some() {
                Form::Uncast
            } else {
                Form::WholeCall
            };
            self.record_return_call_access(&texts, line, form, accepted.is_some());
            let (reads, call) = accepted?;
            return Some(self.lowered_return(expression, &texts, line, reads, call, true));
        }
        // Card FQ-82 / RETURN-CAST-CALL-OWNED-RESULT-ACTUALS: family K's cast
        // of a whole call. A `None` result escapes nothing; an `Owned` result
        // requires every cast to target a pointer type and the unit to declare
        // the callee returning an object pointer, escaping exactly the fresh
        // site produced into `RETURN_RESULT_PLACE`.
        if let Some(shape) = self.family_k_cast_call(&texts) {
            let (call_index, call_end) = shape.call;
            let callee = texts[call_index];
            if find_function_body(self.tokens, callee).is_some()
                || self.returned_call_hides_a_place(&expression[call_index..call_end])
            {
                return None;
            }
            let all_pointer_casts = shape.pointer_targets.iter().all(|pointer| *pointer);
            let object_pointer_decl = all_pointer_casts && {
                let unit_texts = self
                    .tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                super::declared_abi::declares_object_pointer_result(&unit_texts, callee)
            };
            let mut synthetic = Vec::with_capacity(call_end - call_index + 2);
            synthetic.extend(return_call::assignment_prefix(line));
            synthetic.extend_from_slice(&expression[call_index..call_end]);
            let accepted = self.lowered_call(&synthetic, |instruction| {
                matches!(instruction, LegacyInstruction::ContractCall {
                    destination: Some(destination),
                    contract,
                    ..
                } if destination == return_call::RETURN_RESULT_PLACE
                    && accepts(
                        Form::CastCall,
                        ResultClass::of(contract.result),
                        false,
                        all_pointer_casts,
                        object_pointer_decl,
                    ))
            });
            self.record_return_call_access(&texts, line, Form::CastCall, accepted.is_some());
            let (reads, call) = accepted?;
            let escapes = matches!(
                &call,
                LegacyInstruction::ContractCall { contract, .. }
                    if matches!(contract.result, ResourceReturnMode::Owned { .. })
            );
            return Some(self.lowered_return(expression, &texts, line, reads, call, escapes));
        }
        if self.returned_call_hides_a_place(expression) {
            return None;
        }
        let (call_index, call_end) =
            crate::legacy_condition_call::unconditional_call_token_span(expression)?;
        let externally_declared = find_function_body(self.tokens, texts[call_index]).is_none();
        let outside = texts[..call_index]
            .iter()
            .chain(texts[call_end..].iter())
            .copied()
            .collect::<Vec<_>>();
        if !externally_declared
            || !crate::typed_field_access::is_scalar_operand_expression(
                &outside,
                &self.typed_model,
                &self.typed_types,
            )
        {
            return None;
        }
        let accepted = self.lowered_call(&expression[call_index..call_end], |instruction| {
            matches!(instruction, LegacyInstruction::ContractCall {
                destination: None,
                contract,
                ..
            } if accepts(
                Form::ScalarCall,
                ResultClass::of(contract.result),
                false,
                false,
                false,
            ))
        });
        self.record_return_call_access(&texts, line, Form::ScalarCall, accepted.is_some());
        let (reads, call) = accepted?;
        Some(self.lowered_return(expression, &texts, line, reads, call, false))
    }

    /// Classify `tokens`; when the gate refused it, ask rule W44 and accept
    /// its block only when its call satisfies `accept`. Every counter is
    /// restored otherwise.
    fn lowered_call(
        &mut self,
        tokens: &[Token],
        accept: impl Fn(&LegacyInstruction) -> bool,
    ) -> Option<(Vec<LegacyInstruction>, LegacyInstruction)> {
        let saved = self.probe_state();
        let instruction = self.classify_simple(tokens);
        let lowered = is_gate_refusal(&instruction)
            .then(|| self.call_argument_access(tokens, &instruction))
            .flatten()
            .and_then(|mut sequence| {
                let call = sequence.pop()?;
                accept(&call).then_some((sequence, call))
            });
        if lowered.is_none() {
            self.restore_probe_state(&saved);
        }
        lowered
    }

    /// Card CG10-READER-GAPS (rule 71a): the uncast call `tokens` admitted by
    /// its own classification under `accept` (as W4's whole-call return
    /// admits an uncast spelling), else by [`Self::lowered_call`]. Every
    /// counter is restored when neither admits it.
    fn lowered_uncast_call(
        &mut self,
        tokens: &[Token],
        accept: impl Fn(&LegacyInstruction) -> bool,
    ) -> Option<(Vec<LegacyInstruction>, LegacyInstruction)> {
        let saved = self.probe_state();
        let instruction = self.classify_simple(tokens);
        if accept(&instruction) {
            return Some((Vec::new(), instruction));
        }
        self.restore_probe_state(&saved);
        self.lowered_call(tokens, accept)
    }

    /// The reads, then the existing return of the call's value.
    fn lowered_return(
        &self,
        expression: &[Token],
        texts: &[&str],
        line: usize,
        reads: Vec<LegacyInstruction>,
        call: LegacyInstruction,
        escapes: bool,
    ) -> Statement {
        let mut block = reads
            .into_iter()
            .map(|instruction| Statement::Instruction(instruction, line))
            .collect::<Vec<_>>();
        block.push(Statement::Return {
            line,
            writes: self.expression_writes(expression),
            expression_supported: false,
            returned_place: canonical_place(texts),
            returned_evaluation: Some(Box::new(call)),
            returned_evaluation_escapes: escapes,
            returns_null_constant: false,
        });
        Statement::Block(block)
    }

    /// Parity only: one row per consultation.
    fn record_return_call_access(&self, texts: &[&str], line: usize, form: Form, admitted: bool) {
        if !crate::typed_access_path::parity_enabled() {
            return;
        }
        crate::typed_access_path::record_row(serde_json::json!({
            "function": self.typed_path_function,
            "line": line,
            "texts": texts,
            "position": "return-call-access",
            "rule": "12i",
            "form": form.code(),
            "old_route": "old_refusal",
            "old_admitted": false,
            "new_admitted": admitted,
            "disagreement": admitted,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, ResultClass, accepts};

    fn result(code: &str) -> ResultClass {
        match code {
            "none" => ResultClass::None,
            "owned" => ResultClass::Owned,
            "reallocated" => ResultClass::Reallocated,
            "derived" => ResultClass::Derived,
            "removed" => ResultClass::Removed,
            other => panic!("unknown ResultClass `{other}`"),
        }
    }

    /// Card FQ-82 / RETURN-CAST-CALL-OWNED-RESULT-ACTUALS: the shared decision
    /// vectors bind [`accepts`] to `QCore.ReturnCallActuals.acceptsClass`. Rule
    /// 71a's uncast whole call is read as the whole call, so every whole-call
    /// row binds it too.
    #[test]
    fn return_call_actuals_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/return_call_actuals.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "accepts",
            |row| {
                let result = result(row.str("result"));
                let admit_derived = row.bool("admit_derived");
                let all_pointer_casts = row.bool("all_pointer_casts");
                let object_pointer_decl = row.bool("object_pointer_decl");
                match row.str("form") {
                    "wholeCall" => {
                        let whole = accepts(
                            Form::WholeCall,
                            result,
                            admit_derived,
                            all_pointer_casts,
                            object_pointer_decl,
                        );
                        assert_eq!(
                            whole,
                            accepts(
                                Form::Uncast,
                                result,
                                admit_derived,
                                all_pointer_casts,
                                object_pointer_decl,
                            )
                        );
                        whole
                    }
                    "scalarCall" => accepts(
                        Form::ScalarCall,
                        result,
                        admit_derived,
                        all_pointer_casts,
                        object_pointer_decl,
                    ),
                    "castCall" => accepts(
                        Form::CastCall,
                        result,
                        admit_derived,
                        all_pointer_casts,
                        object_pointer_decl,
                    ),
                    other => panic!("unknown Form `{other}`"),
                }
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 120);
        harness.finish();
    }
}
