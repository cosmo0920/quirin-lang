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

//! Card `BASE-TYPE-CENSUS-FILE-SCOPE-APPROXIMATE` (Batch 89):
//! verifies one-sided conservative under-reporting of the file-scope
//! declaration reader (`read_file_scope_variables` / `file_scope_names` in
//! `typed_field_access.rs`):
//!
//! * **Unrecognized file-scope declarations fail closed (`Unknown`):**
//!   declarations that `read_declaration` refuses (inline anonymous struct
//!   `struct { ... } g;`, inline tagged struct `struct S { ... } g;`,
//!   parenthesized declarator `struct box_s (*g_arr_ptr)[2];`, `_Atomic(...)`
//!   pointer declarator) and file-scope unions (`union u_box g_u;`, recorded
//!   as `Opaque`) never fabricate a base type and stay fail-closed `Unknown`.
//! * **Recognized file-scope declarations admit `Safe`:** complete, non-union
//!   file-scope struct objects (`static struct box_s g_box;`) and struct
//!   pointers (`extern struct box_s *g_box_ptr;`) with bounded scalar member
//!   accesses and clean custody certify `Safe` (and the certificate
//!   independently rechecks).
//! * **Custody leaks stay `Unsafe` (`Leak`):** leaking an owned allocation
//!   around a recognized file-scope struct access is reported `Unsafe` with
//!   `LegacyDiagnosticKind::Leak`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` in `.qv` contracts.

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
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "base_type_census_file_scope_approximate.qv".to_owned(),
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
                "skipping Clang-dependent BASE-TYPE-CENSUS-FILE-SCOPE-APPROXIMATE test: {reason}"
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
fn under_reported_inline_struct_file_scope_declarations_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    // Inline anonymous struct at file scope: `{` is refused by
    // `unreadable_declarator_token`, so `g_anon` is absent from the
    // file-scope table (under-reported) and must fail closed `Unknown`.
    let inline_anon = r#"
static struct {
    int x;
    int *p;
} g_anon;

int read_inline_anon(int *q) {
    g_anon.p = q;
    return g_anon.x;
}
"#;
    let summary_anon = analyze(inline_anon, "read_inline_anon", &loaded);
    assert_eq!(
        summary_anon.status,
        AnalysisStatus::Unknown,
        "inline anonymous struct file-scope object must stay Unknown: {:?}",
        summary_anon.diagnostics
    );

    // Inline tagged struct definition with declarator at file scope: `{` is
    // refused by `unreadable_declarator_token`, so `g_inline` is absent from
    // the file-scope table and must fail closed `Unknown`.
    let inline_tagged = r#"
static struct inline_box_s {
    int x;
    int *p;
} g_inline;

int read_inline_tagged(int *q) {
    g_inline.p = q;
    return g_inline.x;
}
"#;
    let summary_tagged = analyze(inline_tagged, "read_inline_tagged", &loaded);
    assert_eq!(
        summary_tagged.status,
        AnalysisStatus::Unknown,
        "inline tagged struct file-scope declarator must stay Unknown: {:?}",
        summary_tagged.diagnostics
    );
}

#[test]
fn under_reported_parenthesized_and_union_file_scope_declarations_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    // Parenthesized file-scope declarator (`(` refused by
    // `unreadable_declarator_token`): absent from the file-scope table.
    let paren_decl = r#"
struct box_s {
    int x;
    int *p;
};

extern struct box_s (*g_arr_ptr)[2];

int read_paren_file_scope(int *q) {
    (*g_arr_ptr)[0].p = q;
    return (*g_arr_ptr)[0].x;
}
"#;
    let summary_paren = analyze(paren_decl, "read_paren_file_scope", &loaded);
    assert_eq!(
        summary_paren.status,
        AnalysisStatus::Unknown,
        "parenthesized file-scope declarator must stay Unknown: {:?}",
        summary_paren.diagnostics
    );

    // `_Atomic(...)` file-scope pointer declarator (`(` refused by
    // `unreadable_declarator_token`): absent from the file-scope table.
    let atomic_decl = r#"
struct box_s {
    int x;
    int y;
};

extern _Atomic(struct box_s *) g_atom_box;

int read_atomic_file_scope(int v) {
    g_atom_box->x = v;
    return g_atom_box->x;
}
"#;
    let summary_atomic = analyze(atomic_decl, "read_atomic_file_scope", &loaded);
    assert_eq!(
        summary_atomic.status,
        AnalysisStatus::Unknown,
        "_Atomic file-scope pointer declarator must stay Unknown: {:?}",
        summary_atomic.diagnostics
    );

    // File-scope union: read as `DeclaredType::Opaque`, must stay `Unknown`.
    let union_decl = r#"
union u_box {
    int x;
    void *p;
};

static union u_box g_u;

int read_union_file_scope(int v) {
    g_u.x = v;
    return g_u.x;
}
"#;
    let summary_union = analyze(union_decl, "read_union_file_scope", &loaded);
    assert_eq!(
        summary_union.status,
        AnalysisStatus::Unknown,
        "file-scope union declaration must stay Unknown: {:?}",
        summary_union.diagnostics
    );
}

#[test]
fn recognized_file_scope_struct_declarations_admit_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let file_scope_obj = r#"
struct inner_s {
    int n;
};

struct box_s {
    int x;
    struct inner_s inner;
};

static struct box_s g_box;

int use_recognized_file_scope_obj(int v) {
    void *raw = alloc_handle(16);
    if (raw == 0) {
        return -1;
    }
    g_box.inner.n = v;
    int out = g_box.inner.n;
    release_handle(raw);
    return out;
}
"#;
    let summary_obj = analyze(file_scope_obj, "use_recognized_file_scope_obj", &loaded);
    assert_eq!(
        summary_obj.status,
        AnalysisStatus::Safe,
        "recognized complete file-scope struct object with clean custody must certify Safe: {:?}",
        summary_obj.diagnostics
    );

    let file_scope_ptr = r#"
struct inner_s {
    int n;
};

struct box_s {
    struct inner_s *inner;
    int x;
};

extern struct box_s *g_box_ptr;

int use_recognized_file_scope_ptr(int v) {
    void *raw = alloc_handle(16);
    if (raw == 0) {
        return -1;
    }
    g_box_ptr->inner->n = v;
    int out = g_box_ptr->inner->n;
    release_handle(raw);
    return out;
}
"#;
    let summary_ptr = analyze(file_scope_ptr, "use_recognized_file_scope_ptr", &loaded);
    assert_eq!(
        summary_ptr.status,
        AnalysisStatus::Safe,
        "recognized complete file-scope struct pointer with clean custody must certify Safe: {:?}",
        summary_ptr.diagnostics
    );
}

#[test]
fn recognized_file_scope_custody_leak_preserved_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let leak_body = r#"
struct inner_s {
    int n;
};

struct box_s {
    int x;
    struct inner_s inner;
};

static struct box_s g_box;

int leak_with_file_scope(int v) {
    void *raw = alloc_handle(16);
    g_box.inner.n = v;
    if (raw != 0) {
        return g_box.inner.n;
    }
    return 0;
}
"#;
    let summary = analyze(leak_body, "leak_with_file_scope", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaked owned allocation around recognized file-scope struct access must be reported Unsafe: {:?}",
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
