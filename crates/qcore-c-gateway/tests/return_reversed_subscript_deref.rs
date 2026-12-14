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

//! Card **FQ-04** (`RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF`): end-to-end
//! pins for `return n[q[0]];` and its null, may-bind, written-slot, and
//! non-reversed controls through the real gateway.
//!
//! `RETURN-FAMILY-UNTRACKED-REVERSED-SUBSCRIPT` (rule 74y) observed
//! `long w(long **q, long n) { return n[q[0]]; }` `Safe` and conjectured an
//! older typed (Clang-AST) route admitted it before family S was asked.
//! Tracing the return pipeline shows no older route and no Clang-AST route
//! admits it (`typed_access_path::path` requires a scalar `pair[1]`, which
//! refuses `n[q[0]]` because Clang puts `q[0]` of type `long *` in `inner[1]`).
//! Family S (`legacy_return_family::scalar_read`) itself admits it in its
//! untracked branch because `q` is not in `protected_formals` (unlike `n[*q]`,
//! where `protected_resource_formals_under` conservatively protects `*formal`)
//! and is never bound in `w`, emitting `IndirectScalarAccess` with `q` in
//! `bases` — identical in custody and null-checking obligations to `q[0][n]`.
//!
//! Every case's verdict, complete diagnostic vector, source digest and
//! contract digest is pinned by
//! `locks/return_reversed_subscript_deref.verdicts.lock`.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qv`; `Safe` here is `Safe` over
//! those synthetic trusted test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// `__SIZE_TYPE__` matches LLP64 on Windows and LP64 on Linux (docs/development/windows-types.md).
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qcore".to_owned(),
        include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent reversed-subscript-deref test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "descriptor_generic.qcore",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("return_reversed_subscript_deref");

    let cases: &[(&str, &str)] = &[
        // Untracked formal `q`: family S admits `n[q[0]]` with `q` in `bases`,
        // matching the non-reversed C11-equivalent `q[0][n]`.
        (
            "untracked_formal_reversed_n_q0",
            "long w(long **q, long n) { return n[q[0]]; }",
        ),
        (
            "untracked_formal_reversed_zero_q0",
            "long w(long **q) { return 0[q[0]]; }",
        ),
        (
            "untracked_formal_reversed_n_q0_plus_1",
            "long w(long **q, long n) { return n[q[0] + 1]; }",
        ),
        (
            "untracked_formal_doubly_reversed_n_0q",
            "long w(long **q, long n) { return n[0[q]]; }",
        ),
        (
            "untracked_formal_normal_q0_n",
            "long w(long **q, long n) { return q[0][n]; }",
        ),
        // Null untracked `q`: `q` is in `bases`, so transfer reports `unknown_alias:q`.
        (
            "null_untracked_reversed_n_q0",
            "long w(long n) { long **q = 0; return n[q[0]]; }",
        ),
        (
            "null_untracked_doubly_reversed_n_0q",
            "long w(long n) { long **q = 0; return n[0[q]]; }",
        ),
        (
            "null_untracked_normal_q0_n",
            "long w(long n) { long **q = 0; return q[0][n]; }",
        ),
        // Local scalar `n = 0`: `n` is conservatively in `bases` (`unknown_alias:n`).
        (
            "local_scalar_zero_reversed_n_q0",
            "long w(long **q) { long n = 0; return n[q[0]]; }",
        ),
        // May-bind / protected `q`: rule 74y's `inside_undecided_subscript` refuses.
        (
            "protected_formal_star_q_refuses",
            "long w(long **q, long n) { return n[*q]; }",
        ),
        (
            "protected_formal_freed_on_branch_refuses",
            "long w(long **q, long n) { if (n > 10) { k_free(q); return 0; } return n[q[0]]; }",
        ),
        (
            "may_bind_freed_local_zero_q0_refuses",
            "long w(void) { long **q = k_alloc(8); if (!q) return 0; k_free(q); return 0[q[0]]; }",
        ),
        (
            "may_bind_freed_local_normal_q0_0_refuses",
            "long w(void) { long **q = k_alloc(8); if (!q) return 0; k_free(q); return q[0][0]; }",
        ),
        // Writes to `q[0]` or braced pointer-array initializers refuse fail-closed.
        (
            "written_null_slot_q0_refuses",
            "long w(long **q, long n) { q[0] = 0; return n[q[0]]; }",
        ),
        (
            "written_freed_slot_q0_refuses",
            "long w(long **q, long n) { long *p = k_alloc(8); if (!p) return 0; q[0] = p; k_free(p); return n[q[0]]; }",
        ),
        (
            "braced_null_array_elem_refuses",
            "long w(long n) { long *p = 0; long *a[2] = { p, 0 }; return n[a[0]]; }",
        ),
        // Custody of `q[0]` itself: a slot freed, aliased through `&p`, or
        // copied out and freed must never leave the reversed read `Safe`.
        (
            "freed_slot_q0_reversed_refuses",
            "long w(long **q, long n) { k_free(q[0]); return n[q[0]]; }",
        ),
        (
            "freed_slot_q0_normal_control",
            "long w(long **q, long n) { k_free(q[0]); return q[0][n]; }",
        ),
        (
            "copied_slot_freed_reversed_refuses",
            "long w(long **q, long n) { long *p = q[0]; k_free(p); return n[q[0]]; }",
        ),
        (
            "copied_slot_freed_normal_control",
            "long w(long **q, long n) { long *p = q[0]; k_free(p); return q[0][n]; }",
        ),
        (
            "address_of_freed_local_reversed_refuses",
            "long w(long n) { long *p = k_alloc(8); if (!p) return 0; long **q = &p; k_free(p); return n[q[0]]; }",
        ),
        (
            "address_of_freed_local_normal_control",
            "long w(long n) { long *p = k_alloc(8); if (!p) return 0; long **q = &p; k_free(p); return q[0][n]; }",
        ),
    ];

    for (id, body) in cases {
        let full_source = format!("{DECLARATIONS} {body}");
        let (status, keys) = outcome(body);
        session.record(
            *id,
            "w",
            "descriptor_generic",
            &contracts_sha,
            &full_source,
            status,
            keys,
        );
    }

    assert_eq!(session.len(), 22);
    session.verify_or_emit(include_str!(
        "locks/return_reversed_subscript_deref.verdicts.lock"
    ));
}
