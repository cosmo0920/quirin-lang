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

//! Card `W47-JOIN-AST-CONSERVATIVE-CLASSES` (gateway rules 10o, 10l, 10n, 5l,
//! 5i): the typed-position join serves the conjunction of the extended lexical
//! closure and the Clang AST closure, remaining fail-closed conservative over
//! AST closure classes (statement expressions, sub-object stores, address-of
//! member/root, and static-duration array initialisers) and never promoting an
//! unbound or conservative AST closure class to `Safe`.
//!
//! - Positive controls:
//!   1. Untouched formal roots at P3 scalar and pointer returns certify `Safe`
//!      and pass `check_legacy_safety_certificate`, both when the lexical
//!      declaration reader answers and when the AST declaration reader answers
//!      (array-of-function-pointers formal `int (*cb[1])(int)`).
//!   2. Properly allocated and released owned resources with `size_t`
//!      (`__SIZE_TYPE__`) certify `Safe`.
//! - Negative / fail-closed controls:
//!   3. Rule 5l statement-expression classes: a statement expression holding a
//!      custody call (`c_make`), a statement expression aliasing a released
//!      tracked object, and a conservative non-custody statement expression
//!      value at a pointer return all fail closed (never `Safe`).
//!   4. Rule 5i sub-object store classes: a sub-object store of an owned
//!      tracked value (`holder->next = owned`) and a local aggregate sub-object
//!      store feeding a pointer return fail closed to `Unknown` (never `Safe`).
//!   5. Rule 10n address-of-root / address-of-member classes fail closed to
//!      `Unknown` (never `Safe`).
//!   6. Static-duration and file-scope array initialisers (`DeclarationKind::Other`)
//!      fail closed to `Unknown` (never `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, `.qv` contract extension). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct c_leaf { int weight; char *name; };
struct c_item { int count; struct c_leaf *leaf; };
struct c_box { int flag; struct c_item *item; struct c_box *next; };
struct c_box *c_make(size_t n);
void c_drop(struct c_box *b);
void c_use(int v);
void c_look_int(int *p);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn c_make(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn c_drop(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
};

extern fn c_use(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn c_look_int(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_join_ast_conservative_classes.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W47 join test: {reason}");
            false
        }
    }
}

fn analyze(prefix: &str, body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{prefix}\n{body}\n");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .expect("analysis of well-formed C11 fixture succeeds")
}

fn assert_safe(prefix: &str, body: &str) {
    let result = analyze(prefix, body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for `{body}`, got {other:?}"),
    }
}

fn assert_not_safe(prefix: &str, body: &str) {
    let result = analyze(prefix, body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "must not promote to Safe for `{body}`, got {result:?}"
    );
}

#[test]
fn positive_controls_untouched_automatic_and_formal_roots_certify_safe() {
    if !clang_available() {
        return;
    }
    // Lexical-readable untouched formal at P3 scalar return and pointer return.
    assert_safe("", "int w(struct c_box *b) { return b->item->count; }");
    assert_safe("", "char *w(struct c_box *b) { return b->item->leaf->name; }");
    // Owned allocation and release using LLP64-safe `size_t` (`__SIZE_TYPE__`).
    assert_safe(
        "",
        "int w(size_t n) { struct c_box *a = c_make(n); if (!a) return 0; \
         int v = a->flag; c_drop(a); return v; }",
    );
    // AST-served untouched formal (lexical declaration reader refuses the
    // array-of-function-pointers formal `int (*cb[1])(int)`).
    assert_safe(
        "",
        "int w(struct c_box *b, int (*cb[1])(int)) { (void)cb; return b->item->count; }",
    );
}

#[test]
fn rule5l_statement_expression_classes_fail_closed() {
    if !clang_available() {
        return;
    }
    // Negative control: statement expression holding a custody call.
    assert_not_safe(
        "",
        "struct c_item *w(struct c_box *b) { \
         b = ({ struct c_box *t = c_make(1); t; }); \
         return b->item; }",
    );
    // Negative control: statement expression aliasing a tracked object that is
    // subsequently released.
    assert_not_safe(
        "",
        "struct c_item *w(struct c_box *b) { \
         struct c_box *a = c_make(1); if (!a) return 0; \
         b = ({ a; }); c_drop(a); return b->item; }",
    );
    // Conservative rule-5l class: statement expression invoking an uncontracted
    // call stays fail-closed (non-Safe) under the AST closure join.
    assert_not_safe(
        "extern struct c_box *opaque_box(void);",
        "int w(void) { \
         struct c_box *p = ({ struct c_box *t = opaque_box(); t; }); \
         if (!p) return 0; c_drop(p); return 1; }",
    );
    // AST-served function with a statement expression holding a custody call.
    assert_not_safe(
        "",
        "int w(struct c_box *b, int (*cb[1])(int)) { (void)cb; \
         b = ({ c_make(1); }); return b->item->count; }",
    );
}

#[test]
fn rule5i_sub_object_store_classes_fail_closed() {
    if !clang_available() {
        return;
    }
    // Negative control: sub-object store of an owned tracked value into a
    // caller-reachable record followed by releasing the owned value fails closed.
    assert_not_safe(
        "",
        "int w(struct c_box *holder) { \
         struct c_box *owned = c_make(1); if (!owned) return 0; \
         holder->next = owned; c_drop(owned); return holder->flag; }",
    );
    // Conservative rule-5i class: sub-object store of an owned pointer into a
    // local aggregate followed by release through the local aggregate stays fail-closed.
    assert_not_safe(
        "",
        "int w(void) { \
         struct c_box *owned = c_make(1); if (!owned) return 0; \
         struct c_box local; local.flag = 1; local.next = owned; \
         c_drop(local.next); return local.flag; }",
    );
    // AST-served function with a sub-object store of a tracked value.
    assert_not_safe(
        "",
        "int w(struct c_box *holder, int (*cb[1])(int)) { (void)cb; \
         struct c_box *owned = c_make(1); if (!owned) return 0; \
         holder->next = owned; c_drop(owned); return holder->flag; }",
    );
}

#[test]
fn rule10n_address_of_root_and_member_classes_fail_closed() {
    if !clang_available() {
        return;
    }
    // Taking the address of a tracked pointer root seeds `address` in the AST closure
    // and fails closed on subsequent release.
    assert_not_safe(
        "",
        "int w(void) { \
         struct c_box *b = c_make(1); if (!b) return 0; \
         struct c_box **bp = &b; (void)bp; c_drop(b); return 1; }",
    );
    // Taking the address of a member of a local aggregate holding an owned pointer
    // seeds `address` on the root in the AST closure and fails closed.
    assert_not_safe(
        "",
        "int w(void) { \
         struct c_box *b = c_make(1); if (!b) return 0; \
         struct c_box local; local.flag = 0; local.next = b; \
         c_look_int(&local.flag); c_drop(local.next); return 1; }",
    );
}

#[test]
fn static_duration_array_initialisers_fail_closed() {
    if !clang_available() {
        return;
    }
    // File-scope static array holding a released pointer (`DeclarationKind::Other`).
    assert_not_safe(
        "static struct c_box *g_boxes[2] = { 0, 0 };",
        "int w(void) { struct c_box *b = c_make(1); if (!b) return 0; \
         g_boxes[0] = b; c_drop(g_boxes[0]); return 1; }",
    );
    // Block-scope static array holding a released pointer (`DeclarationKind::Other`).
    assert_not_safe(
        "",
        "int w(void) { \
         static struct c_box *local_boxes[2] = { 0, 0 }; \
         struct c_box *b = c_make(1); if (!b) return 0; \
         local_boxes[0] = b; c_drop(local_boxes[0]); return 1; }",
    );
}
