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

//! Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: CFG lowering and transfer hooks
//! for calls to a same-unit helper carrying a derived
//! [`qcore_schemas::helper_adoption::HelperAdoptionContract`].
//!
//! Mirrors [`super::owned_unless`]:
//! - [`minted_environment`] installs each named helper's underlying owned
//!   contract under [`MINTED_PREFIX`] for the parser alone (never in the
//!   caller's plain function map).
//! - [`Parser::helper_adoption_call`] reclassifies direct calls (`D = F(...)`
//!   or `F(...)`) that the plain classifier refused as uncontracted, renaming
//!   the resulting `ContractCall` back to `F`.
//! - [`settle`] records each helper adoption callee's member list on
//!   [`LegacyCfg::helper_adoptions`].
//! - [`after_call`] runs right after `apply_contract_call` and attaches
//!   `field_links[result_site][field] = actual.targets` (O04-B08) for each
//!   adopted member, or fails closed (`UnknownAlias` + unresolved effect) when
//!   the actual is derived, unknown, or untracked.

use std::collections::BTreeSet;

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::helper_adoption::HelperAdoptionMember;

use super::field_link_join_route;
use super::probe_state::ParserProbeState;
use super::transfer::{AbstractPointer, AbstractState, mark_unresolved_effect};
use super::{
    LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, Parser, Statement, Token,
    matching,
};
use crate::helper_adoption::{ActualClass, CallDecision, decide_actual};

/// Prefix under which a derived helper adoption summary's owned-result
/// contract is installed for call lowering only.
pub(crate) const MINTED_PREFIX: &str = "qcore_helper_adoption__";

/// The parser's environment with the owned-result reading of every helper
/// adoption summary named in `tokens` installed under [`MINTED_PREFIX`], or
/// `None` when there is none.
pub(super) fn minted_environment(
    tokens: &[Token],
    contracts: &ResourceContracts,
) -> Option<ResourceContracts> {
    let mut seen = BTreeSet::new();
    let mut minted = Vec::new();
    for token in tokens {
        if !token
            .text
            .bytes()
            .next()
            .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
            || !seen.insert(token.text.as_str())
        {
            continue;
        }
        if let Some(declaration) = contracts.helper_adoption(&token.text)
            && let Some(owned) = declaration.owned_reading()
        {
            minted.push((format!("{MINTED_PREFIX}{}", token.text), owned.clone()));
        }
    }
    if minted.is_empty() {
        return None;
    }
    let mut environment = contracts.clone();
    for (name, owned) in minted {
        environment.insert_contract(name, owned);
    }
    Some(environment)
}

/// Record on `cfg` the helper adoption callees its direct calls were lowered
/// under, with their adopted `(parameter, field)` entries.
pub(super) fn settle(cfg: &mut LegacyCfg, contracts: &ResourceContracts) {
    if !cfg
        .nodes
        .iter()
        .any(|node| matches!(node.instruction, LegacyInstruction::ContractCall { .. }))
    {
        return;
    }
    let declarations = contracts.helper_adoption_declarations();
    if declarations.is_empty() {
        return;
    }
    for node in &cfg.nodes {
        if let LegacyInstruction::ContractCall { function, .. } = &node.instruction
            && let Some(declaration) = declarations.get(function)
        {
            cfg.helper_adoptions
                .insert(function.clone(), declaration.adoptions.clone());
        }
    }
}

impl Parser<'_> {
    /// Direct-call route at a statement: `F(...)` or `D = F(...)` refused as a
    /// call to an uncontracted function, where `F` carries a derived helper
    /// adoption summary.
    pub(super) fn helper_adoption_call(
        &mut self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !matches!(instruction, LegacyInstruction::Unknown { .. }) {
            return None;
        }
        let callee_at = match texts.as_slice() {
            [_, "(", .., ")"] => 0,
            _ => texts.iter().position(|text| *text == "=")? + 1,
        };
        if texts.get(callee_at + 1) != Some(&"(") || texts.last() != Some(&")") {
            return None;
        }
        self.contracts.helper_adoption(texts[callee_at])?;
        let saved = self.probe_state();
        self.helper_adoption_reclassified(tokens, callee_at, instruction, &saved)
            .map(|instruction| Statement::Instruction(instruction, line))
    }

    /// Reclassify a whole-statement call to a helper-adoption callee under its
    /// minted owned-result contract, renaming the call node back to `callee`.
    pub(super) fn helper_adoption_reclassified(
        &mut self,
        tokens: &[Token],
        callee_at: usize,
        instruction: &LegacyInstruction,
        restore: &ParserProbeState,
    ) -> Option<LegacyInstruction> {
        if !matches!(instruction, LegacyInstruction::Unknown { .. }) {
            return None;
        }
        let callee = tokens.get(callee_at)?.text.clone();
        if tokens.get(callee_at + 1)?.text != "(" {
            return None;
        }
        self.contracts.helper_adoption(&callee)?;
        if matching(tokens, callee_at + 1, "(", ")")? != tokens.len() - 1 {
            return None;
        }
        let minted = format!("{MINTED_PREFIX}{callee}");
        let mut synthetic = tokens.to_vec();
        synthetic[callee_at].text.clone_from(&minted);
        self.restore_probe_state(restore);
        let mut classified = self.classify_simple(&synthetic);
        match &mut classified {
            LegacyInstruction::ContractCall { function, .. } if *function == minted => {
                function.clone_from(&callee);
                Some(classified)
            }
            _ => {
                self.restore_probe_state(restore);
                None
            }
        }
    }
}

/// Apply the adopted member links right after `apply_contract_call` creates
/// the call's fresh result site.
#[allow(clippy::too_many_arguments)]
pub(super) fn after_call(
    function: &str,
    line: usize,
    called: &str,
    adoptions: &[HelperAdoptionMember],
    arguments: &[Option<String>],
    produced_sites: &[usize],
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let Some(&result_site) = produced_sites.first() else {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: called.to_owned(),
            },
        });
        return;
    };

    for adoption in adoptions {
        let actual_name = arguments.get(adoption.parameter).and_then(Option::as_deref);
        let (class, pointer_opt) = match actual_name {
            Some("0") => (ActualClass::NullConstant, None),
            Some(name) => match state.pointers.get(name).cloned() {
                Some(ptr) if !ptr.derivation.is_identity() => {
                    (ActualClass::DerivedPointer, Some(ptr))
                }
                Some(ptr) if ptr.unknown => (ActualClass::UnknownOrUntracked, Some(ptr)),
                Some(ptr) if ptr.targets.is_empty() => (ActualClass::NullConstant, Some(ptr)),
                Some(ptr) => (ActualClass::TrackedIdentity, Some(ptr)),
                None => (ActualClass::UnknownOrUntracked, None),
            },
            None => (ActualClass::UnknownOrUntracked, None),
        };

        match decide_actual(class) {
            CallDecision::LinkActual => {
                let targets = pointer_opt
                    .as_ref()
                    .map(|ptr| ptr.targets.clone())
                    .unwrap_or_default();
                if !targets.is_empty() {
                    state
                        .field_links
                        .entry(result_site)
                        .or_default()
                        .insert(adoption.field.clone(), targets);
                    field_link_join_route::stored(state, result_site, &adoption.field);
                }
            }
            CallDecision::NoLink => {}
            CallDecision::Refuse => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: actual_name.unwrap_or(called).to_owned(),
                    },
                });
                let result_ptr = AbstractPointer {
                    targets: BTreeSet::from([result_site]),
                    unknown: false,
                    may_be_null: state.nullable_sites.contains(&result_site),
                    ..AbstractPointer::default()
                };
                mark_unresolved_effect(state, &result_ptr);
                if let Some(ptr) = &pointer_opt {
                    mark_unresolved_effect(state, ptr);
                }
            }
        }
    }
}
