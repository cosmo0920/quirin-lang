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

//! Core derivation and independent re-checking of [`NoObligationsArgument`]s
//! for genuinely empty verification scopes (`G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT`,
//! `docs/REEVALUATION_SPEC.md` §6).
//!
//! Nothing here trusts a provider. [`derive_no_obligations_argument`] constructs
//! the argument from the core's own [`DerivationInputs`] and [`DerivedTask`],
//! and [`CoreNoObligationsReplay`] independently re-runs [`derive_task`] over
//! those same core inputs to confirm that the task is complete, has zero
//! obligations, and matches the argument bit-for-bit.

use std::collections::BTreeSet;

use qcore_frontend::frontend::DeclarationKind;
use qcore_schemas::obligation::VerificationTask;
use qcore_schemas::plugin::VerifierCapability;
use qcore_verifier_host::{NoObligationsArgument, NoObligationsChecker};

use crate::obligation_derivation::{DerivationInputs, DerivedTask, derive_task};

/// Derives a core [`NoObligationsArgument`] for a genuinely empty, complete
/// [`DerivedTask`].
///
/// # Errors
///
/// Refuses incomplete derivations, non-empty obligation inventories, or
/// capability replay inputs that disagree with an empty inventory.
pub fn derive_no_obligations_argument(
    inputs: &DerivationInputs<'_>,
    capability: VerifierCapability,
    derived: &DerivedTask,
) -> Result<NoObligationsArgument, String> {
    if derived.task.is_incomplete_for(capability) {
        return Err(format!(
            "cannot derive a no-obligations argument for `{capability}`: \
             core derivation is incomplete"
        ));
    }
    if !derived.task.coverage_for(capability).is_empty() {
        return Err(format!(
            "cannot derive a no-obligations argument for `{capability}`: \
             core derived non-empty obligations"
        ));
    }

    let mut inspected_items = BTreeSet::new();
    for declaration in &inputs.program.declarations {
        if declaration.value.kind == DeclarationKind::Function {
            inspected_items.insert(format!("fn:{}", declaration.value.name));
        }
    }
    for path in inputs.contract_sources.keys() {
        inspected_items.insert(format!("contract:{path}"));
    }

    let rationale = match capability {
        VerifierCapability::ObservationHooks => {
            let Some(inventory) = derived.replay.observation.as_ref() else {
                return Err(
                    "observation-hooks derivation produced no core observation inventory".into(),
                );
            };
            if !inventory.required_hooks.is_empty() || !inventory.obligations.is_empty() {
                return Err(
                    "core observation inventory is not empty; cannot derive no-obligations argument"
                        .into(),
                );
            }
            inspected_items.insert("required_hooks:0".into());
            "core observation-hook derivation completed with 0 required observation hooks"
                .to_owned()
        }
        VerifierCapability::ChunkLifecycle => {
            let Some(inventory) = derived.replay.lifecycle.as_ref() else {
                return Err(
                    "chunk-lifecycle derivation produced no core lifecycle inventory".into(),
                );
            };
            if !inventory.sites.is_empty() || !inventory.obligations.is_empty() {
                return Err(
                    "core lifecycle inventory is not empty; cannot derive no-obligations argument"
                        .into(),
                );
            }
            inspected_items.insert("lifecycle_sites:0".into());
            "core chunk-lifecycle derivation completed with 0 lifecycle call sites".to_owned()
        }
        other => {
            format!("core {other} derivation completed with 0 obligations")
        }
    };

    NoObligationsArgument::core_derived(&derived.task, capability, inspected_items, rationale)
}

/// Independent trusted-core checker for [`NoObligationsArgument`].
///
/// Re-runs [`derive_task`] over the core's [`DerivationInputs`] and verifies
/// that the presented `task` and `argument` match the independent core
/// re-derivation exactly.
pub struct CoreNoObligationsReplay<'a> {
    inputs: &'a DerivationInputs<'a>,
    capability: VerifierCapability,
}

impl<'a> CoreNoObligationsReplay<'a> {
    #[must_use]
    pub const fn new(inputs: &'a DerivationInputs<'a>, capability: VerifierCapability) -> Self {
        Self { inputs, capability }
    }
}

impl NoObligationsChecker for CoreNoObligationsReplay<'_> {
    fn capability(&self) -> VerifierCapability {
        self.capability
    }

    fn verify_no_obligations(
        &self,
        task: &VerificationTask,
        argument: &NoObligationsArgument,
    ) -> Result<(), String> {
        let re_derived = derive_task(self.inputs, self.capability);
        if re_derived.task != *task {
            return Err("verification task does not match independent core re-derivation".into());
        }
        if re_derived.task.is_incomplete_for(self.capability) {
            return Err(format!(
                "independent core re-derivation is incomplete for `{}`",
                self.capability
            ));
        }
        if !re_derived.task.coverage_for(self.capability).is_empty() {
            return Err(format!(
                "independent core re-derivation produced non-empty obligations for `{}`",
                self.capability
            ));
        }
        let expected = derive_no_obligations_argument(self.inputs, self.capability, &re_derived)?;
        if *argument != expected {
            return Err(
                "no-obligations argument does not match independent core re-derivation".into(),
            );
        }
        Ok(())
    }
}
