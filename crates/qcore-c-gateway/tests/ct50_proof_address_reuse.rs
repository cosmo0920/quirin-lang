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

//! Card `CT50-PROOF-ADDRESS-REUSE-UNPROVED` conformance tests.
//!
//! Verifies capability/generation separation across address reuse (`q_free(p);
//! void *q = q_alloc(8);`, the ABA / `MAP_FIXED_NOREPLACE` scenario):
//!
//! - Fail-closed negative controls (must never certify `Safe`):
//!   1. Passing stale pointer `p` to a contracted borrow (`q_use(p)`) after
//!      `q_free(p); void *q = q_alloc(8);` stays non-`Safe`.
//!   2. Passing stale pointer `p` to `q_use(p)` inside `if (p == q)` stays
//!      non-`Safe` (numeric pointer equality never resurrects stale `p`).
//!   3. Freeing stale pointer `p` again (`q_free(p)`) after `q_free(p);
//!      void *q = q_alloc(8);` stays non-`Safe` (`Unsafe` double-release).
//!   4. Freeing stale pointer `p` inside `if (p == q)` instead of freeing `q`
//!      stays non-`Safe` (double-release of `p` and leak of `q`).
//!   5. Dereferencing stale pointer `p` (read or write) after `q_free(p);
//!      void *q = q_alloc(8);`, both directly and inside `if (p == q)`, stays
//!      non-`Safe`.
//! - Positive controls (must certify `Safe` with certificate recheck):
//!   6. Using and freeing only the fresh allocation `q` after `q_free(p)`
//!   certifies `Safe`.
//!   7. Rebinding the variable `p` itself to a fresh `q_alloc(8)` after
//!   `q_free(p)`, then using and freeing `p`, certifies `Safe`.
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

const ADDRESS_REUSE_CONTRACTS_QV: &str = r#"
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
"#;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both Linux
// LP64 and Windows LLP64 without hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
void q_use(void *p);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ct50_proof_address_reuse.qv".to_owned(),
        ADDRESS_REUSE_CONTRACTS_QV.to_owned(),
    )]))
    .expect("ct50_proof_address_reuse.qv loads")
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

fn analyze_subject(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = verdict_lock::analyze_recorded_c11(&unit, "subject", &contracts(), "")
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("Safe result must carry a certificate that rechecks");
    }
    result
}

// ---------------------------------------------------------------------------
// 1. Fail-closed negative controls: stale pointer after free + fresh alloc
// ---------------------------------------------------------------------------

#[test]
fn stale_borrowed_use_after_free_and_fresh_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tvoid *q = q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tq_use(p);\n\
         \tq_free(q);\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "stale q_use(p) after q_free(p) + fresh q_alloc(8) must never certify Safe, got {result:?}"
    );
}

#[test]
fn stale_borrowed_use_under_pointer_equality_guard_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tvoid *q = q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tif (p == q) {\n\
         \t\tq_use(p);\n\
         \t}\n\
         \tq_free(q);\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "testing if (p == q) must never resurrect stale capability p for q_use(p), got {result:?}"
    );
}

#[test]
fn stale_double_free_after_fresh_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tvoid *q = q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tq_free(p);\n\
         \tq_free(q);\n\
         }",
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "freeing stale p after q_free(p) + fresh q_alloc(8) must report Unsafe, got {result:?}"
    );
}

#[test]
fn stale_free_under_pointer_equality_guard_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tvoid *q = q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tif (p == q) {\n\
         \t\tq_free(p);\n\
         \t} else {\n\
         \t\tq_free(q);\n\
         \t}\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "freeing stale p under if (p == q) must never certify Safe, got {result:?}"
    );
}

#[test]
fn stale_dereference_after_free_and_fresh_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }

    let direct_read = analyze_subject(
        "unsigned char subject(void) {\n\
         \tunsigned char *p = (unsigned char *)q_alloc(8);\n\
         \tif (!p) { return 0; }\n\
         \tq_free(p);\n\
         \tunsigned char *q = (unsigned char *)q_alloc(8);\n\
         \tif (!q) { return 0; }\n\
         \tunsigned char v = p[0];\n\
         \tq_free(q);\n\
         \treturn v;\n\
         }",
    );
    assert!(
        !matches!(direct_read, UnrestrictedLegacyResult::Safe(_)),
        "reading through stale p after q_free(p) + fresh q_alloc(8) must stay non-Safe, got {direct_read:?}"
    );

    let guarded_write = analyze_subject(
        "void subject(void) {\n\
         \tunsigned char *p = (unsigned char *)q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tunsigned char *q = (unsigned char *)q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tif (p == q) {\n\
         \t\tp[0] = 1;\n\
         \t}\n\
         \tq_free(q);\n\
         }",
    );
    assert!(
        !matches!(guarded_write, UnrestrictedLegacyResult::Safe(_)),
        "writing through stale p under if (p == q) must stay non-Safe, got {guarded_write:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Positive controls: fresh generation only certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn fresh_allocation_only_use_and_free_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tvoid *q = q_alloc(8);\n\
         \tif (!q) { return; }\n\
         \tq_use(q);\n\
         \tq_free(q);\n\
         }",
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "using and freeing only the fresh allocation q after q_free(p) must certify Safe, got {result:?}"
    );
}

#[test]
fn rebound_pointer_variable_with_fresh_allocation_certifies_safe() {
    if !clang_available() {
        return;
    }

    let result = analyze_subject(
        "void subject(void) {\n\
         \tvoid *p = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_free(p);\n\
         \tp = q_alloc(8);\n\
         \tif (!p) { return; }\n\
         \tq_use(p);\n\
         \tq_free(p);\n\
         }",
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "rebinding p to a fresh q_alloc(8) after q_free(p) and using+freeing p must certify Safe, got {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/ct50_proof_address_reuse.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ct50_proof_address_reuse",
        "subject",
        "ct50_proof_address_reuse",
        &verdict_lock::canonical_contracts_sha256(&[(
            "ct50_proof_address_reuse.qv",
            ADDRESS_REUSE_CONTRACTS_QV,
        )]),
        &[
            (
                "stale_borrowed_use_after_free_and_fresh_alloc_stays_non_safe",
                stale_borrowed_use_after_free_and_fresh_alloc_stays_non_safe as fn(),
            ),
            (
                "stale_borrowed_use_under_pointer_equality_guard_stays_non_safe",
                stale_borrowed_use_under_pointer_equality_guard_stays_non_safe as fn(),
            ),
            (
                "stale_double_free_after_fresh_alloc_stays_non_safe",
                stale_double_free_after_fresh_alloc_stays_non_safe as fn(),
            ),
            (
                "stale_free_under_pointer_equality_guard_stays_non_safe",
                stale_free_under_pointer_equality_guard_stays_non_safe as fn(),
            ),
            (
                "stale_dereference_after_free_and_fresh_alloc_stays_non_safe",
                stale_dereference_after_free_and_fresh_alloc_stays_non_safe as fn(),
            ),
            (
                "fresh_allocation_only_use_and_free_certifies_safe",
                fresh_allocation_only_use_and_free_certifies_safe as fn(),
            ),
            (
                "rebound_pointer_variable_with_fresh_allocation_certifies_safe",
                rebound_pointer_variable_with_fresh_allocation_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ct50_proof_address_reuse.verdicts.lock"));
}
