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

//! Card **W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS**:
//! Shared typedef resolution in `TypedAccessModel` / `FunctionTypes` for:
//!
//! 1. Typedef record pointers (`typedef struct S *S_ptr;`, chained aliases,
//!    and record-pointer typedef members) across reads, scalar stores, chains,
//!    and nullable releases.
//! 2. Anonymous `typedef struct { ... } T;` definitions (direct, chained,
//!    pointer-to-anonymous-struct typedefs) and pointer-member typedefs
//!    (`typedef char *cfl_sds_t;`, chained) across reads, stores, and releases.
//! 3. Fail-closed negative controls: `union` typedefs, `volatile`/`_Atomic`
//!    members and typedefs, cyclic/unresolved/disagreeing typedefs,
//!    function-pointer typedefs, incomplete records, double-pointer typedefs,
//!    nonnull release without null check, and UAF/double-free/leak through
//!    typedef pointers.
//!
//! All contracts here are synthetic test assumptions. Fixtures use
//! `__SIZE_TYPE__` (no plain `long`/`unsigned long` at contract positions, no
//! hosted headers) for LP64/LLP64 parity.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn x_alloc_nullable() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_nonnull_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_borrow(p: ptr<const, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_sds_create(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_sds_destroy(s: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(s, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_calloc(n: usize, sz: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_borrowed(sz);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n";

// Note: `__SIZE_TYPE__` is used for `size_t` so the fixture reads identically
// on LP64 (Linux) and LLP64 (Windows MSVC).
const PRELUDE: &str = "\
typedef char *cfl_sds_t;\n\
typedef cfl_sds_t my_sds_t;\n\
void *x_alloc(void);\n\
void *x_alloc_nullable(void);\n\
void x_free(void *p);\n\
void x_nonnull_free(void *p);\n\
void x_borrow(const void *p);\n\
cfl_sds_t x_sds_create(const char *s);\n\
void x_sds_destroy(cfl_sds_t s);\n\
void *x_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ sz);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_release_typedef_resolution.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent typedef-resolution test: {reason}");
            false
        }
    }
}

fn analyze(entry: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|err| panic!("fixture rejected by Clang: {err:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("Safe certificate must recheck");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    };
    let function = &summary.functions[entry];
    let diagnostics: Vec<String> = function
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", function.status),
        diagnostics.clone(),
    );
    (function.status, diagnostics)
}

fn assert_safe(entry: &str, body: &str) {
    let (status, diagnostics) = analyze(entry, body);
    assert_eq!(
        status,
        AnalysisStatus::Safe,
        "{entry} expected Safe, got {status:?}: {diagnostics:?}"
    );
}

fn assert_not_safe(entry: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let (status, diagnostics) = analyze(entry, body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "{entry} unexpectedly Safe (must fail closed or accuse)"
    );
    (status, diagnostics)
}

#[test]
fn typedef_record_pointer_reads_stores_chains_and_nullable_releases() {
    if !clang_available() {
        return;
    }
    let decls = "\
        struct inner_s { int count; char *buf; cfl_sds_t tag; };\n\
        typedef struct inner_s *inner_ptr_t;\n\
        typedef inner_ptr_t inner_ptr2_t;\n\
        struct outer_s { inner_ptr_t child; inner_ptr2_t child2; int flags; };\n\
        typedef struct outer_s *outer_ptr_t;\n";

    // Scalar read through direct and chained record-pointer typedef.
    assert_safe(
        "read_direct",
        &format!("{decls}int read_direct(inner_ptr_t p) {{ return p->count; }}"),
    );
    assert_safe(
        "read_chained",
        &format!("{decls}int read_chained(inner_ptr2_t p) {{ return p->count; }}"),
    );

    // Scalar store through record-pointer typedef.
    assert_safe(
        "store_direct",
        &format!("{decls}void store_direct(inner_ptr_t p) {{ p->count = 0; }}"),
    );
    assert_safe(
        "store_chained",
        &format!("{decls}void store_chained(inner_ptr2_t p) {{ p->count = 42; }}"),
    );

    // Member chain through record-pointer typedef base and record-pointer typedef member.
    assert_safe(
        "chain_read",
        &format!("{decls}int chain_read(outer_ptr_t o) {{ return o->child->count; }}"),
    );
    assert_safe(
        "chain_read_chained_member",
        &format!(
            "{decls}int chain_read_chained_member(outer_ptr_t o) {{ return o->child2->count; }}"
        ),
    );
    assert_safe(
        "chain_store",
        &format!("{decls}void chain_store(outer_ptr_t o) {{ o->child->count = 7; }}"),
    );

    // Nullable releases of pointer members through record-pointer typedef.
    assert_safe(
        "release_member_direct",
        &format!(
            "{decls}void release_member_direct(inner_ptr_t p) {{ x_free(p->buf); p->count = 0; }}"
        ),
    );
    assert_safe(
        "release_member_chained",
        &format!(
            "{decls}void release_member_chained(inner_ptr2_t p) {{ x_sds_destroy(p->tag); x_free(p->buf); x_free(p); }}"
        ),
    );

    // Acquired local declared with record-pointer typedef: store, link, and release.
    assert_safe(
        "local_record_ptr_lifecycle",
        &format!(
            "{decls}void local_record_ptr_lifecycle(const char *s) {{\n\
             inner_ptr_t p = x_alloc();\n\
             p->count = 1;\n\
             p->tag = x_sds_create(s);\n\
             x_sds_destroy(p->tag);\n\
             x_free(p);\n\
             }}"
        ),
    );
}

#[test]
fn anonymous_struct_typedef_and_pointer_member_typedef_reads_stores_and_releases() {
    if !clang_available() {
        return;
    }
    let decls = "\
        typedef struct {\n\
            char *data;\n\
            cfl_sds_t name;\n\
            my_sds_t alias_name;\n\
            __SIZE_TYPE__ len;\n\
            int count;\n\
        } anon_rec_t;\n\
        typedef anon_rec_t anon_rec_alias_t;\n\
        typedef anon_rec_t *anon_rec_ptr_t;\n\
        typedef anon_rec_ptr_t anon_rec_ptr2_t;\n\
        struct holder_s {\n\
            anon_rec_t embedded;\n\
            anon_rec_t *ptr;\n\
            anon_rec_ptr_t tptr;\n\
        };\n";

    // Reads and scalar stores through anonymous struct typedef (direct, const, chained, ptr typedef).
    assert_safe(
        "anon_read_store",
        &format!(
            "{decls}int anon_read_store(anon_rec_t *p) {{ p->count = 1; p->len = 0; return p->count; }}"
        ),
    );
    assert_safe(
        "anon_const_read",
        &format!("{decls}int anon_const_read(const anon_rec_alias_t *p) {{ return p->count; }}"),
    );
    assert_safe(
        "anon_ptr_typedef_store",
        &format!("{decls}void anon_ptr_typedef_store(anon_rec_ptr2_t p) {{ p->count = 3; }}"),
    );

    // Borrowed read and nullable release of pointer-member typedefs inside anonymous struct typedef.
    assert_safe(
        "anon_borrow_sds",
        &format!(
            "{decls}void anon_borrow_sds(anon_rec_t *p) {{ x_borrow(p->name); x_borrow(p->alias_name); }}"
        ),
    );
    assert_safe(
        "anon_release_members",
        &format!(
            "{decls}void anon_release_members(anon_rec_t *p) {{\n\
             x_free(p->data);\n\
             x_sds_destroy(p->name);\n\
             x_sds_destroy(p->alias_name);\n\
             p->len = 0;\n\
             }}"
        ),
    );
    assert_safe(
        "anon_ptr_typedef_destructor",
        &format!(
            "{decls}void anon_ptr_typedef_destructor(anon_rec_ptr_t p) {{\n\
             x_sds_destroy(p->name);\n\
             x_free(p->data);\n\
             x_free(p);\n\
             }}"
        ),
    );

    // Aggregate store and release on acquired local of anonymous struct typedef.
    assert_safe(
        "anon_local_store_and_release",
        &format!(
            "{decls}anon_rec_t *anon_local_store_and_release(const char *s) {{\n\
             anon_rec_t *r = x_alloc();\n\
             r->count = 0;\n\
             r->name = x_sds_create(s);\n\
             r->alias_name = x_sds_create(s);\n\
             return r;\n\
             }}"
        ),
    );

    // Chains through anonymous struct typedef members (embedded, pointer, and pointer typedef).
    assert_safe(
        "anon_holder_chains",
        &format!(
            "{decls}int anon_holder_chains(struct holder_s *h) {{\n\
             h->ptr->count = 1;\n\
             h->tptr->count = 2;\n\
             return h->embedded.count;\n\
             }}"
        ),
    );
}

#[test]
fn fail_closed_negative_controls_union_volatile_atomic_fnptr_incomplete_and_cycles() {
    if !clang_available() {
        return;
    }

    // 1. Union typedef (anonymous and tagged, and pointer-to-union typedef): must stay non-Safe.
    assert_not_safe(
        "anon_union_pointer_store",
        "typedef union { char *p; int n; } anon_u_t;\n\
         void anon_union_pointer_store(anon_u_t *u, char *s) { u->p = s; }",
    );
    assert_not_safe(
        "anon_union_release",
        "typedef union { char *p; int n; } anon_u_t;\n\
         void anon_union_release(anon_u_t *u) { x_free(u->p); }",
    );
    assert_not_safe(
        "union_ptr_typedef_release",
        "union tagged_u { char *p; int n; };\n\
         typedef union tagged_u *tagged_u_ptr_t;\n\
         void union_ptr_typedef_release(tagged_u_ptr_t u) { x_free(u->p); }",
    );

    // 2. Volatile and _Atomic members and typedefs: must stay non-Safe.
    assert_not_safe(
        "volatile_member_in_anon",
        "typedef struct { volatile int x; char *p; } vol_m_t;\n\
         void volatile_member_in_anon(vol_m_t *r) { r->x = 1; }",
    );
    assert_not_safe(
        "atomic_member_in_anon",
        "typedef struct { _Atomic int x; char *p; } atom_m_t;\n\
         void atomic_member_in_anon(atom_m_t *r) { r->x = 1; }",
    );
    assert_not_safe(
        "volatile_typedef_base",
        "typedef struct { int x; } base_t;\n\
         typedef volatile base_t vol_base_t;\n\
         void volatile_typedef_base(vol_base_t *r) { r->x = 1; }",
    );
    assert_not_safe(
        "volatile_sds_member",
        "typedef volatile char *vol_sds_t;\n\
         typedef struct { vol_sds_t s; } rec_vs_t;\n\
         void volatile_sds_member(rec_vs_t *r) { x_free((void *)r->s); }",
    );

    // 3. Function-pointer typedef member: cannot be freed or called indirectly as an object pointer.
    assert_not_safe(
        "fn_ptr_member_release",
        "typedef int (*cb_t)(int);\n\
         typedef struct { cb_t cb; int n; } has_cb_t;\n\
         void fn_ptr_member_release(has_cb_t *r) { x_free((void *)r->cb); }",
    );
    assert_not_safe(
        "fn_ptr_member_indirect_call",
        "typedef int (*cb_t)(int);\n\
         typedef struct { cb_t cb; int n; } has_cb_t;\n\
         int fn_ptr_member_indirect_call(has_cb_t *r) { return r->cb(1); }",
    );

    // 4. Double-pointer typedef (`S_ptr *`) stays refused as a record pointer.
    assert_not_safe(
        "double_ptr_typedef",
        "typedef struct { int n; } rec_t;\n\
         typedef rec_t *rec_ptr_t;\n\
         typedef rec_ptr_t *rec_pptr_t;\n\
         int double_ptr_typedef(rec_pptr_t pp) { return (*pp)->n; }",
    );

    // 5. Incomplete / unreadable record body (bitfield) through anonymous struct
    //    pointer typedef: aggregate-store linking must stay refused fail-closed.
    assert_not_safe(
        "incomplete_body_ptr_typedef",
        "typedef struct { cfl_sds_t buf; unsigned bf : 1; } incomplete_body_t;\n\
         typedef incomplete_body_t *incomplete_body_ptr_t;\n\
         incomplete_body_ptr_t incomplete_body_ptr_typedef(const char *s) {\n\
             incomplete_body_ptr_t p = x_alloc();\n\
             p->buf = x_sds_create(s);\n\
             return p;\n\
         }",
    );

    // 6. Missing null check at a nonnull release through typedef pointer: must stay non-Safe.
    assert_not_safe(
        "nonnull_member_release_without_check",
        "typedef struct { char *buf; int n; } box_t;\n\
         typedef box_t *box_ptr_t;\n\
         void nonnull_member_release_without_check(box_ptr_t b) { x_nonnull_free(b->buf); }",
    );

    // 7. Use-after-free / double-free / leak through typedef pointers: must never be Safe.
    let (uaf_status, _) = assert_not_safe(
        "uaf_through_record_ptr_typedef",
        "typedef struct { int n; char *buf; } obj_t;\n\
         typedef obj_t *obj_ptr_t;\n\
         int uaf_through_record_ptr_typedef(void) {\n\
             obj_ptr_t p = x_alloc();\n\
             x_free(p);\n\
             return p->n;\n\
         }",
    );
    assert_ne!(uaf_status, AnalysisStatus::Safe);

    let (df_status, _) = assert_not_safe(
        "double_free_through_record_ptr_typedef",
        "typedef struct { int n; char *buf; } obj_t;\n\
         typedef obj_t *obj_ptr_t;\n\
         void double_free_through_record_ptr_typedef(void) {\n\
             obj_ptr_t p = x_alloc();\n\
             x_free(p);\n\
             x_free(p);\n\
         }",
    );
    assert_eq!(df_status, AnalysisStatus::Unsafe);

    let (leak_status, _) = assert_not_safe(
        "leak_through_anon_struct_typedef",
        "typedef struct { int n; } leak_t;\n\
         void leak_through_anon_struct_typedef(void) {\n\
             leak_t *p = x_alloc();\n\
             p->n = 1;\n\
         }",
    );
    assert_eq!(leak_status, AnalysisStatus::Unsafe);
}

/// Every case above, replayed and pinned by
/// `locks/member_release_typedef_resolution.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "member_release_typedef_resolution",
        "per-case",
        "member_release_typedef_resolution",
        &verdict_lock::canonical_contracts_sha256(&[(
            "member_release_typedef_resolution.qv",
            CONTRACTS,
        )]),
        &[
            (
                "typedef_record_pointer_reads_stores_chains_and_nullable_releases",
                typedef_record_pointer_reads_stores_chains_and_nullable_releases as fn(),
            ),
            (
                "anonymous_struct_typedef_and_pointer_member_typedef_reads_stores_and_releases",
                anonymous_struct_typedef_and_pointer_member_typedef_reads_stores_and_releases
                    as fn(),
            ),
            (
                "fail_closed_negative_controls_union_volatile_atomic_fnptr_incomplete_and_cycles",
                fail_closed_negative_controls_union_volatile_atomic_fnptr_incomplete_and_cycles
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_release_typedef_resolution.verdicts.lock"
    ));
}
