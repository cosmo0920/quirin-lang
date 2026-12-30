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

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::contract_dependencies::Recording;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceContracts, ResourceFunctionContract, ResourceReturnMode};
use std::collections::BTreeMap;

const REFUSAL: &str = "unmodeled call, aggregate or indirect access in return expression";

const ERRNO_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/errno.qv");

/// The contracts inserted beside `errno.qv`, spelled for the lock's
/// environment digest; `contracts()` builds exactly these.
const INSERTED: &str = "q_slot q_handle q_vslot q_local q_undeclared: () -> None\n\
q_owned: () -> Owned { nullable: true }\n\
q_slot_of: (Borrowed) -> None\n";

fn contracts() -> ResourceContracts {
    let mut c =
        load_resource_contract_sources(&BTreeMap::from([("errno.qv".into(), ERRNO_QV.into())]))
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// Analyse `q_run` in `body` and report the case to `verdict_lock_matches`'s
/// replay (a no-op elsewhere). Returns the status, the unsupported
/// descriptions and the full diagnostic kinds.
fn analyse(body: &str) -> (AnalysisStatus, Vec<String>, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}{body}\n");
    let summary = analyze_legacy_c_translation_unit(&source, "q_run", &contracts())
        .unwrap_or_else(|e| panic!("{e:?}\n{source}"));
    let function = &summary.functions["q_run"];
    let kinds = function
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect::<Vec<_>>();
    let mut keys = kinds.iter().map(key).collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, &format!("{:?}", function.status), keys);
    let unsupported = kinds
        .iter()
        .filter_map(|kind| match kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (function.status, unsupported, kinds)
}

/// The entry's status and its unsupported diagnostics.
fn verdict(body: &str) -> (AnalysisStatus, Vec<String>) {
    let (status, unsupported, _) = analyse(body);
    (status, unsupported)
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
        // AG3-ERRNO-RETURN: pure scalar unary sign and built-in scalar casts.
        "int q_run(void) { return -(*__errno_location ()); }",
        "int q_run(void) { return +(*__errno_location ()); }",
        "int q_run(void) { return (int) (*__errno_location ()); }",
        "int q_run(void) { return (unsigned int) (*__errno_location ()); }",
        "int q_run(void) { return -(int) (*__errno_location ()); }",
        "int q_run(void) { return (int) (-(*__errno_location ())); }",
        "int q_run(void) { return -(*q_slot ()); }",
    ] {
        assert_eq!(verdict(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
    }
}

#[test]
fn the_admitted_return_keeps_a_live_resource_a_leak() {
    // The retained call is the identity: a resource acquired and never
    // released is still reported as Unsafe (Leak), and the function never
    // becomes Safe — including with unary negation or scalar casts.
    for body in [
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; \
         return (*__errno_location ()); }",
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; \
         return -(*__errno_location ()); }",
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; \
         return (int) (*__errno_location ()); }",
    ] {
        let (status, _, kinds) = analyse(body);
        assert_eq!(status, AnalysisStatus::Unsafe, "{body}");
        assert!(
            kinds
                .iter()
                .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
            "{body}: {kinds:?}"
        );
    }
}

#[test]
fn every_other_shape_keeps_the_return_refusal() {
    for body in [
        // A richer residual than the whole dereference (with or without unary/cast).
        "int q_run(void) { return (*__errno_location ()) + 1; }",
        "int q_run(void) { return -(*__errno_location ()) + 1; }",
        "int q_run(void) { return (int) (*__errno_location ()) + 1; }",
        // Writes through the errno accessor in return expressions must stay strictly refused.
        "int q_run(void) { return (*__errno_location ()) = 0; }",
        "int q_run(void) { return (*__errno_location ()) += 1; }",
        "int q_run(void) { return ++(*__errno_location ()); }",
        "int q_run(void) { return --(*__errno_location ()); }",
        "int q_run(void) { return (*__errno_location ())++; }",
        // Returning the pointer itself without dereference in a scalar function.
        "int q_run(void) { return (int) (__SIZE_TYPE__) __errno_location (); }",
        // Pointer-returning function with dereferenced accessor.
        "int *q_run(void) { return (int *) (__SIZE_TYPE__) (*__errno_location ()); }",
        // Pointer cast or qualifier cast around the dereference.
        "int q_run(void) { return (int) (__SIZE_TYPE__) (void *) (*__errno_location ()); }",
        "int q_run(void) { return (volatile int) (*__errno_location ()); }",
        // Arbitrary uncontracted call.
        "int *q_unknown_fn(void);\nint q_run(void) { return (*q_unknown_fn ()); }",
        "int *q_unknown_fn(void);\nint q_run(void) { return -(*q_unknown_fn ()); }",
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
fn the_bare_spelling_is_admitted_under_the_same_premises() {
    // Card AG3-ERRNO-RETURN-BARE-SPELLING & AG3-ERRNO-RETURN: `return *F ();`
    // without outer parentheses (including unary sign and scalar casts) is
    // admitted under the exact same premises as `return (*F ());`.
    for body in [
        "int q_run(void) { return *__errno_location (); }",
        "int q_run(void) { return *q_slot (); }",
        "int q_run(int n) { if (n) return 0; return *__errno_location (); }",
        "int q_run(void) { return -*__errno_location (); }",
        "int q_run(void) { return +*__errno_location (); }",
        "int q_run(void) { return (int) *__errno_location (); }",
        "int q_run(void) { return -(int) *__errno_location (); }",
    ] {
        assert_eq!(verdict(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
    }
    // A live resource beside the bare spelling still reports its Leak.
    let (status, _, kinds) = analyse(
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; \
         return *__errno_location (); }",
    );
    assert_eq!(status, AnalysisStatus::Unsafe);
    assert!(
        kinds
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "{kinds:?}"
    );
}

#[test]
fn bare_spelling_refuses_non_scalar_custody_and_uncontracted_dereferences() {
    // Card AG3-ERRNO-RETURN-BARE-SPELLING: every negative premise stays
    // strictly refused fail-closed for the bare spelling as well.
    for body in [
        // Richer residuals than the bare dereference.
        "int q_run(void) { return *__errno_location () + 1; }",
        // Write through bare dereference.
        "int q_run(void) { return *__errno_location () = 0; }",
        // Non-scalar (pointer-valued) pointee.
        "int q_run(void) { return *q_handle (); }",
        "int q_run(void) { return **q_handle (); }",
        // Volatile pointee.
        "int q_run(void) { return *q_vslot (); }",
        // Custody-bearing (owned) result.
        "int q_run(void) { return *q_owned (); }",
        // Parameterized accessor.
        "int q_run(void) { return *q_slot_of (1); }",
        // Local body.
        "int q_run(void) { return *q_local (); }",
        // Undeclared accessor.
        "int q_run(void) { return *q_undeclared (); }",
        // Uncontracted accessor.
        "int *q_uncontracted(void);\nint q_run(void) { return *q_uncontracted (); }",
        // Pointer-result enclosing function.
        "int *q_run(void) { return *q_handle (); }",
    ] {
        let (status, unsupported) = verdict(body);
        assert_ne!(status, AnalysisStatus::Safe, "{body}");
        assert!(
            !unsupported.is_empty(),
            "{body}: refused without a diagnostic"
        );
    }
}

#[test]
fn platform_errno_spellings_are_admitted_and_checked() {
    // Platform errno accessors: macOS/BSD `__error()` and Windows/MSVC `_errno()`.
    let mut c = contracts();
    for name in ["__error", "_errno"] {
        c.insert_contract(
            name,
            ResourceFunctionContract::new([], ResourceReturnMode::None),
        );
    }
    let decls = "int *__error(void);\nint *_errno(void);\nint *q_owned(void);\n";

    // Positive read-only scalar returns (including unary negation and scalar casts).
    for body in [
        "int q_run(void) { return (*__error ()); }",
        "int q_run(void) { return -(*__error ()); }",
        "int q_run(void) { return (int) (*__error ()); }",
        "int q_run(void) { return (*_errno ()); }",
        "int q_run(void) { return -(*_errno ()); }",
        "int q_run(void) { return (int) (*_errno ()); }",
    ] {
        let source = format!("{decls}{body}\n");
        let summary = analyze_legacy_c_translation_unit(&source, "q_run", &c)
            .unwrap_or_else(|e| panic!("{e:?}\n{source}"));
        let function = &summary.functions["q_run"];
        assert_eq!(function.status, AnalysisStatus::Safe, "{body}");
        assert!(
            function.diagnostics.is_empty(),
            "{body}: {:?}",
            function.diagnostics
        );
    }

    // Leak before platform errno return must still report Unsafe Leak.
    for body in [
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; return -(*__error ()); }",
        "int q_run(void) { int *p; p = q_owned(); if (!p) return 0; return -(*_errno ()); }",
    ] {
        let source = format!("{decls}{body}\n");
        let summary = analyze_legacy_c_translation_unit(&source, "q_run", &c)
            .unwrap_or_else(|e| panic!("{e:?}\n{source}"));
        let function = &summary.functions["q_run"];
        assert_eq!(function.status, AnalysisStatus::Unsafe, "{body}");
        assert!(
            function
                .diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
            "{body}: {:?}",
            function.diagnostics
        );
    }

    // Fail-closed negatives: return-position writes, non-deref cast, pointer-returning function.
    for body in [
        "int q_run(void) { return (*__error ()) = 0; }",
        "int q_run(void) { return (*_errno ()) = 0; }",
        "int q_run(void) { return ++(*__error ()); }",
        "int q_run(void) { return --(*_errno ()); }",
        "int q_run(void) { return (int) (__SIZE_TYPE__) __error (); }",
        "int q_run(void) { return (int) (__SIZE_TYPE__) _errno (); }",
        "int *q_run(void) { return (int *) (__SIZE_TYPE__) (*__error ()); }",
        "int *q_run(void) { return (int *) (__SIZE_TYPE__) (*_errno ()); }",
    ] {
        let source = format!("{decls}{body}\n");
        let summary = analyze_legacy_c_translation_unit(&source, "q_run", &c)
            .unwrap_or_else(|e| panic!("{e:?}\n{source}"));
        let function = &summary.functions["q_run"];
        assert_ne!(function.status, AnalysisStatus::Safe, "{body}");
    }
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
fn the_return_observation_is_published_for_the_bound_route() {
    use qcore_c_gateway::reading_site_evidence::Route;

    let c = contracts();
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(
        "int *__errno_location(void);\nint q_run(void) { return (*__errno_location ()); }\n",
        "q_run",
        &c,
    );
    let record = recording.finish();
    assert!(
        !record.reading_sites.is_empty(),
        "bound scalar-return route must publish its reading-site observation"
    );
    assert!(
        record.reading_sites.iter().all(|o| {
            o.route == Route::ScalarReturn
                && o.declaration == "__errno_location"
                && o.model_ids
                    .contains(&"QCore.ScalarAccessorReturn.admission_needs_every_fact".to_owned())
        }),
        "{:?}",
        record.reading_sites
    );
    assert!(
        !record
            .reading_site_omissions
            .contains_key("route-unbound-in-binding-manifest"),
        "{:?}",
        record.reading_site_omissions
    );
    // A refused return expression publishes no observation.
    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(
        "int *__errno_location(void);\nint q_run(void) { return (*__errno_location ()) + 1; }\n",
        "q_run",
        &c,
    );
    let refused = recording.finish();
    assert!(
        refused.reading_sites.is_empty(),
        "{:?}",
        refused.reading_sites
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
        record
            .reading_sites
            .iter()
            .all(|o| o.route == Route::ScalarCondition)
    );
    assert!(
        !record
            .reading_site_omissions
            .contains_key("route-unbound-in-binding-manifest")
    );
}

/// FQ-18: every verdict case above, replayed through `analyse` and pinned by
/// `locks/fq_18_scalar_accessor_return.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("errno.qv", ERRNO_QV),
        ("fq_18_inserted", INSERTED),
    ]);
    let session = verdict_lock::replay_suite(
        "fq_18_scalar_accessor_return",
        "q_run",
        "errno+fq_18_inserted",
        &contracts_sha,
        &[
            (
                "the_production_errno_return_is_admitted",
                the_production_errno_return_is_admitted as fn(),
            ),
            (
                "the_admitted_return_keeps_a_live_resource_a_leak",
                the_admitted_return_keeps_a_live_resource_a_leak as fn(),
            ),
            (
                "every_other_shape_keeps_the_return_refusal",
                every_other_shape_keeps_the_return_refusal as fn(),
            ),
            (
                "the_bare_spelling_is_admitted_under_the_same_premises",
                the_bare_spelling_is_admitted_under_the_same_premises as fn(),
            ),
            (
                "bare_spelling_refuses_non_scalar_custody_and_uncontracted_dereferences",
                bare_spelling_refuses_non_scalar_custody_and_uncontracted_dereferences as fn(),
            ),
            (
                "a_pointer_result_function_keeps_its_refusal",
                a_pointer_result_function_keeps_its_refusal as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fq_18_scalar_accessor_return.verdicts.lock"
    ));
}
