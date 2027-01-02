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

//! Card NULL-CUSTODY-PREMISE-RESIDUALS (gateway rules 14n, 83, 120a):
//! derived/interior alias nullability (`legacy_null_premise.rs`,
//! `derived_null_premise_literal.rs`) must never premise a tracked nullable
//! allocation, a null-literal-initialized local, or an unguarded/unadmitted
//! nullable derived pointer as non-null — dereferencing an unguarded nullable
//! derived result or passing it to a `nonnull` contract must stay non-`Safe`,
//! while checking `if (!d) return;` before dereferencing certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Dereferencing an unguarded nullable derived pointer
//!      (`struct S *d = q_derived_nullable(owner); d->a = 1;`) stays non-`Safe`:
//!      tracked-owner and unadmitted (`Derived(Interior)` / `Derived(Exact)`)
//!      derived pointers stay `Unknown` with no premise in custody, and all
//!      unguarded nullable derived dereferences stay non-`Safe` in
//!      `analyze_null_c11`.
//!   2. Dereferencing a null-literal-initialized local
//!      (`struct S *p = 0; p->a = 1;`) stays non-`Safe` (`Unknown` with no
//!      premise in custody, non-`Safe` in `analyze_null_c11`).
//!   3. Passing an unguarded nullable derived pointer to a `nonnull` contract
//!      (`q_use_nonnull(d)` / `q_free(d)` in custody, `ext_nonnull_use(d)`
//!      with `quant null-deref #p;` in `analyze_null_c11`) stays non-`Safe`,
//!      even after a dereference.
//! - Positive controls:
//!   4. NULL-checking `if (!d) return; d->a = 1;` certifies `Safe` in both
//!   custody (with certificate recheck and zero residual premises) and
//!   `analyze_null_c11` (and likewise before `ext_nonnull_use(d)`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, no pinned line
//! numbers). Contracts are synthetic trusted test assumptions, not library
//! facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::derived_null_premise_literal::{PremisedDerivation, premised_shape};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::null_deref::{NullUnitReport, analyze_null_c11};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S {
    int a;
    int b;
};
void *q_alloc(void);
void *q_nullable_alloc(void);
void q_free(void *p);
void q_nullable_free(void *p);
void q_use_nonnull(void *p);
void *q_derived_nullable(void *owner);
void *q_derived_interior_nullable(void *owner);
void *q_derived_exact_nullable(void *owner);
void ext_nonnull_use(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_nullable_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_nullable_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn q_use_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_derived_nullable(owner: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_borrowed_from(owner, nullable);
};

extern fn q_derived_interior_nullable(owner: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_interior(owner, nullable);
};

extern fn q_derived_exact_nullable(owner: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_alias(owner, nullable);
};

extern fn ext_nonnull_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

const BOUNDS_NONNULL_CLAUSE_TEXT: &str = "\
module contract;

extern fn ext_nonnull_use(p: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    quant null-deref #p;
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "null_custody_premise_residuals.qcore".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn bounds_contracts(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "null_custody_premise_residuals_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("synthetic bounds contracts load"),
        None => BoundsContracts::default(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct CustodyRun {
    status: AnalysisStatus,
    premises: Vec<String>,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    CustodyRun {
        status: result.status,
        premises: result
            .null_premises
            .iter()
            .map(|premise| premise.variable.clone())
            .collect(),
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn run_null(source: &str, bounds: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    analyze_null_c11(
        &unit,
        &["subject".to_owned()],
        &resource_contracts(),
        &bounds_contracts(bounds),
    )
    .unwrap_or_else(|error| panic!("null fixture rejected by Clang: {error}\n{text}"))
}

// ---------------------------------------------------------------------------
// 0. Pure predicate boundary controls (`derived_null_premise_literal`)
// ---------------------------------------------------------------------------

#[test]
fn premised_shape_refuses_tracked_known_unadmitted_widened_and_null_joined() {
    // Tracked bindings (`targets_empty = false`) are never premised.
    for deriv in [
        PremisedDerivation::Identity,
        PremisedDerivation::DerivedBorrowed,
        PremisedDerivation::DerivedExact,
        PremisedDerivation::DerivedInterior,
        PremisedDerivation::Mixed,
    ] {
        assert!(!premised_shape(false, true, true, deriv, false, false));
        assert!(!premised_shape(false, false, true, deriv, false, false));
    }
    // Null-literal / known bindings (`unknown = false` or `null_on_path = true`)
    // are never premised.
    assert!(!premised_shape(
        true,
        false,
        true,
        PremisedDerivation::Identity,
        false,
        true
    ));
    assert!(!premised_shape(
        true,
        true,
        true,
        PremisedDerivation::DerivedBorrowed,
        false,
        true
    ));
    // Non-borrowed derived and mixed derivations are never premised.
    assert!(!premised_shape(
        true,
        true,
        true,
        PremisedDerivation::DerivedExact,
        false,
        false
    ));
    assert!(!premised_shape(
        true,
        true,
        true,
        PremisedDerivation::DerivedInterior,
        false,
        false
    ));
    assert!(!premised_shape(
        true,
        true,
        true,
        PremisedDerivation::Mixed,
        false,
        false
    ));
    // Widened states are never premised.
    assert!(!premised_shape(
        true,
        true,
        true,
        PremisedDerivation::DerivedBorrowed,
        true,
        false
    ));
    // Only target-free, unknown, possibly-null, unwidened, non-null-joined
    // `Identity` / `DerivedBorrowed` bindings are admitted under a named premise.
    assert!(premised_shape(
        true,
        true,
        true,
        PremisedDerivation::Identity,
        false,
        false
    ));
    assert!(premised_shape(
        true,
        true,
        true,
        PremisedDerivation::DerivedBorrowed,
        false,
        false
    ));
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed control: unguarded nullable derived dereference
// ---------------------------------------------------------------------------

#[test]
fn unguarded_nullable_derived_deref_stays_non_safe_in_custody() {
    if !clang_available() {
        return;
    }
    // Tracked owner (`q_alloc`) -> tracked nullable derived pointer: never premised.
    for source in [
        "void subject(void) { void *owner = q_alloc(); struct S *d = q_derived_nullable(owner); d->a = 1; q_free(owner); }",
        "void subject(void *owner) { struct S *d = q_derived_interior_nullable(owner); d->a = 1; }",
        "void subject(void *owner) { struct S *d = q_derived_exact_nullable(owner); d->a = 1; }",
        "void subject(void) { struct S *p = q_nullable_alloc(); p->a = 1; q_nullable_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe() && res.unknown(),
            "unguarded tracked or unadmitted nullable deref must stay Unknown (non-Safe): {source}\n{res:?}"
        );
        assert!(
            res.premises.is_empty(),
            "tracked or unadmitted nullable deref must record no premise: {source}\n{res:?}"
        );
    }
}

#[test]
fn unguarded_nullable_derived_deref_stays_non_safe_in_null_property() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); d->a = 1; }",
        "void subject(void) { void *owner = q_alloc(); struct S *d = q_derived_nullable(owner); d->a = 1; q_free(owner); }",
        "void subject(void *owner) { struct S *d = q_derived_interior_nullable(owner); d->a = 1; }",
    ] {
        let report = run_null(source, None);
        let row = &report.functions[0];
        assert_ne!(
            row.verdict, "Safe",
            "unguarded nullable derived deref must stay non-Safe in null property: {source}\n{row:#?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: null-literal-initialized local dereference
// ---------------------------------------------------------------------------

#[test]
fn null_literal_local_deref_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *p = 0; p->a = 1; }",
        "int subject(void) { struct S *p = 0; return p->a; }",
    ] {
        let custody = run_custody(source);
        assert!(
            !custody.safe() && custody.unknown(),
            "null-literal-initialized local deref must stay Unknown (non-Safe) in custody: {source}\n{custody:?}"
        );
        assert!(
            custody.premises.is_empty(),
            "null-literal-initialized local deref must never record a premise: {source}\n{custody:?}"
        );

        let null_report = run_null(source, None);
        let row = &null_report.functions[0];
        assert_ne!(
            row.verdict, "Safe",
            "null-literal-initialized local deref must stay non-Safe in null property: {source}\n{row:#?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: unguarded nullable derived to nonnull contract
// ---------------------------------------------------------------------------

#[test]
fn unguarded_nullable_derived_to_nonnull_contract_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Custody `nonnull` contracts (`resource_owned(p, nonnull)` / `resource_released(p, nonnull)`).
    for source in [
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); q_use_nonnull(d); }",
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); q_free(d); }",
        "void subject(void) { void *owner = q_alloc(); struct S *d = q_derived_nullable(owner); q_use_nonnull(d); q_free(owner); }",
        // Even after a premised read on `d`, `d` stays possibly-null for custody contracts.
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); int v = d->a; (void)v; q_use_nonnull(d); }",
    ] {
        let res = run_custody(source);
        assert!(
            !res.safe(),
            "unguarded nullable derived pointer to nonnull contract must stay non-Safe: {source}\n{res:?}"
        );
    }

    // Null-property declared `quant null-deref #p;` contract.
    let report = run_null(
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); ext_nonnull_use(d); }",
        Some(BOUNDS_NONNULL_CLAUSE_TEXT),
    );
    let row = &report.functions[0];
    assert_ne!(
        row.verdict, "Safe",
        "unguarded nullable derived pointer to declared `quant null-deref #p;` must stay non-Safe: {row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome != "proved"),
        "expected undischarged call-precondition check: {row:#?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive control: NULL-checking `if (!d) return;` certifies `Safe`
// ---------------------------------------------------------------------------

#[test]
fn null_checked_derived_deref_and_nonnull_call_certify_safe() {
    if !clang_available() {
        return;
    }
    // Custody positive controls (`run_custody` runs `check_legacy_safety_certificate`).
    for source in [
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); if (!d) return; d->a = 1; }",
        "void subject(void) { void *owner = q_alloc(); struct S *d = q_derived_nullable(owner); if (!d) { q_free(owner); return; } d->a = 1; q_free(owner); }",
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); if (!d) return; ext_nonnull_use(d); }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "NULL-checked derived pointer deref/call must certify Safe in custody: {source}\n{res:?}"
        );
        assert!(
            res.premises.is_empty(),
            "NULL-checked derived pointer deref/call must need zero null premises: {source}\n{res:?}"
        );
    }

    // Null-property positive control: `if (!d) return; d->a = 1;`.
    let deref_report = run_null(
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); if (!d) return; d->a = 1; }",
        None,
    );
    let deref_row = &deref_report.functions[0];
    assert_eq!(
        deref_row.verdict, "Safe",
        "NULL-checked derived pointer deref must certify Safe in null property: {deref_row:#?}"
    );

    // Null-property positive control: `if (!d) return; ext_nonnull_use(d);`.
    let call_report = run_null(
        "void subject(void *owner) { struct S *d = q_derived_nullable(owner); if (!d) return; ext_nonnull_use(d); }",
        Some(BOUNDS_NONNULL_CLAUSE_TEXT),
    );
    let call_row = &call_report.functions[0];
    assert_eq!(
        call_row.verdict, "Safe",
        "NULL-checked derived pointer to declared `quant null-deref #p;` must certify Safe: {call_row:#?}"
    );
    assert!(
        call_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "proved"),
        "expected proved call-precondition check: {call_row:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_custody_premise_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_custody_premise_residuals",
        "subject",
        "null_custody_premise_residuals",
        &verdict_lock::canonical_contracts_sha256(&[(
            "null_custody_premise_residuals.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "premised_shape_refuses_tracked_known_unadmitted_widened_and_null_joined",
                premised_shape_refuses_tracked_known_unadmitted_widened_and_null_joined as fn(),
            ),
            (
                "unguarded_nullable_derived_deref_stays_non_safe_in_custody",
                unguarded_nullable_derived_deref_stays_non_safe_in_custody as fn(),
            ),
            (
                "unguarded_nullable_derived_deref_stays_non_safe_in_null_property",
                unguarded_nullable_derived_deref_stays_non_safe_in_null_property as fn(),
            ),
            (
                "null_literal_local_deref_stays_non_safe",
                null_literal_local_deref_stays_non_safe as fn(),
            ),
            (
                "unguarded_nullable_derived_to_nonnull_contract_stays_non_safe",
                unguarded_nullable_derived_to_nonnull_contract_stays_non_safe as fn(),
            ),
            (
                "null_checked_derived_deref_and_nonnull_call_certify_safe",
                null_checked_derived_deref_and_nonnull_call_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_custody_premise_residuals.verdicts.lock"
    ));
}
