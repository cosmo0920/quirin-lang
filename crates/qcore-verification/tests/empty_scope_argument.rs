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

//! End-to-end tests for `G1-EXCLUDED-EMPTY-SCOPE-ARGUMENT`
//! (`docs/REEVALUATION_SPEC.md` §6): core obligation derivation,
//! `derive_no_obligations_argument`, and `CoreNoObligationsReplay`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_frontend::frontend::parse_source_program;
use qcore_schemas::plugin::{TargetProfile, VerifierCapability};
use qcore_verification::no_obligations::{CoreNoObligationsReplay, derive_no_obligations_argument};
use qcore_verification::obligation_derivation::{DerivationInputs, derive_task};
use qcore_verifier_host::{NoObligationsOrigin, ProposedVerdict, certify_empty_scope};

fn target() -> TargetProfile {
    TargetProfile {
        library: "empty-obs-fixture".into(),
        profile: "obs.v1".into(),
        revision: "1.0.0".into(),
        dialect: "qcore-r0.3".into(),
        platform: "linux-x86_64".into(),
        backend: "core-verifier".into(),
    }
}

#[test]
fn core_derived_empty_observation_scope_certifies_and_independent_recheck_enforces_invariants() {
    let program = parse_source_program("fn noop() -> i32 { return 0; }\n").unwrap();
    let contract_source = "module contract;\nextern fn hook_a(x: i32) -> i32 contract { requires x > 0; ensures normal result == x; };\n";
    let contract_sources = BTreeMap::from([("contracts/a.qc".into(), contract_source.into())]);

    // 1. Genuinely empty observation scope: 0 required hooks, complete derivation.
    let empty_inputs = DerivationInputs {
        translation_unit: "noop.qc",
        program: &program,
        target: target(),
        contract_sources: contract_sources.clone(),
        required_observation_hooks: BTreeSet::new(),
        verifier: Some("test.obs".into()),
        assumptions: BTreeMap::new(),
    };
    let derived = derive_task(&empty_inputs, VerifierCapability::ObservationHooks);
    assert!(
        !derived
            .task
            .is_incomplete_for(VerifierCapability::ObservationHooks)
    );
    assert!(
        derived
            .task
            .coverage_for(VerifierCapability::ObservationHooks)
            .is_empty()
    );

    let argument = derive_no_obligations_argument(
        &empty_inputs,
        VerifierCapability::ObservationHooks,
        &derived,
    )
    .expect("core derives valid no-obligations argument for empty observation scope");
    assert_eq!(argument.origin, NoObligationsOrigin::CoreDerived);
    assert!(argument.inspected_items.contains("fn:noop"));
    assert!(argument.inspected_items.contains("contract:contracts/a.qc"));
    assert!(argument.inspected_items.contains("required_hooks:0"));

    let checker = CoreNoObligationsReplay::new(&empty_inputs, VerifierCapability::ObservationHooks);
    let certified = certify_empty_scope(
        &derived.task,
        VerifierCapability::ObservationHooks,
        &argument,
        &checker,
    );
    assert_eq!(certified.verdict, ProposedVerdict::Safe, "{certified:?}");
    let cert = certified.certificate.expect("certified empty scope");
    assert!(cert.coverage().is_empty());
    assert_eq!(cert.no_obligations_argument(), Some(&argument));

    // 2. If the core's real inputs actually require a hook, the independent
    //    re-checker refuses even a well-formed argument from the empty task.
    let nonempty_inputs = DerivationInputs {
        translation_unit: "noop.qc",
        program: &program,
        target: target(),
        contract_sources,
        required_observation_hooks: BTreeSet::from(["hook_a".into()]),
        verifier: Some("test.obs".into()),
        assumptions: BTreeMap::new(),
    };
    let nonempty_derived = derive_task(&nonempty_inputs, VerifierCapability::ObservationHooks);
    assert!(
        !nonempty_derived
            .task
            .coverage_for(VerifierCapability::ObservationHooks)
            .is_empty()
    );
    assert!(
        derive_no_obligations_argument(
            &nonempty_inputs,
            VerifierCapability::ObservationHooks,
            &nonempty_derived,
        )
        .is_err()
    );

    let nonempty_checker =
        CoreNoObligationsReplay::new(&nonempty_inputs, VerifierCapability::ObservationHooks);
    let refused = certify_empty_scope(
        &derived.task,
        VerifierCapability::ObservationHooks,
        &argument,
        &nonempty_checker,
    );
    assert_eq!(refused.verdict, ProposedVerdict::Unknown);
    assert!(refused.certificate.is_none());
    assert_eq!(refused.diagnostics[0].code, "QP009");

    // 3. Incomplete derivation (observations_trusted = false) cannot derive a
    //    no-obligations argument.
    let refused_trust_inputs = DerivationInputs {
        translation_unit: "noop.qc",
        program: &program,
        target: target(),
        contract_sources: BTreeMap::new(),
        required_observation_hooks: BTreeSet::new(),
        verifier: Some("test.obs".into()),
        assumptions: BTreeMap::from([("observations_trusted".into(), false)]),
    };
    let incomplete_derived =
        derive_task(&refused_trust_inputs, VerifierCapability::ObservationHooks);
    assert!(
        incomplete_derived
            .task
            .is_incomplete_for(VerifierCapability::ObservationHooks)
    );
    assert!(
        derive_no_obligations_argument(
            &refused_trust_inputs,
            VerifierCapability::ObservationHooks,
            &incomplete_derived,
        )
        .is_err()
    );
}
