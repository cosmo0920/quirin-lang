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

//! Card **CG18-CROSS-OBJECT-PATH-PAIRS** — an unsequenced pair of members of
//! two different objects stays refused fail-closed: no gateway route takes
//! `P-DISTINCT-ALLOCATIONS-DISJOINT`
//! (`crates/qcore-c-gateway/src/footprint_connection.rs`,
//! `crates/qcore-c-gateway/src/elaboration.rs`, rule 11k).
//!
//! * **Negative fail-closed:** unsequenced write/write and write/read pairs
//!   across two distinct pointer formals (`a->x` and `b->x`, or `a->x` and
//!   `b->y`) or two distinct allocations stay non-`Safe`.
//! * **Positive controls:** sequenced statements (`a->x = b->x; b->x++;`),
//!   comma-sequenced updates, and distinct `struct` fields of the same base
//!   object (`a->x = a->y++;`) are `Safe` with rechecked certificates.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) so every
//! contract position reads identically on LP64 Linux and LLP64 Windows.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_combine(left: i32, right: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(left);\n\
           ensures normal resource_borrowed(right);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
struct x_pair { int x; int y; };\n\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
int x_combine(int left, int right);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "cross_object_path_pairs.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent cross-object path pairs test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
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

// -- Negative fail-closed: unsequenced conflicting pairs across two objects --

#[test]
fn unsequenced_write_and_postinc_same_field_two_formals_refuses() {
    assert_non_safe(
        "`a->x = b->x++` across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { a->x = b->x++; return 0; }",
    );
}

#[test]
fn unsequenced_write_and_postinc_distinct_fields_two_formals_refuses() {
    assert_non_safe(
        "`a->x = b->y++` across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { a->x = b->y++; return 0; }",
    );
}

#[test]
fn unsequenced_two_assignments_in_addition_two_formals_refuses() {
    assert_non_safe(
        "`(a->x = 1) + (b->x = 2)` across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { int r = (a->x = 1) + (b->x = 2); return r; }",
    );
}

#[test]
fn unsequenced_two_assignments_distinct_fields_in_addition_refuses() {
    assert_non_safe(
        "`(a->x = 1) + (b->y = 2)` across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { int r = (a->x = 1) + (b->y = 2); return r; }",
    );
}

#[test]
fn unsequenced_write_and_read_in_addition_two_formals_refuses() {
    assert_non_safe(
        "`(a->x = 1) + b->x` write/read across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { int r = (a->x = 1) + b->x; return r; }",
    );
}

#[test]
fn unsequenced_call_arguments_modifying_two_formals_refuses() {
    assert_non_safe(
        "`x_combine(a->x++, b->x++)` unsequenced call arguments across two formals",
        "int w(struct x_pair *a, struct x_pair *b) { return x_combine(a->x++, b->x++); }",
    );
}

#[test]
fn unsequenced_write_and_postinc_two_distinct_allocations_refuses() {
    assert_non_safe(
        "`a->x = b->y++` across two fresh allocations without P-DISTINCT-ALLOCATIONS-DISJOINT",
        "int w(void) { struct x_pair *a = x_alloc(8); \
         struct x_pair *b = x_alloc(8); \
         a->x = b->y++; x_free(a); x_free(b); return 0; }",
    );
}

// -- Positive controls: sequenced statements and same-base distinct fields ---

#[test]
fn sequenced_read_then_increment_across_two_formals_is_safe() {
    assert_safe(
        "`a->x = b->x; b->x++;` sequenced across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { a->x = b->x; b->x++; return 0; }",
    );
}

#[test]
fn sequenced_writes_across_two_formals_is_safe() {
    assert_safe(
        "`a->x = 1; b->x = 2;` sequenced across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { a->x = 1; b->x = 2; return 0; }",
    );
}

#[test]
fn comma_sequenced_writes_across_two_formals_is_safe() {
    assert_safe(
        "`a->x = 1, b->x = 2;` comma-sequenced across two pointer formals",
        "int w(struct x_pair *a, struct x_pair *b) { a->x = 1, b->x = 2; return 0; }",
    );
}

#[test]
fn unsequenced_distinct_fields_of_same_base_is_safe() {
    assert_safe(
        "`a->x = a->y++;` distinct fields of one struct object",
        "int w(struct x_pair *a) { a->x = a->y++; return 0; }",
    );
}

#[test]
fn sequenced_writes_across_two_allocations_is_safe() {
    assert_safe(
        "`a->x = b->y; b->y++;` sequenced across two allocations",
        "int w(void) { struct x_pair *a = x_alloc(8); \
         struct x_pair *b = x_alloc(8); \
         a->x = b->y; b->y++; x_free(a); x_free(b); return 0; }",
    );
}
