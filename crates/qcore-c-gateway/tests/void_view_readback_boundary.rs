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

//! Card **CG12-READBACK-NO-STORE-BASE** (gateway rule 11j): a `void *` member
//! read back through an owner that is not an admitted store base stays a
//! target-free borrowed alias with no guessed identity.
//!
//! Negative fail-closed controls:
//! - reading `void *p = formal->data; x_free(p);` (formal owner -> no guessed
//!   identity, release refuses fail-closed),
//! - reading `void *p = elem->data; x_free(p);` (array-element owner -> no
//!   guessed identity, release refuses fail-closed),
//! - reading back after an intervening uncontracted call (either taking the
//!   owner or an unrelated opaque call) -> non-`Safe`,
//! - reading back after the owner reaches another callee (`observe(h)`).
//!
//! Positive controls:
//! - borrowing `void *p = formal->data; observe(p);` (read-only borrowed use)
//!   -> `Safe` with certificate recheck,
//! - reading back from an admitted store base without intervening calls and
//!   releasing the stored identity -> `Safe` with certificate recheck.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) so every
//! contract position reads identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn observe(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void observe(void *p);\n\
void uncontracted_touch(void);\n\
struct payload { int value; };\n\
struct holder { int tag; void *data; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "void_view_readback_boundary.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent void-view readback boundary test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn assert_non_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for `{label}`, got Safe\n{body}"
    );
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for `{label}`, got {other:?}\n{body}"),
    }
}

// -- Negative fail-closed: non-admitted owners stay target-free ---------------

#[test]
fn formal_owner_void_readback_release_refuses() {
    assert_non_safe(
        "`void *p = formal->data; x_free(p);`",
        "void w(struct holder *formal) { void *p = formal->data; x_free(p); }",
    );
}

#[test]
fn formal_owner_typed_readback_release_refuses() {
    assert_non_safe(
        "`struct payload *p = (struct payload *) formal->data; x_free(p);`",
        "void w(struct holder *formal) { struct payload *p = (struct payload *) formal->data; x_free(p); }",
    );
}

#[test]
fn array_element_pointer_void_readback_release_refuses() {
    assert_non_safe(
        "`struct holder *elem = arr[i]; void *p = elem->data; x_free(p);`",
        "void w(struct holder **arr, __SIZE_TYPE__ i) { struct holder *elem = arr[i]; void *p = elem->data; x_free(p); }",
    );
}

#[test]
fn array_element_direct_void_readback_release_refuses() {
    assert_non_safe(
        "`void *p = elem->data; x_free(p);` via `&arr[i]`",
        "void w(struct holder *arr, __SIZE_TYPE__ i) { struct holder *elem = &arr[i]; void *p = elem->data; x_free(p); }",
    );
}

#[test]
fn readback_after_intervening_uncontracted_call_refuses() {
    assert_non_safe(
        "store, intervening `uncontracted_touch()`, readback and release",
        "void w(void) { struct holder *h = x_alloc(16); \
         struct payload *t = x_alloc(8); h->data = t; \
         uncontracted_touch(); struct payload *p = h->data; x_free(p); h->data = 0; x_free(h); }",
    );
}

#[test]
fn readback_after_owner_reaches_another_callee_refuses() {
    assert_non_safe(
        "store, `observe(h)` (owner escapes), readback and release",
        "void w(void) { struct holder *h = x_alloc(16); \
         struct payload *t = x_alloc(8); h->data = t; \
         observe(h); struct payload *p = h->data; x_free(p); h->data = 0; x_free(h); }",
    );
}

// -- Positive controls: read-only borrow and sound admitted readback ----------

#[test]
fn formal_owner_void_readback_borrowed_observe_is_safe() {
    assert_safe(
        "`void *p = formal->data; observe(p);`",
        "void w(struct holder *formal) { void *p = formal->data; observe(p); }",
    );
}

#[test]
fn formal_owner_typed_readback_borrowed_observe_is_safe() {
    assert_safe(
        "`struct payload *p = (struct payload *) formal->data; observe(p);`",
        "void w(struct holder *formal) { struct payload *p = (struct payload *) formal->data; observe(p); }",
    );
}

#[test]
fn admitted_store_base_readback_recovers_stored_identity_is_safe() {
    assert_safe(
        "admitted store base stores `t`, reads back `p = h->data`, frees `p`, clears `h->data`, frees `h`",
        "void w(void) { struct holder *h = x_alloc(16); \
         struct payload *t = x_alloc(8); h->data = t; \
         struct payload *p = h->data; x_free(p); h->data = 0; x_free(h); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/void_view_readback_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "void_view_readback_boundary",
        "w",
        "void_view_readback_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "void_view_readback_boundary.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "formal_owner_void_readback_release_refuses",
                formal_owner_void_readback_release_refuses as fn(),
            ),
            (
                "formal_owner_typed_readback_release_refuses",
                formal_owner_typed_readback_release_refuses as fn(),
            ),
            (
                "array_element_pointer_void_readback_release_refuses",
                array_element_pointer_void_readback_release_refuses as fn(),
            ),
            (
                "array_element_direct_void_readback_release_refuses",
                array_element_direct_void_readback_release_refuses as fn(),
            ),
            (
                "readback_after_intervening_uncontracted_call_refuses",
                readback_after_intervening_uncontracted_call_refuses as fn(),
            ),
            (
                "readback_after_owner_reaches_another_callee_refuses",
                readback_after_owner_reaches_another_callee_refuses as fn(),
            ),
            (
                "formal_owner_void_readback_borrowed_observe_is_safe",
                formal_owner_void_readback_borrowed_observe_is_safe as fn(),
            ),
            (
                "formal_owner_typed_readback_borrowed_observe_is_safe",
                formal_owner_typed_readback_borrowed_observe_is_safe as fn(),
            ),
            (
                "admitted_store_base_readback_recovers_stored_identity_is_safe",
                admitted_store_base_readback_recovers_stored_identity_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/void_view_readback_boundary.verdicts.lock"
    ));
}
