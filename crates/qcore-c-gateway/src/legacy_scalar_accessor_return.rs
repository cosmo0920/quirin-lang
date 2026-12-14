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

//! FQ-18 (follow-up AG3-ERRNO-RETURN): the parser hook of
//! [`crate::scalar_accessor_return`]. Asked by rule 10u's scalar `return`
//! fallback only after that fallback's single-leaf plan refused, so every
//! return it admitted before is lowered byte for byte as before.

use qcore_schemas::contract::ResourceReturnMode;

use super::{LegacyInstruction, Parser, Token};
use crate::call_instantiation::ResultUse;

impl Parser<'_> {
    /// `return *F();` / `return (*F());` in a scalar-result function: the
    /// complete checked ordinary call of `F`, whose dereferenced scalar is
    /// the returned value. `None` keeps the refusal, with the probe state
    /// restored.
    pub(super) fn scalar_accessor_return(
        &mut self,
        expression: &[Token],
    ) -> Option<Vec<LegacyInstruction>> {
        let texts = expression
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let at = crate::scalar_accessor_return::callee(&texts)?;
        let name = texts[at];
        let contract = self.contracts.contract(name)?.clone();
        if !crate::scalar_accessor_return::eligible(
            self.return_facts.scalar_result,
            super::find_function_body(self.tokens, name).is_none(),
            self.typed_model.scalar_pointer_result(name),
            contract.parameters.is_empty(),
            contract.result == ResourceReturnMode::None,
            !contract.has_container_effect(),
        ) {
            return None;
        }
        self.probe(|parser| {
            let outcome =
                parser.instantiate_call(name, &expression[at..at + 3], None, ResultUse::Tested);
            match outcome {
                Ok(calls)
                    if calls
                        .last()
                        .is_some_and(super::condition_desugar::is_identity_call) =>
                {
                    use crate::reading_site_evidence::{Capture, Route, Span};
                    if name == "__errno_location" {
                        crate::reading_site_evidence::capture(Capture {
                            function: &parser.typed_path_function,
                            declaration: name,
                            route: Route::ScalarReturn,
                            full: parser.tokens,
                            statement: expression,
                            call: Span {
                                start: at,
                                end: at + 3,
                            },
                            outer_argument: None,
                            siblings: Vec::new(),
                            contract: &contract,
                            environment: parser.contracts,
                            checked_predicates: [
                                "exact-zero-argument-scalar-return",
                                "scalar-result-function",
                                "external-no-local-body",
                                "single-level-scalar-pointer-declaration",
                                "declared-empty-parameters",
                                "declared-no-result-or-container-effect",
                                "ordinary-instantiation-succeeded",
                                "instantiated-identity-call",
                            ]
                            .into_iter()
                            .map(|id| (id.to_owned(), true))
                            .collect(),
                        });
                    }
                    super::probe_state::Probe::Keep(Some(calls))
                }
                _ => super::probe_state::Probe::Decline(None),
            }
        })
    }
}
