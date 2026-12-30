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

//! Card **W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS** (gateway rule 12k
//! amended): the Parser side of [`crate::callback_member_attribution`].
//!
//! * [`statement_member_refusal`] is asked by rule 12k's reading
//!   (`legacy_uncontracted_access.rs`) after its own premises held (no
//!   contract in force, no hold, no tracked descriptor read, exactly the
//!   gate's refusal): when the callee's withheld declaration is
//!   borrowed-only with member invocations only and the reading is refused
//!   with rule 12n's own refusal of that callee, that refusal names the leaf.
//! * [`Parser::callback_condition_refusal`] is asked by the `if` arm of
//!   `parse_statement` only where every condition route refused (no
//!   supported expression, no isolated contracted call, no typed read, no
//!   element, null or distinct test, no desugared plan). Its shape is the
//!   B02 condition call's (`condition_call_instruction`): one unconditional
//!   call of a callee with no body in the unit, the residual expression with
//!   the call replaced by `0` supported. The isolated call is classified,
//!   and when the gate refused it, read again with its memory-reading actuals
//!   at `Borrowed` positions (rule 12k's reading). When that is rule 12n's
//!   refusal of a borrowed-only member-invocation declaration, the branch
//!   node is that refusal with the condition's writes, in place of the
//!   generic `unmodeled call, aggregate or indirect access in branch
//!   condition`.
//!
//! Both are readings, never lowerings: every counter is restored and the
//! classified instruction discarded. The node stays `Unknown` with the
//! writes the older refusal carried.

use super::*;
use crate::callback_member_attribution::{Site, attributes, member_only, member_refusal_of};

/// Rule 12k amended, the statement and whole-call return forms: rule 12n's
/// refusal of `callee` when its declaration is borrowed-only with member
/// invocations only and `reading` is that refusal. Rule 12k's own premises
/// (no contract, no hold, no descriptor read) are checked by its caller.
pub(super) fn statement_member_refusal(
    contracts: &ResourceContracts,
    callee: &str,
    reading: Option<&LegacyInstruction>,
) -> Option<String> {
    let Some(LegacyInstruction::Unknown { description, .. }) = reading else {
        return None;
    };
    let site = Site {
        contracted: contracts.contract(callee).is_some()
            || contracts.lifetime_summary(callee).is_some(),
        held: review_hold::held_callee(callee).is_some() || pin_hold::held_callee(callee).is_some(),
        reads_descriptor: false,
        member_only: contracts
            .retaining_contract(callee)
            .is_some_and(member_only),
        member_refused: member_refusal_of(callee, description),
    };
    attributes(site).then(|| description.clone())
}

impl Parser<'_> {
    /// Rule 12k amended, the branch form: the refusal a refused `if`
    /// condition's branch node carries instead of the generic one, with the
    /// condition's writes; `None` keeps the generic refusal.
    pub(super) fn callback_condition_refusal(
        &mut self,
        condition: &[Token],
    ) -> Option<Box<LegacyInstruction>> {
        if self.opaque_callee(condition) || contains_braces(condition) {
            return None;
        }
        let texts = condition
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let (start, end) = crate::legacy_condition_call::unconditional_call_token_span(condition)?;
        let callee = texts[start];
        if find_function_body(self.tokens, callee).is_some()
            || !self
                .contracts
                .retaining_contract(callee)
                .is_some_and(member_only)
        {
            return None;
        }
        if !self.descriptor_names.is_empty()
            && super::descriptor_custody::statement_reads_descriptor(
                &texts[start..end],
                &self.descriptor_names,
            )
            .is_some()
        {
            return None;
        }
        let mut residual = Vec::with_capacity(condition.len() - (end - start) + 1);
        residual.extend_from_slice(&condition[..start]);
        residual.push(Token {
            text: "0".to_owned(),
            line: condition[start].line,
            separated_sign: false,
            offset: None,
        });
        residual.extend_from_slice(&condition[end..]);
        if !self.supported_expression(&residual, ExpressionRole::Decides) {
            return None;
        }
        let call = &condition[start..end];
        let description = self.probe(|parser| {
            let instruction = parser.classify_simple(call);
            let reading = match &instruction {
                LegacyInstruction::Unknown { description, .. }
                    if description == super::call_argument_access::GATE_REFUSAL =>
                {
                    parser.reclassified_with_borrowed_actuals(call)
                }
                _ => Some(instruction),
            };
            super::probe_state::Probe::Decline(statement_member_refusal(
                parser.contracts,
                callee,
                reading.as_ref(),
            ))
        })?;
        Some(Box::new(LegacyInstruction::Unknown {
            description,
            writes: self.expression_writes(condition),
        }))
    }
}
