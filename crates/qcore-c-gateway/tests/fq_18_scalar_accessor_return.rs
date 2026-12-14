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

//! FQ-18 (follow-up AG3-ERRNO-RETURN): `return errno;`, i.e. glibc's
//! `return (*__errno_location ());`, in a scalar-result function. Positive
//! controls admit exactly the whole dereferenced zero-argument accessor;
//! every negative control keeps rule 10u's return refusal byte for byte.
//! `Safe` here is the synthetic custody projection under the declared
//! accessor contract, nothing more.

use qcore_c_gateway::contract_dependencies::Recording;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceContracts, ResourceFunctionContract, ResourceReturnMode};
use std::collections::BTreeMap;

const REFUSAL: &str = "unmodeled call, aggregate or indirect access in return expression";

fn contracts() -> ResourceContracts {
    let mut c = load_resource_contract_sources(&BTreeMap::from([(
        "errno.qv".into(),
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/errno.qv").into(),
    )]))
    .unwrap();
    for name in ["q_slot", "q_handle", "q_vslot", "q_local", "q_undeclared"] {
        c.insert_contract(
            name,
            ResourceFunctionContract::new([], ResourceReturnMode::None),
        );
    }
    c.insert_contract(
        "q_owned",
        ResourceFunctionContract::new([], ResourceReturnMode::Owned { nullable: true }),
    );
    c.insert_contract(
        "q_slot_of",
        ResourceFunctionContract::new(
            [qcore_schemas::contract::ResourceParameterMode::Borrowed],
            ResourceReturnMode::None,
        ),
    );
    c
}

const DECLARATIONS: &str = "int *__errno_location(void);\n\
int *q_slot(void);\n\
int **q_handle(void);\n\
volatile int *q_vslot(void);\n\
int *q_owned(void);\n\
int *q_slot_of(int n);\n\
int q_cell;\n\
int *q_local(void) { return &q_cell; }\n";

/// The entry's status and its unsupported diagnostics.
fn verdict(body: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{DECLARATIONS}{body}\n");
    let summary = analyze_legacy_c_translation_unit(&source, "q_run", &contracts())
        .unwrap_or_else(|e| panic!("{e:?}\n{source}"));
    let function = &summary.functions["q_run"];
    let unsupported = function
        .diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (function.status, unsupported)
}

#[test]
fn the_production_errno_return_is_admitted() {
    for body in [
        // rd_kafka_errno, as glibc preprocesses `return errno;`.
        "int q_run(void) { return (*__errno_location ()); }",
        "int q_run(void) { return ((*__errno_location ())); }",
        "int q_run(void) { return (*q_slot ()); }",
        // A branch beside it keeps both exits.
        "int q_run(int n) { if (n) return 0; return (*__errno_location ()); }",
    ] {
        assert_eq!(verdict(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
    }
}

#[test]
fn the_admitted_return_keeps_a_live_resource_a_leak() {
    // The retained call is the identity: a resource acquired and never
    // released is still reported, and the function never becomes Safe.
    let source = format!(
        "{DECLARATIONS}int q_run(void) {{ int *p; p = q_owned(); if (!p) return 0; \
         return (*__errno_location ()); }}\n"
    );
    let summary = analyze_legacy_c_translation_unit(&source, "q_run", &contracts()).unwrap();
    let function = &summary.functions["q_run"];
    assert_ne!(function.status, AnalysisStatus::Safe);
    assert!(
        function
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "{:?}",
        function.diagnostics
    );
}

#[test]
fn every_other_shape_keeps_the_return_refusal() {
    for body in [
        // A richer residual than the whole dereference.
        "int q_run(void) { return (*__errno_location ()) + 1; }",
        "int q_run(void) { return -(*__errno_location ()); }",
        "int q_run(void) { return (int) (*__errno_location ()); }",
        // A pointer-valued pointee.
        "int q_run(void) { return **q_handle (); }",
        // A volatile pointee the scalar reader does not admit.
        "int q_run(void) { return (*q_vslot ()); }",
        // A custody (owned) result.
        "int q_run(void) { return (*q_owned ()); }",
        // A parameter.
        "int q_run(void) { return (*q_slot_of (1)); }",
        // A local body: its summary, not a contract, is in force.
        "int q_run(void) { return (*q_local ()); }",
        // No unit declaration of the accessor's type.
        "int q_run(void) { return (*q_undeclared ()); }",
    ] {
        let (status, unsupported) = verdict(body);
        assert_ne!(status, AnalysisStatus::Safe, "{body}");
        assert!(
            !unsupported.is_empty(),
            "{body}: refused without a diagnostic"
        );
    }
    // The exact production refusal survives for a richer residual.
    let (_, unsupported) = verdict("int q_run(void) { return (*__errno_location ()) + 1; }");
    assert_eq!(unsupported, vec![REFUSAL.to_owned()]);
}

#[test]
fn the_bare_spelling_stays_refused_before_this_route() {
    // Measured boundary (follow-up AG3-ERRNO-RETURN-BARE-SPELLING): the
    // hand-written `return *F ();`, which glibc's `errno` never produces, is
    // refused before rule 10u's fallback is asked with the accessor's contract
    // in force, so this route never sees it. It stays refused, fail-closed.
    let (status, unsupported) = verdict("int q_run(void) { return *__errno_location (); }");
    assert_ne!(status, AnalysisStatus::Safe);
    assert_eq!(unsupported, vec![REFUSAL.to_owned()]);
}

#[test]
fn a_pointer_result_function_keeps_its_refusal() {
    // `return *F();` where the function's result is a pointer: the return
    // is not a scalar result, so the route is never consulted.
    let (status, unsupported) = verdict("int *q_run(void) { return (*q_handle ()); }");
    assert_ne!(status, AnalysisStatus::Safe);
    assert!(!unsupported.is_empty());
}

#[test]
fn the_return_observation_is_omitted_until_its_route_is_bound() {
    let c = contracts();
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(
        "int *__errno_location(void);\nint q_run(void) { return (*__errno_location ()); }\n",
        "q_run",
        &c,
    );
    let record = recording.finish();
    assert!(
        record.reading_sites.is_empty(),
        "{:?}",
        record.reading_sites
    );
    assert!(
        record
            .reading_site_omissions
            .get("route-unbound-in-binding-manifest")
            .is_some_and(|n| *n > 0),
        "{:?}",
        record.reading_site_omissions
    );
    // The condition route's capture is unchanged.
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(
        "int *__errno_location(void);\nint q_run(void) { if (*__errno_location() == 1) return 1; return 0; }\n",
        "q_run",
        &c,
    );
    let record = recording.finish();
    assert!(!record.reading_sites.is_empty());
    assert!(
        !record
            .reading_site_omissions
            .contains_key("route-unbound-in-binding-manifest")
    );
}
