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

//! Card **FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE** (gateway rule 41
//! amended): the parser hook of
//! [`crate::protected_pointee_step::statement_member_write`].
//!
//! `((p)->f = v);` is the statement `(p)->f = v;` (C11 6.5.1p5, 6.8.3p2). The
//! formal-mutation gate refuses it, taking the `=` inside parentheses for a
//! write of `p`. Asked after rule 41's statement forms, only for that refusal,
//! the hook drops the enclosing pairs and lowers the statement through every
//! route of the unparenthesised spelling, the gate included. If that lowering
//! refuses, the parser state is handed back and the gate's own refusal stays,
//! byte for byte.

use super::{LegacyInstruction, Parser, Statement, Token};
use crate::protected_pointee_step::{member_write_candidate, statement_member_write};

impl Parser<'_> {
    pub(super) fn parenthesised_member_write(
        &mut self,
        tokens: &[Token],
        line: usize,
        origin: Option<usize>,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        if description != super::FORMAL_MUTATION_REFUSAL
            || !crate::gateway_rules::enabled(super::scalar_statement_forms::RULE)
        {
            return None;
        }
        let ([first, .., last], index) = (tokens, self.typed_positions_index()?) else {
            return None;
        };
        if first.text != "(" || last.text != ")" {
            return None;
        }
        let texts = tokens.iter().map(|t| t.text.as_str()).collect::<Vec<_>>();
        let node = Self::elaboration_node(index, first.line, &texts, &member_write_candidate)?;
        let never_bound = |name: &str| self.joined_never_bound(name);
        let reader = index.reader(&never_bound);
        let pairs = statement_member_write(
            node,
            &texts,
            index.function.as_ref(),
            &self.protected_formals,
            &|node| reader.scalar(node),
        )?;
        let inner = &tokens[pairs..tokens.len() - pairs];
        if self.hides_a_declared_member(inner) {
            return None;
        }
        let before = self.probe_state();
        self.match_in_parentheses(true);
        let lowered = self.expression_statement(inner, line, origin.map(|at| at + pairs));
        self.match_in_parentheses(false);
        if super::cast_semantics_route::refuses(&lowered) {
            self.restore_probe_state(&before);
            return None;
        }
        Some(lowered)
    }

    /// Whether the statement index matches a statement to the assignment
    /// inside its parentheses.
    fn match_in_parentheses(&self, on: bool) {
        if let Some(index) = self.typed_positions_index() {
            index.in_parentheses.set(on);
        }
    }

    /// Whether `inner` is a store the token readers of declared members see
    /// only without the parentheses of its base. Rule 38c's cell step and the
    /// counted-user pass (rule 5f) read `P->F`; a macro spells it `(P)->F`, so
    /// admitting it would drop the protocol step or the counter write.
    fn hides_a_declared_member(&self, inner: &[Token]) -> bool {
        let [open, base, close, minus, arrow, member, ..] = inner else {
            return false;
        };
        if [open, close, minus, arrow].map(|token| token.text.as_str()) != ["(", ")", "-", ">"] {
            return false;
        }
        let plain = std::iter::once(base)
            .chain(&inner[3..])
            .cloned()
            .collect::<Vec<_>>();
        super::counted_users::declared_counters(self.contracts).contains(&member.text)
            || (self.cell_statement_step(&plain).is_some()
                && self.cell_statement_step(inner).is_none())
    }
}
