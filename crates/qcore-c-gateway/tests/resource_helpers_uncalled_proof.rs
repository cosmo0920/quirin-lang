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

//! Card `RESOURCE-HELPERS-UNCALLED-PROOF` conformance tests.
//!
//! Verifies that uncalled and public resource helper functions are checked
//! fail-closed against their contracts and local custody obligations without
//! relying on caller sites or reachability from the entry function:
//!
//! - Positive controls (must certify `Safe` with certificate recheck):
//!   1. Valid uncalled helper with `resource_released(p, nonnull)` that frees
//!      `p` beside a clean `subject` entry certifies `Safe`.
//!   2. Valid uncalled public helper with `resource_return_owned(nullable)`
//!      that returns a fresh allocation beside a clean `subject` entry
//!      certifies `Safe`.
//!   3. Valid uncalled helper with `resource_borrowed(p)` that only borrows
//!      `p` beside a clean `subject` entry certifies `Safe`.
//!   4. Valid uncalled helper without a declared contract that cleanly
//!      acquires, uses, and releases a local resource certifies `Safe`.
//! - Fail-closed negative controls (must never certify `Safe`):
//!   5. Uncalled helper with `resource_released(p, nonnull)` that fails to
//!   release `p` (leaks its owned parameter) stays non-`Safe`.
//!   6. Uncalled helper with `resource_released(p, nonnull)` that double-frees
//!   `p` stays non-`Safe`.
//!   7. Uncalled helper with `resource_borrowed(p)` that frees `p` stays
//!   non-`Safe`.
//!   8. Uncalled helper without a declared contract that leaks a locally
//!   allocated resource stays non-`Safe` (`Unsafe`).
//!   9. Uncalled helper without a declared contract that double-frees a
//!   locally allocated resource stays non-`Safe` (`Unsafe`).
//!   10. Uncalled helper with `resource_return_owned(nullable)` that leaks a
//!   secondary local allocation before returning stays non-`Safe`.
//!   11. Direct standalone entry analysis of the uncalled helper itself
//!   certifies `Safe` for a valid body and stays non-`Safe` for leaking
//!   and double-freeing bodies.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, no `typedef enum`, and no hosted
//! `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const UNCALLED_HELPER_CONTRACTS_QV: &str = r#"
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn uncalled_release(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn uncalled_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn uncalled_inspect(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both Linux
// LP64 and Windows LLP64 without hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
void q_use(void *p);
";

const CLEAN_SUBJECT: &str = "\
void subject(void) {
    void *p = q_alloc(8);
    if (!p) { return; }
    q_use(p);
    q_free(p);
}
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_helpers_uncalled_proof.qv".to_owned(),
        UNCALLED_HELPER_CONTRACTS_QV.to_owned(),
    )]))
    .expect("resource_helpers_uncalled_proof.qv loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn analyze_unit(entry: &str, body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result =
        verdict_lock::analyze_recorded_c11(&unit, entry, &contracts(), &format!("entry: {entry}"))
            .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("Safe result must carry a certificate that rechecks");
    }
    result
}

// ---------------------------------------------------------------------------
// 1. Positive controls: valid uncalled helpers certify Safe
// ---------------------------------------------------------------------------

#[test]
fn valid_uncalled_contracted_release_helper_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void uncalled_release(void *p) {{\n\
             \tq_free(p);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "valid uncalled release helper beside clean subject must certify Safe, got {result:?}"
    );
}

#[test]
fn valid_uncalled_public_alloc_helper_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void *uncalled_alloc(size_t n) {{\n\
             \tvoid *p = q_alloc(n);\n\
             \treturn p;\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "valid uncalled public allocating helper beside clean subject must certify Safe, got {result:?}"
    );
}

#[test]
fn valid_uncalled_contracted_borrow_helper_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void uncalled_inspect(void *p) {{\n\
             \tq_use(p);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "valid uncalled borrow helper beside clean subject must certify Safe, got {result:?}"
    );
}

#[test]
fn valid_uncalled_uncontracted_local_helper_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "static void uncalled_local_clean(void) {{\n\
             \tvoid *q = q_alloc(8);\n\
             \tif (!q) {{ return; }}\n\
             \tq_use(q);\n\
             \tq_free(q);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "valid uncalled local helper beside clean subject must certify Safe, got {result:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Fail-closed negative controls: defective uncalled helpers stay non-Safe
// ---------------------------------------------------------------------------

#[test]
fn uncalled_release_helper_leaking_parameter_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void uncalled_release(void *p) {{\n\
             \tq_use(p);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncalled helper with resource_released(p, nonnull) that leaks p must never certify Safe, got {result:?}"
    );
}

#[test]
fn uncalled_release_helper_double_freeing_parameter_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void uncalled_release(void *p) {{\n\
             \tq_free(p);\n\
             \tq_free(p);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncalled helper with resource_released(p, nonnull) that double-frees p must never certify Safe, got {result:?}"
    );
}

#[test]
fn uncalled_borrow_helper_freeing_parameter_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void uncalled_inspect(void *p) {{\n\
             \tq_free(p);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncalled helper with resource_borrowed(p) that frees p must never certify Safe, got {result:?}"
    );
}

#[test]
fn uncalled_local_helper_leaking_allocation_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "static void uncalled_leak(void) {{\n\
             \tvoid *q = q_alloc(8);\n\
             \tif (!q) {{ return; }}\n\
             \tq_use(q);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "uncalled helper leaking a local allocation must report Unsafe, got {result:?}"
    );
}

#[test]
fn uncalled_local_helper_double_freeing_allocation_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "static void uncalled_double_free(void) {{\n\
             \tvoid *q = q_alloc(8);\n\
             \tif (!q) {{ return; }}\n\
             \tq_free(q);\n\
             \tq_free(q);\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "uncalled helper double-freeing a local allocation must report Unsafe, got {result:?}"
    );
}

#[test]
fn uncalled_alloc_helper_leaking_secondary_allocation_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_unit(
        "subject",
        &format!(
            "void *uncalled_alloc(size_t n) {{\n\
             \tvoid *a = q_alloc(n);\n\
             \tvoid *b = q_alloc(n);\n\
             \tif (!a) {{\n\
             \t\tif (b) {{ q_free(b); }}\n\
             \t\treturn 0;\n\
             \t}}\n\
             \treturn a;\n\
             }}\n\
             {CLEAN_SUBJECT}"
        ),
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncalled allocating helper leaking secondary allocation b must never certify Safe, got {result:?}"
    );
}

#[test]
fn standalone_helper_as_entry_checks_contract_without_callers() {
    if !clang_available() {
        return;
    }

    let valid = analyze_unit(
        "uncalled_release",
        "void uncalled_release(void *p) {\n\
         \tq_free(p);\n\
         }",
    );
    assert!(
        matches!(valid, UnrestrictedLegacyResult::Safe(_)),
        "valid standalone release helper analyzed without callers must certify Safe, got {valid:?}"
    );

    let leaking = analyze_unit(
        "uncalled_release",
        "void uncalled_release(void *p) {\n\
         \tq_use(p);\n\
         }",
    );
    assert!(
        !matches!(leaking, UnrestrictedLegacyResult::Safe(_)),
        "leaking standalone release helper analyzed without callers must stay non-Safe, got {leaking:?}"
    );

    let double_free = analyze_unit(
        "uncalled_release",
        "void uncalled_release(void *p) {\n\
         \tq_free(p);\n\
         \tq_free(p);\n\
         }",
    );
    assert!(
        !matches!(double_free, UnrestrictedLegacyResult::Safe(_)),
        "double-freeing standalone release helper analyzed without callers must stay non-Safe, got {double_free:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/resource_helpers_uncalled_proof.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "resource_helpers_uncalled_proof",
        "per-case",
        "resource_helpers_uncalled_proof",
        &verdict_lock::canonical_contracts_sha256(&[(
            "resource_helpers_uncalled_proof.qv",
            UNCALLED_HELPER_CONTRACTS_QV,
        )]),
        &[
            (
                "valid_uncalled_contracted_release_helper_certifies_safe",
                valid_uncalled_contracted_release_helper_certifies_safe as fn(),
            ),
            (
                "valid_uncalled_public_alloc_helper_certifies_safe",
                valid_uncalled_public_alloc_helper_certifies_safe as fn(),
            ),
            (
                "valid_uncalled_contracted_borrow_helper_certifies_safe",
                valid_uncalled_contracted_borrow_helper_certifies_safe as fn(),
            ),
            (
                "valid_uncalled_uncontracted_local_helper_certifies_safe",
                valid_uncalled_uncontracted_local_helper_certifies_safe as fn(),
            ),
            (
                "uncalled_release_helper_leaking_parameter_stays_non_safe",
                uncalled_release_helper_leaking_parameter_stays_non_safe as fn(),
            ),
            (
                "uncalled_release_helper_double_freeing_parameter_stays_non_safe",
                uncalled_release_helper_double_freeing_parameter_stays_non_safe as fn(),
            ),
            (
                "uncalled_borrow_helper_freeing_parameter_stays_non_safe",
                uncalled_borrow_helper_freeing_parameter_stays_non_safe as fn(),
            ),
            (
                "uncalled_local_helper_leaking_allocation_stays_non_safe",
                uncalled_local_helper_leaking_allocation_stays_non_safe as fn(),
            ),
            (
                "uncalled_local_helper_double_freeing_allocation_stays_non_safe",
                uncalled_local_helper_double_freeing_allocation_stays_non_safe as fn(),
            ),
            (
                "uncalled_alloc_helper_leaking_secondary_allocation_stays_non_safe",
                uncalled_alloc_helper_leaking_secondary_allocation_stays_non_safe as fn(),
            ),
            (
                "standalone_helper_as_entry_checks_contract_without_callers",
                standalone_helper_as_entry_checks_contract_without_callers as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/resource_helpers_uncalled_proof.verdicts.lock"
    ));
}
