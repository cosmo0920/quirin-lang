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

//! Card `ELABORATION-PATH-REVERSED-SUBSCRIPT` (soundness): end-to-end pins for
//! normal `p[n]` and reversed `n[p]` inside elaborated comma,
//! compound-assignment, address-read, and address-of expressions.
//!
//! All fixtures use `__SIZE_TYPE__` rather than plain `unsigned long` at
//! contract positions so they read identically on LLP64 (Windows) and LP64
//! (Linux), per `docs/development/windows-types.md`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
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
            eprintln!("skipping Clang-dependent elaboration reversed-subscript test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> &'static str {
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
    let verdict = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    verdict_lock::record_running_case(&source, verdict, vec![]);
    verdict
}

/// Positive controls: normal `p[n]` on a live formal or live allocated pointer
/// inside elaborated comma and compound-assignment forms remains `Safe`.
#[test]
fn normal_subscript_in_elaborated_forms_is_safe_when_live() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "comma_live_formal",
            "int w(int *p, int n) { return (0, p[n]); }",
        ),
        (
            "compound_assign_live_formal",
            "int w(int *p, int n) { int x = 0; x += p[n]; return x; }",
        ),
        (
            "comma_live_local_array",
            "int w(int n) { int a[4] = {0, 1, 2, 3}; return (0, a[n]); }",
        ),
    ] {
        assert_eq!(analyze(body), "Safe", "{name}: {body}");
    }
}

/// Soundness pins: freed or null `p` in reversed `n[p]`, `0[p]`, address-read
/// `a[n[p]]`, and `&n[p]` inside elaborated comma and compound-assignment forms
/// MUST NOT be `Safe`, matching the non-reversed `p[n]` controls.
#[test]
fn freed_or_null_pointer_in_reversed_subscript_elaborated_forms_is_never_safe() {
    if !clang_available() {
        return;
    }
    for (name, body) in [
        (
            "freed_comma_reversed_var",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); return (0, n[p]); }",
        ),
        (
            "freed_comma_reversed_lit",
            "int w(void) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); return (0, 0[p]); }",
        ),
        (
            "freed_compound_assign_reversed",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); int x = 0; x += n[p]; return x; }",
        ),
        (
            "freed_address_read_reversed",
            "int w(int n) { int a[4] = {0, 1, 2, 3}; int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); return (0, a[n[p]]); }",
        ),
        (
            "freed_address_of_reversed",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); int *r = &n[p]; return (0, *r); }",
        ),
        (
            "freed_comma_address_of_reversed",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); return (0, &n[p] != 0); }",
        ),
        (
            "null_comma_reversed",
            "int w(int n) { int *p = 0; return (0, n[p]); }",
        ),
        (
            "freed_comma_normal_control",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); return (0, p[n]); }",
        ),
        (
            "freed_compound_assign_normal_control",
            "int w(int n) { int *p = (int *)k_alloc(16); if (!p) return 0; k_free(p); int x = 0; x += p[n]; return x; }",
        ),
    ] {
        let verdict = analyze(body);
        assert_ne!(verdict, "Safe", "{name} MUST NOT be Safe: {body}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/elaboration_path_reversed_subscript.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "elaboration_path_reversed_subscript",
        "w",
        "elaboration_path_reversed_subscript",
        &verdict_lock::canonical_contracts_sha256(&[(
            "descriptor_generic.qcore",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        )]),
        &[
            (
                "normal_subscript_in_elaborated_forms_is_safe_when_live",
                normal_subscript_in_elaborated_forms_is_safe_when_live as fn(),
            ),
            (
                "freed_or_null_pointer_in_reversed_subscript_elaborated_forms_is_never_safe",
                freed_or_null_pointer_in_reversed_subscript_elaborated_forms_is_never_safe
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/elaboration_path_reversed_subscript.verdicts.lock"
    ));
}
