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

//! Card **W44-CALL-ARGUMENT-CUSTODY-POSITION**: LLP64-safe boundary conformance
//! suite verifying that indirect actuals (`p->buf`, `p->next->buf`, `*pp`,
//! `arr[i]`, `&p->buf`) at custody-taking positions (`Owned`, `Consumed`,
//! `Released` non-member-release, `Out`, `Stored`, `Removed`) stay refused
//! fail-closed (never `Safe`), while indirect actuals (`p->count`, `&p->sub`)
//! at `Borrowed` (and declared variadic-tail) positions certify `Safe` with
//! certificate recheck.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` (no plain `long`/`unsigned
//! long` at contract positions, no `typedef enum`, and no hosted headers) so
//! they read identically on LP64 Linux and LLP64 Windows MSVC. Each test passes
//! one subject function per `source` string.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;

extern fn x_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn x_free_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn x_touch_owned(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_return_none();
};

extern fn x_consume(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};

extern fn x_produce_out(out: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nonnull);
    ensures normal resource_return_none();
};

extern fn x_store(owner: ptr<mut, u8>, item: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(owner, nonnull);
    ensures normal resource_stored(item, owner, nonnull);
    ensures normal resource_return_none();
};

extern fn x_remove(owner: ptr<mut, u8>, item: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(owner, nonnull);
    ensures normal resource_removed(item, owner, nonnull);
    ensures normal resource_return_none();
};

extern fn x_borrow_int(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn x_borrow_ptr(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn x_log(fmt: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fmt);
    ensures normal resource_return_none();
    ensures normal resource_variadic_data_tail();
};
";

/// LLP64-safe declarations: `__SIZE_TYPE__` keeps `size_t` identical to Clang's
/// target model on both LP64 Linux and LLP64 Windows MSVC.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct x_sub { int tag; };
struct x_node {
    int count;
    char *buf;
    char **slot;
    struct x_node *next;
    struct x_sub sub;
};
void *x_alloc(size_t n);
void x_free(void *p);
void x_free_nonnull(void *p);
void x_touch_owned(void *p);
void x_consume(void *p);
void x_produce_out(char **out);
void x_store(void *owner, void *item);
void x_remove(void *owner, void *item);
void x_borrow_int(int n);
void x_borrow_ptr(void *p);
void x_log(const char *fmt, ...);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_argument_custody_position.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic custody-position contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent call-argument-custody-position test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    match &result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary.functions["w"].clone(),
        UnrestrictedLegacyResult::Unsafe(summary) => summary.functions["w"].clone(),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions["w"].clone(),
        other => panic!("no summary for `w`: {other:?}"),
    }
}

fn assert_non_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let summary = analyze(body);
    assert!(
        matches!(
            summary.status,
            AnalysisStatus::Unknown | AnalysisStatus::Unsafe
        ),
        "{label}: expected Unknown or Unsafe (fail-closed, never Safe), got {:?} with diagnostics {:?}\n{body}",
        summary.status,
        summary.diagnostics,
    );
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let summary = analyze(body);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "{label}: expected Safe, got {:?} with diagnostics {:?}\n{body}",
        summary.status,
        summary.diagnostics,
    );
    assert!(
        summary.diagnostics.is_empty(),
        "{label}: expected empty diagnostics for Safe, got {:?}\n{body}",
        summary.diagnostics,
    );
}

// -- Negative fail-closed: Owned position ------------------------------------

#[test]
fn indirect_actuals_at_owned_position_stay_refused() {
    for (label, body) in [
        (
            "Owned with member read `p->buf`",
            "void w(struct x_node *p) { x_touch_owned(p->buf); }",
        ),
        (
            "Owned with chain read `p->next->buf`",
            "void w(struct x_node *p) { x_touch_owned(p->next->buf); }",
        ),
        (
            "Owned with deref `*pp`",
            "void w(char **pp) { x_touch_owned(*pp); }",
        ),
        (
            "Owned with subscript `arr[i]`",
            "void w(char **arr, int i) { x_touch_owned(arr[i]); }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Negative fail-closed: Consumed position ---------------------------------

#[test]
fn indirect_actuals_at_consumed_position_stay_refused() {
    for (label, body) in [
        (
            "Consumed with member read `p->buf`",
            "void w(struct x_node *p) { x_consume(p->buf); }",
        ),
        (
            "Consumed with chain read `p->next->buf`",
            "void w(struct x_node *p) { x_consume(p->next->buf); }",
        ),
        (
            "Consumed with deref `*pp`",
            "void w(char **pp) { x_consume(*pp); }",
        ),
        (
            "Consumed with subscript `arr[i]`",
            "void w(char **arr, int i) { x_consume(arr[i]); }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Negative fail-closed: Released position (non-member-release) ------------

#[test]
fn indirect_actuals_at_released_position_stay_refused() {
    for (label, body) in [
        (
            "Released (unguarded nonnull) with member read `p->buf`",
            "void w(struct x_node *p) { x_free_nonnull(p->buf); }",
        ),
        (
            "Released (unguarded nonnull) with chain read `p->next->buf`",
            "void w(struct x_node *p) { x_free_nonnull(p->next->buf); }",
        ),
        (
            "Released with deref `*pp`",
            "void w(char **pp) { x_free(*pp); }",
        ),
        (
            "Released with subscript `arr[i]`",
            "void w(char **arr, int i) { x_free(arr[i]); }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Negative fail-closed: Out position --------------------------------------

#[test]
fn indirect_actuals_at_out_position_stay_refused() {
    for (label, body) in [
        (
            "Out with member read `p->slot`",
            "void w(struct x_node *p) { x_produce_out(p->slot); }",
        ),
        (
            "Out with chain read `p->next->slot`",
            "void w(struct x_node *p) { x_produce_out(p->next->slot); }",
        ),
        (
            "Out with deref `*ppp`",
            "void w(char ***ppp) { x_produce_out(*ppp); }",
        ),
        (
            "Out with subscript `slots[i]`",
            "void w(char ***slots, int i) { x_produce_out(slots[i]); }",
        ),
        (
            "Out with local struct member address `&s.buf` without freeing",
            "void w(void) { struct x_node s; x_produce_out(&s.buf); }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Negative fail-closed: Stored position -----------------------------------

#[test]
fn indirect_actuals_at_stored_position_stay_refused() {
    for (label, body) in [
        (
            "Stored with member read `p->buf`",
            "void w(struct x_node *p) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_store(owner, p->buf); \
                x_free(owner); \
             }",
        ),
        (
            "Stored with chain read `p->next->buf`",
            "void w(struct x_node *p) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_store(owner, p->next->buf); \
                x_free(owner); \
             }",
        ),
        (
            "Stored with deref `*pp`",
            "void w(char **pp) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_store(owner, *pp); \
                x_free(owner); \
             }",
        ),
        (
            "Stored with subscript `arr[i]`",
            "void w(char **arr, int i) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_store(owner, arr[i]); \
                x_free(owner); \
             }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Negative fail-closed: Removed position ----------------------------------

#[test]
fn indirect_actuals_at_removed_position_stay_refused() {
    for (label, body) in [
        (
            "Removed with member read `p->buf`",
            "void w(struct x_node *p) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_remove(owner, p->buf); \
                x_free(owner); \
             }",
        ),
        (
            "Removed with chain read `p->next->buf`",
            "void w(struct x_node *p) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_remove(owner, p->next->buf); \
                x_free(owner); \
             }",
        ),
        (
            "Removed with deref `*pp`",
            "void w(char **pp) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_remove(owner, *pp); \
                x_free(owner); \
             }",
        ),
        (
            "Removed with subscript `arr[i]`",
            "void w(char **arr, int i) { \
                void *owner = x_alloc(8); \
                if (!owner) return; \
                x_remove(owner, arr[i]); \
                x_free(owner); \
             }",
        ),
    ] {
        assert_non_safe(label, body);
    }
}

// -- Positive controls: Borrowed and variadic-tail positions -----------------

#[test]
fn indirect_actuals_at_borrowed_position_certify_safe() {
    assert_safe(
        "Borrowed scalar member read `p->count`",
        "void w(struct x_node *p) { x_borrow_int(p->count); }",
    );
    assert_safe(
        "Borrowed sub-object member address `&p->sub`",
        "void w(struct x_node *p) { x_borrow_ptr(&p->sub); }",
    );
    assert_safe(
        "Borrowed member read `p->count` and sub-object address `&p->sub` together",
        "void w(struct x_node *p) { x_borrow_int(p->count); x_borrow_ptr(&p->sub); }",
    );
}

#[test]
fn indirect_actuals_at_variadic_tail_certify_safe() {
    assert_safe(
        "Declared variadic data tail with `p->count` and `p->buf`",
        "void w(struct x_node *p) { x_log(\"%d %s\", p->count, p->buf); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/call_argument_custody_position.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_argument_custody_position",
        "w",
        "call_argument_custody_position",
        &verdict_lock::canonical_contracts_sha256(&[(
            "call_argument_custody_position.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "indirect_actuals_at_owned_position_stay_refused",
                indirect_actuals_at_owned_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_consumed_position_stay_refused",
                indirect_actuals_at_consumed_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_released_position_stay_refused",
                indirect_actuals_at_released_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_out_position_stay_refused",
                indirect_actuals_at_out_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_stored_position_stay_refused",
                indirect_actuals_at_stored_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_removed_position_stay_refused",
                indirect_actuals_at_removed_position_stay_refused as fn(),
            ),
            (
                "indirect_actuals_at_borrowed_position_certify_safe",
                indirect_actuals_at_borrowed_position_certify_safe as fn(),
            ),
            (
                "indirect_actuals_at_variadic_tail_certify_safe",
                indirect_actuals_at_variadic_tail_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/call_argument_custody_position.verdicts.lock"
    ));
}
