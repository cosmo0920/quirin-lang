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

//! Card U2 (§C04.25): origin-dispatched destructor (`resource_released_if_heap`).
//!
//! Verifies all three origin classes strictly fail-closed:
//! 1. Tracked heap-owned handles discharge custody (Safe), detect leaks and
//!    double-destroy (Unsafe), and honor `nullable` vs `nonnull`.
//! 2. Structurally non-heap addresses (`&local`, `&parent->embedded_field`,
//!    `&local.embedded_field`) are accepted as in-place teardown (`Borrowed`)
//!    without forging heap custody, while checking liveness of any tracked
//!    `parent` base.
//! 3. Unknown or merged origins (unannotated pointer formals, `&tracked_ptr`,
//!    merged heap/stack pointers) refuse fail-closed as `Unknown`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn dec_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn dec_init(dec: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dec);
    ensures normal resource_return_none();
};

extern fn dec_destroy(dec: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(dec, nullable);
    ensures normal resource_return_none();
};

extern fn dec_destroy_nonnull(dec: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(dec, nonnull);
    ensures normal resource_return_none();
};

extern fn holder_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn holder_destroy(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nullable);
    ensures normal resource_return_none();
};
";

const HEADER: &str = "\
struct dec {
    int dynamically_allocated;
    int state;
};
struct holder {
    struct dec embedded;
    int flags;
};
struct dec *dec_create(void);
int dec_init(struct dec *d);
void dec_destroy(struct dec *d);
void dec_destroy_nonnull(struct dec *d);
struct holder *holder_create(void);
void holder_destroy(struct holder *h);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "origin_dispatched_release.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("origin-dispatched release contracts load")
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    let source = format!("{HEADER}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "test",
        &contracts(),
    )
    .expect("fixture compiles");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary: {other:?}"),
    };
    program.functions["test"].clone()
}

#[test]
fn heap_create_then_destroy_is_safe() {
    let s = analyze(
        "void test(void) {
             struct dec *p = dec_create();
             dec_destroy(p);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn heap_create_null_checked_then_nonnull_destroy_is_safe() {
    let s = analyze(
        "void test(void) {
             struct dec *p = dec_create();
             if (!p) { return; }
             dec_destroy_nonnull(p);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn stack_local_init_then_destroy_is_safe() {
    let s = analyze(
        "void test(void) {
             struct dec local;
             dec_init(&local);
             dec_destroy(&local);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn embedded_member_on_heap_owner_is_safe() {
    let s = analyze(
        "void test(void) {
             struct holder *h = holder_create();
             if (!h) { return; }
             dec_init(&h->embedded);
             dec_destroy(&h->embedded);
             holder_destroy(h);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn embedded_member_on_stack_struct_is_safe() {
    let s = analyze(
        "void test(void) {
             struct holder h;
             dec_destroy(&h.embedded);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn unannotated_pointer_formal_refuses_fail_closed_as_unknown() {
    let s = analyze(
        "void test(struct dec *p) {
             dec_destroy(p);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        s.diagnostics
    );
    assert!(
        s.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("resource_released_if_heap")
        )),
        "expected unproved origin diagnostic, got: {:?}",
        s.diagnostics
    );
}

#[test]
fn heap_double_destroy_is_unsafe() {
    let s = analyze(
        "void test(void) {
             struct dec *p = dec_create();
             if (!p) { return; }
             dec_destroy(p);
             dec_destroy(p);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn heap_leak_without_destroy_is_unsafe() {
    let s = analyze(
        "void test(void) {
             struct dec *p = dec_create();
             if (!p) { return; }
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn address_of_tracked_heap_pointer_refuses_fail_closed() {
    let s = analyze(
        "void test(void) {
             struct dec *p = dec_create();
             if (!p) { return; }
             dec_destroy((struct dec *)&p);
         }",
    );
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "address of tracked heap pointer must never be Safe: {:?}",
        s.diagnostics
    );
}

#[test]
fn merged_heap_and_stack_origin_refuses_fail_closed() {
    let s = analyze(
        "void test(int cond) {
             struct dec local;
             struct dec *p = 0;
             if (cond) {
                 p = dec_create();
             } else {
                 p = &local;
             }
             dec_destroy(p);
         }",
    );
    assert_eq!(
        s.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        s.diagnostics
    );
}

#[test]
fn null_pointer_respects_nullable_vs_nonnull() {
    let s_nullable = analyze(
        "void test(void) {
             struct dec *p = 0;
             dec_destroy(p);
         }",
    );
    assert_eq!(
        s_nullable.status,
        AnalysisStatus::Safe,
        "nullable destroy of NULL should be Safe: {:?}",
        s_nullable.diagnostics
    );

    let s_nonnull = analyze(
        "void test(void) {
             struct dec *p = 0;
             dec_destroy_nonnull(p);
         }",
    );
    assert_eq!(
        s_nonnull.status,
        AnalysisStatus::Unknown,
        "nonnull destroy of NULL must refuse fail-closed: {:?}",
        s_nonnull.diagnostics
    );
}

#[test]
fn embedded_member_after_parent_destroy_is_not_safe() {
    let s = analyze(
        "void test(void) {
             struct holder *h = holder_create();
             if (!h) { return; }
             holder_destroy(h);
             dec_destroy(&h->embedded);
         }",
    );
    assert_ne!(
        s.status,
        AnalysisStatus::Safe,
        "teardown of embedded member after parent destroy must not be Safe: {:?}",
        s.diagnostics
    );
}
