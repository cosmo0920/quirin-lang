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

//! Card **CG13-UNION-PUNNING-FLOW-INSENSITIVE** — gateway rule 10w
//! (`crates/qcore-c-gateway/src/union_bitfield.rs`, `punned` and `decide_path`)
//! refuses any union pointer read (or pointer loaded through a union member to
//! read through) whenever the function stores through, increments, decrements,
//! or takes the address of another member of a union of the same record
//! anywhere in the function (before, after, or in another branch), or writes
//! or addresses a whole object of its type.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) and one
//! function per `source` string so every contract position reads identically
//! on LP64 Linux and LLP64 Windows.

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
extern fn u_observe(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows;
// no plain `long` and no `typedef enum`.
const DECLARATIONS: &str = "\
void u_observe(const void *p);\n\
struct u_box { int val; };\n\
union u_val { int tag; __SIZE_TYPE__ len; int arr[4]; void *ptr; struct u_box *box; };\n\
struct u_holder { union u_val u; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "union_punning_boundary.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent union punning boundary test: {reason}");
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

fn assert_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "expected Unknown (non-Safe) for `{label}`, got {result:?}\n{body}"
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

// -- Negative fail-closed: flow- and tag-insensitive punning refusals ---------

#[test]
fn pointer_read_after_other_member_write_refuses() {
    assert_unknown(
        "other member written before pointer read",
        "void w(union u_val *u) { u->tag = 1; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_before_other_member_write_refuses() {
    assert_unknown(
        "other member written after pointer read (flow-insensitive)",
        "void w(union u_val *u) { void *x = u->ptr; (void)x; u->tag = 1; }",
    );
}

#[test]
fn pointer_read_with_other_member_write_in_other_branch_refuses() {
    assert_unknown(
        "other member written in sibling branch (flow-insensitive)",
        "void w(union u_val *u, int flag) { \
         if (flag) { u->tag = 1; } else { void *x = u->ptr; (void)x; } }",
    );
}

#[test]
fn pointer_read_with_other_member_compound_assign_refuses() {
    assert_unknown(
        "other member compound-assigned",
        "void w(union u_val *u) { u->tag += 1; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_with_other_member_increment_refuses() {
    assert_unknown(
        "other member post-incremented",
        "void w(union u_val *u) { u->tag++; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_with_other_member_prefix_decrement_refuses() {
    assert_unknown(
        "other member pre-decremented",
        "void w(union u_val *u) { --u->tag; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_with_other_member_address_taken_refuses() {
    assert_unknown(
        "other member address taken",
        "void w(union u_val *u) { u_observe(&u->tag); void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_with_whole_union_write_refuses() {
    assert_unknown(
        "whole union object written",
        "void w(union u_val *u, union u_val v) { *u = v; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn const_union_pointer_read_with_whole_union_address_taken_refuses() {
    assert_unknown(
        "const union pointer read while non-const whole union address is taken",
        "void w(const union u_val *u, struct u_holder *h) { \
         u_observe(&h->u); void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_read_with_other_member_offset_write_refuses() {
    assert_unknown(
        "other member array element written via pointer-offset arithmetic",
        "void w(union u_val *u) { *(u->arr + 1) = 1; void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn pointer_hop_read_with_other_member_write_refuses() {
    assert_unknown(
        "pointer loaded through union member to read through after sibling write",
        "int w(union u_val *u) { u->tag = 1; return u->box->val; }",
    );
}

#[test]
fn pointer_read_with_other_instance_same_union_write_refuses() {
    assert_unknown(
        "other union object of the same record type written (tag-insensitive)",
        "void w(union u_val *u, union u_val *other) { \
         other->tag = 1; void *x = u->ptr; (void)x; }",
    );
}

// -- Positive controls: unpunned scalar and pointer reads remain Safe ---------

#[test]
fn unpunned_union_scalar_read_is_safe() {
    assert_safe(
        "union scalar read with no pointer punning",
        "int w(union u_val *u) { return u->tag; }",
    );
}

#[test]
fn union_scalar_read_after_scalar_write_is_safe() {
    assert_safe(
        "union scalar read after scalar write",
        "int w(union u_val *u) { u->tag = 7; return u->tag; }",
    );
}

#[test]
fn unpunned_union_pointer_read_is_safe() {
    assert_safe(
        "union pointer read when no other member is written or addressed",
        "void w(union u_val *u) { void *x = u->ptr; (void)x; }",
    );
}

#[test]
fn unpunned_union_pointer_read_observed_is_safe() {
    assert_safe(
        "union pointer read passed to borrowed observer when unpunned",
        "void w(union u_val *u) { u_observe(u->ptr); }",
    );
}

#[test]
fn unpunned_union_pointer_hop_read_is_safe() {
    assert_safe(
        "pointer loaded through union member to read through when unpunned",
        "int w(union u_val *u) { return u->box->val; }",
    );
}

#[test]
fn unpunned_const_union_pointer_read_is_safe() {
    assert_safe(
        "const union pointer read when no sibling or whole union is written or addressed",
        "void w(const union u_val *u) { u_observe(u->ptr); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/union_punning_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "union_punning_boundary",
        "w",
        "union_punning_boundary",
        &verdict_lock::canonical_contracts_sha256(&[("union_punning_boundary.qcore", CONTRACTS)]),
        &[
            (
                "pointer_read_after_other_member_write_refuses",
                pointer_read_after_other_member_write_refuses as fn(),
            ),
            (
                "pointer_read_before_other_member_write_refuses",
                pointer_read_before_other_member_write_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_write_in_other_branch_refuses",
                pointer_read_with_other_member_write_in_other_branch_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_compound_assign_refuses",
                pointer_read_with_other_member_compound_assign_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_increment_refuses",
                pointer_read_with_other_member_increment_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_prefix_decrement_refuses",
                pointer_read_with_other_member_prefix_decrement_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_address_taken_refuses",
                pointer_read_with_other_member_address_taken_refuses as fn(),
            ),
            (
                "pointer_read_with_whole_union_write_refuses",
                pointer_read_with_whole_union_write_refuses as fn(),
            ),
            (
                "const_union_pointer_read_with_whole_union_address_taken_refuses",
                const_union_pointer_read_with_whole_union_address_taken_refuses as fn(),
            ),
            (
                "pointer_read_with_other_member_offset_write_refuses",
                pointer_read_with_other_member_offset_write_refuses as fn(),
            ),
            (
                "pointer_hop_read_with_other_member_write_refuses",
                pointer_hop_read_with_other_member_write_refuses as fn(),
            ),
            (
                "pointer_read_with_other_instance_same_union_write_refuses",
                pointer_read_with_other_instance_same_union_write_refuses as fn(),
            ),
            (
                "unpunned_union_scalar_read_is_safe",
                unpunned_union_scalar_read_is_safe as fn(),
            ),
            (
                "union_scalar_read_after_scalar_write_is_safe",
                union_scalar_read_after_scalar_write_is_safe as fn(),
            ),
            (
                "unpunned_union_pointer_read_is_safe",
                unpunned_union_pointer_read_is_safe as fn(),
            ),
            (
                "unpunned_union_pointer_read_observed_is_safe",
                unpunned_union_pointer_read_observed_is_safe as fn(),
            ),
            (
                "unpunned_union_pointer_hop_read_is_safe",
                unpunned_union_pointer_hop_read_is_safe as fn(),
            ),
            (
                "unpunned_const_union_pointer_read_is_safe",
                unpunned_const_union_pointer_read_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/union_punning_boundary.verdicts.lock"));
}
