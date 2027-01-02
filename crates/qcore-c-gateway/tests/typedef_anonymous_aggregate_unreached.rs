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

//! Card `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED` (Batch 88):
//! verifies fail-closed enforcement for anonymous aggregate typedefs
//! (`typedef struct { ... } anon_t;`, `typedef union { ... } anon_u_t;`)
//! versus tagged struct typedefs (`typedef struct foo_s { ... } foo_t;`):
//!
//! * **Anonymous struct view cast (`ViewPointees`):** casting `void *` to
//!   `(anon_t *)` at a borrowed call actual stays fail-closed `Unknown`
//!   because an anonymous `struct` has no declared `RecordDecl` tag.
//! * **Pointer-bearing anonymous struct value copy:** copying a
//!   `typedef struct { int *p; } anon_ptr_t;` member stays fail-closed
//!   `Unknown` and never fails open to scalar or custody-free copy.
//! * **Pointer-bearing anonymous struct by-value return:** calling a function
//!   returning `typedef struct { void *p; int x; } anon_ret_t;` by value stays
//!   fail-closed `Unknown`.
//! * **Anonymous union typedef (`typedef union { ... } anon_u_t;`):** member
//!   release, borrowed view cast, and whole-value copy on an anonymous union
//!   all stay fail-closed `Unknown` because a union member may overlap a
//!   pointer.
//! * **Tagged struct positive control (`typedef struct foo_s { ... } foo_t;`):**
//!   scalar field access, `(foo_t *)` borrowed view cast, and clean allocation
//!   plus release certify `Safe` (and the certificate independently rechecks).
//! * **Custody leak detection preserved:** leaking an owned allocation around
//!   tagged struct operations is reported `Unsafe` (`Leak`).
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` / `ptr<const, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *alloc_handle(size_t size);
void release_handle(void *p);
int observe_ptr(const void *p);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn alloc_handle(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn release_handle(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn observe_ptr(p: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "typedef_anonymous_aggregate_unreached.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED test: {reason}"
            );
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

#[test]
fn anonymous_struct_typedef_view_cast_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
typedef struct {
    int x;
    int y;
} anon_t;

int anon_view_cast(void *data) {
    observe_ptr((anon_t *)data);
    return 0;
}
"#;
    let summary = analyze(body, "anon_view_cast", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "casting void * to anonymous struct typedef `(anon_t *)` at a borrowed call actual must stay Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn anonymous_struct_typedef_pointer_bearing_copy_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
typedef struct {
    int *p;
} anon_ptr_t;

struct holder_s {
    anon_ptr_t value;
};

int anon_ptr_copy(struct holder_s *h) {
    h->value = h->value;
    return 0;
}
"#;
    let summary = analyze(body, "anon_ptr_copy", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "copying a pointer-bearing anonymous struct typedef must stay Unknown (never fail open to scalar): {:?}",
        summary.diagnostics
    );
}

#[test]
fn anonymous_struct_typedef_pointer_bearing_by_value_return_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
typedef struct {
    void *p;
    int x;
} anon_ret_t;

anon_ret_t make_anon_ret(void);

int call_anon_ret(void) {
    anon_ret_t r = make_anon_ret();
    return r.x;
}
"#;
    let summary = analyze(body, "call_anon_ret", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "by-value return of a pointer-bearing anonymous struct typedef must stay Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn anonymous_union_typedef_access_and_view_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let union_release = r#"
typedef union {
    void *p;
    int x;
} anon_u_t;

void anon_union_release(anon_u_t *u) {
    release_handle(u->p);
}
"#;
    let summary_release = analyze(union_release, "anon_union_release", &loaded);
    assert_eq!(
        summary_release.status,
        AnalysisStatus::Unknown,
        "member release through anonymous union typedef must stay Unknown: {:?}",
        summary_release.diagnostics
    );

    let union_view = r#"
typedef union {
    int a;
    int b;
} anon_u_view_t;

int anon_union_view(void *data) {
    observe_ptr((anon_u_view_t *)data);
    return 0;
}
"#;
    let summary_view = analyze(union_view, "anon_union_view", &loaded);
    assert_eq!(
        summary_view.status,
        AnalysisStatus::Unknown,
        "view cast to anonymous union typedef must stay Unknown: {:?}",
        summary_view.diagnostics
    );

    let union_copy = r#"
typedef union {
    void *p;
    int x;
} anon_u_ptr_t;

struct u_holder_s {
    anon_u_ptr_t value;
};

int anon_union_copy(struct u_holder_s *h) {
    h->value = h->value;
    return 0;
}
"#;
    let summary_copy = analyze(union_copy, "anon_union_copy", &loaded);
    assert_eq!(
        summary_copy.status,
        AnalysisStatus::Unknown,
        "copying pointer-bearing anonymous union typedef must stay Unknown: {:?}",
        summary_copy.diagnostics
    );
}

#[test]
fn tagged_struct_typedef_positive_control_certifies_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let tagged_field = r#"
typedef struct foo_s {
    int x;
    int y;
} foo_t;

int tagged_field_access(foo_t *f) {
    f->x = 42;
    return f->x;
}
"#;
    let summary_field = analyze(tagged_field, "tagged_field_access", &loaded);
    assert_eq!(
        summary_field.status,
        AnalysisStatus::Safe,
        "tagged struct typedef scalar field access must certify Safe: {:?}",
        summary_field.diagnostics
    );

    let tagged_view = r#"
typedef struct foo_s {
    int x;
    int y;
} foo_t;

int tagged_alloc_view_release(void) {
    void *raw = alloc_handle(16);
    if (raw == 0) {
        return -1;
    }
    observe_ptr((foo_t *)raw);
    release_handle(raw);
    return 0;
}
"#;
    let summary_view = analyze(tagged_view, "tagged_alloc_view_release", &loaded);
    assert_eq!(
        summary_view.status,
        AnalysisStatus::Safe,
        "tagged struct typedef borrowed view cast with clean custody must certify Safe: {:?}",
        summary_view.diagnostics
    );
}

#[test]
fn tagged_struct_custody_leak_preserved_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
typedef struct foo_s {
    int x;
} foo_t;

int tagged_leak(foo_t *f) {
    void *raw = alloc_handle(16);
    f->x = 1;
    if (raw != 0) {
        return f->x;
    }
    return 0;
}
"#;
    let summary = analyze(body, "tagged_leak", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaked owned allocation around tagged struct access must be reported Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for unfreed allocation: {:?}",
        summary.diagnostics
    );
}
