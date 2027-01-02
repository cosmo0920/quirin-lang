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

//! Card `LINK-STANDING-UNNAMED-RECORD-LAYOUT` conformance tests.
//!
//! Verifies fail-closed cross-unit type and record-layout agreement for
//! untagged records, untagged enumerations, and tagged records containing
//! unnamed members:
//!
//! - Negative controls (must refuse fail-closed; never admit cross-unit link):
//!   1. Signature naming an untagged `typedef struct { ... } mk_ptr_t;` refuses
//!      in `link_call_type::read` (`TYPE_UNAVAILABLE`) and in cross-unit
//!      `link_audit_with_context` (`RefusedMissingSignature`, caller `Unknown`).
//!   2. Signature naming an untagged `typedef union { ... } rwlock_u;` refuses
//!      in `link_call_type::read` (`TYPE_UNAVAILABLE`) and in cross-unit
//!      `link_audit_with_context` (`RefusedMissingSignature`, caller `Unknown`).
//!   3. Signature naming an inline untagged `enum { ... }` refuses in
//!      `link_call_type::read` (`TYPE_UNAVAILABLE`).
//!   4. Tagged record containing an unexpanded unnamed member pointer
//!      (`struct outer_ptr { struct { int a; } *p; };` vs differing pointee
//!      `struct outer_ptr { struct { double d; } *p; };`) is marked unprovable
//!      by `record_layouts`, refused by `link_call_type::agree` (`TYPE_DIFFERS`),
//!      and refused by cross-unit `link_audit_with_context`
//!      (`RefusedRecordLayout`, caller `Unknown`).
//!   5. Tagged record containing an unexpanded unnamed array member
//!      (`struct outer_arr { struct { int a; } items[2]; };`) or an unnamed
//!      enum member (`struct outer_enum { enum { E_A = 0 } e; };`) is marked
//!      unprovable and refused by `link_call_type::agree` (`TYPE_DIFFERS`).
//!   6. Tagged record embedding an unnamed struct by value with differing
//!      member layouts across TUs refuses in `link_call_type::agree`
//!      (`TYPE_DIFFERS`) and in cross-unit `link_audit_with_context`
//!      (`RefusedRecordLayout`, caller `Unknown`).
//! - Positive controls (must admit and certify `Safe`):
//!   7. Tagged `typedef struct mk_ptr { char *data; size_t len; } mk_ptr_t;`
//!   with matching layout across TUs agrees in `link_call_type::agree` and
//!   admits cross-unit `link_audit_with_context` (`Verdict::Safe`).
//!   8. Tagged record embedding an unnamed struct by value with identical
//!   canonical layout across TUs agrees in `link_call_type::agree` and
//!   admits cross-unit `link_audit_with_context` (`Verdict::Safe`).
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, no `typedef enum`, and no hosted
//! `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::fragment_link_standing::LinkStandingVerdict;
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, UnitFragmentManifest, extract_prepared_unit_gated,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, link_audit_with_context, link_context_from_manifests,
};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CSourceInput, LegacyCertificateRequest,
    prepare_translation_unit,
};
use qcore_c_gateway::link_call_type::{
    Layouts, TYPE_DIFFERS, TYPE_UNAVAILABLE, agree, read, record_layouts,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

const LINK_CONTRACTS_QV: &str = r#"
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
"#;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both Linux
// LP64 and Windows LLP64 without hosted headers.
const ALLOC_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
";

struct ScratchStore {
    dir: PathBuf,
    store: BinaryFragmentStore,
}

impl ScratchStore {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-link-unnamed-record-layout-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).unwrap();
        Self { dir, store }
    }
}

impl Drop for ScratchStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "link_standing_unnamed_record_layout.qv".to_owned(),
        LINK_CONTRACTS_QV.to_owned(),
    )]))
    .expect("link_standing_unnamed_record_layout.qv loads")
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

fn default_request() -> LegacyCertificateRequest {
    LegacyCertificateRequest {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        preprocessor_options: Vec::new(),
        input: CSourceInput::default(),
    }
}

fn layout_lookup(layouts: &Layouts) -> impl Fn(&str) -> Option<Option<String>> + '_ {
    move |name: &str| layouts.get(name).cloned()
}

fn extract_unit(
    store: &ScratchStore,
    label: &str,
    source: &str,
    contracts: &ResourceContracts,
) -> UnitFragmentManifest {
    let prepared = prepare_translation_unit(&C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        ..Default::default()
    });
    let receipt = extract_prepared_unit_gated(
        &store.store,
        prepared,
        label,
        format!("task of {label}"),
        contracts,
        BTreeMap::new(),
        None,
    )
    .unwrap();
    store.store.read_manifest(&receipt.manifest_id).unwrap()
}

fn link_pair(home_src: &str, caller_src: &str, callee: &str) -> LinkAuditReport {
    let scratch = ScratchStore::new();
    let contracts = contracts();
    let home = extract_unit(&scratch, "home.c", home_src, &contracts);
    let caller = extract_unit(&scratch, "caller.c", caller_src, &contracts);
    let manifests = [home, caller];
    let premise = ExternalLinkPremise {
        premise: "link_standing_unnamed_record_layout fixture".into(),
        homes: BTreeMap::from([(callee.to_owned(), "home.c".to_owned())]),
    };
    let report = link_audit_with_context(
        &scratch.store,
        &manifests,
        &contracts,
        &premise,
        &link_context_from_manifests(&manifests, true),
        false,
    )
    .unwrap();
    for (function, row) in &report.functions {
        let refusals = report.cross_unit_link_refusals.get(function);
        verdict_lock::record_running_case(
            &format!(
                "// function: {function}\n// caller unit\n{caller_src}\n// home unit\n{home_src}"
            ),
            &format!("{:?}", row.verdict),
            refusals
                .into_iter()
                .flatten()
                .map(|one| format!("{one:?}"))
                .collect(),
        );
    }
    report
}

#[test]
fn untagged_typedef_struct_signature_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         typedef struct {{ char *data; size_t len; }} mk_ptr_t;\n\
         void *helper(mk_ptr_t *p) {{ (void)p; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         typedef struct {{ char *data; size_t len; }} mk_ptr_t;\n\
         void *helper(mk_ptr_t *p);\n\
         int caller(mk_ptr_t *p) {{\n\
             void *buf = helper(p);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let err = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "unexpected error: {err}");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(caller.verdict, Verdict::Unknown);
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        refusals
            .iter()
            .any(|v| matches!(v, LinkStandingVerdict::RefusedMissingSignature { .. })),
        "expected RefusedMissingSignature, got {refusals:?}"
    );
}

#[test]
fn untagged_typedef_union_signature_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         typedef union {{ int a; size_t b; }} rwlock_u;\n\
         void *helper(rwlock_u *u) {{ (void)u; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         typedef union {{ int a; size_t b; }} rwlock_u;\n\
         void *helper(rwlock_u *u);\n\
         int caller(rwlock_u *u) {{\n\
             void *buf = helper(u);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let err = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "unexpected error: {err}");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(caller.verdict, Verdict::Unknown);
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        refusals
            .iter()
            .any(|v| matches!(v, LinkStandingVerdict::RefusedMissingSignature { .. })),
        "expected RefusedMissingSignature, got {refusals:?}"
    );
}

#[test]
fn untagged_inline_enum_signature_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    // Inline untagged `enum { ... }` (not `typedef enum`) in a function signature.
    let src = "int helper(enum { E_OK = 0, E_ERR = 1 } code) { return (int)code; }\n";
    let err = read(src, &req, CCompilerDialect::C17, "helper").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "unexpected error: {err}");
}

#[test]
fn tagged_record_with_unexpanded_unnamed_member_pointer_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct outer_ptr {{ struct {{ int a; }} *p; }};\n\
         void *helper(struct outer_ptr *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct outer_ptr {{ struct {{ double d; char c; }} *p; }};\n\
         void *helper(struct outer_ptr *o);\n\
         int caller(struct outer_ptr *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let home_ty = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ty = read(&caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(&home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(&caller_src, &req, CCompilerDialect::C17).unwrap();

    assert_eq!(
        home_layouts.get("struct outer_ptr"),
        Some(&None),
        "unexpanded unnamed member pointer must be marked unprovable"
    );
    assert_eq!(
        caller_layouts.get("struct outer_ptr"),
        Some(&None),
        "unexpanded unnamed member pointer must be marked unprovable"
    );
    let err = agree(
        Ok(&caller_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .unwrap_err();
    assert!(err.starts_with(TYPE_DIFFERS), "unexpected error: {err}");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(caller.verdict, Verdict::Unknown);
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        refusals
            .iter()
            .any(|v| matches!(v, LinkStandingVerdict::RefusedRecordLayout { .. })),
        "expected RefusedRecordLayout, got {refusals:?}"
    );
}

#[test]
fn tagged_record_with_unexpanded_unnamed_array_or_enum_member_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let arr_home = "struct outer_arr { struct { int a; } items[2]; };\n\
                    int helper(struct outer_arr *o) { (void)o; return 0; }\n";
    let arr_caller = "struct outer_arr { struct { float f; } items[2]; };\n\
                      int helper(struct outer_arr *o);\n";
    let arr_home_ty = read(arr_home, &req, CCompilerDialect::C17, "helper").unwrap();
    let arr_caller_ty = read(arr_caller, &req, CCompilerDialect::C17, "helper").unwrap();
    let arr_home_layouts = record_layouts(arr_home, &req, CCompilerDialect::C17).unwrap();
    let arr_caller_layouts = record_layouts(arr_caller, &req, CCompilerDialect::C17).unwrap();
    assert_eq!(arr_home_layouts.get("struct outer_arr"), Some(&None));
    let arr_err = agree(
        Ok(&arr_caller_ty),
        &layout_lookup(&arr_caller_layouts),
        Ok(&arr_home_ty),
        &layout_lookup(&arr_home_layouts),
    )
    .unwrap_err();
    assert!(arr_err.starts_with(TYPE_DIFFERS), "{arr_err}");

    let enum_home = "struct outer_enum { enum { E_A = 0 } e; };\n\
                     int helper(struct outer_enum *o) { (void)o; return 0; }\n";
    let enum_caller = "struct outer_enum { enum { E_B = 99 } e; };\n\
                       int helper(struct outer_enum *o);\n";
    let enum_home_ty = read(enum_home, &req, CCompilerDialect::C17, "helper").unwrap();
    let enum_caller_ty = read(enum_caller, &req, CCompilerDialect::C17, "helper").unwrap();
    let enum_home_layouts = record_layouts(enum_home, &req, CCompilerDialect::C17).unwrap();
    let enum_caller_layouts = record_layouts(enum_caller, &req, CCompilerDialect::C17).unwrap();
    assert_eq!(enum_home_layouts.get("struct outer_enum"), Some(&None));
    let enum_err = agree(
        Ok(&enum_caller_ty),
        &layout_lookup(&enum_caller_layouts),
        Ok(&enum_home_ty),
        &layout_lookup(&enum_home_layouts),
    )
    .unwrap_err();
    assert!(enum_err.starts_with(TYPE_DIFFERS), "{enum_err}");
}

#[test]
fn tagged_record_with_differing_embedded_unnamed_struct_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct box_s {{ struct {{ int a; }} sub; }};\n\
         void *helper(struct box_s *b) {{ (void)b; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct box_s {{ struct {{ double d; }} sub; }};\n\
         void *helper(struct box_s *b);\n\
         int caller(struct box_s *b) {{\n\
             void *buf = helper(b);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let home_ty = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ty = read(&caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(&home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(&caller_src, &req, CCompilerDialect::C17).unwrap();
    let err = agree(
        Ok(&caller_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .unwrap_err();
    assert!(err.starts_with(TYPE_DIFFERS), "unexpected error: {err}");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(caller.verdict, Verdict::Unknown);
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        refusals
            .iter()
            .any(|v| matches!(v, LinkStandingVerdict::RefusedRecordLayout { .. })),
        "expected RefusedRecordLayout, got {refusals:?}"
    );
}

#[test]
fn tagged_typedef_struct_with_matching_layout_admits_safe() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         typedef struct mk_ptr {{ char *data; size_t len; }} mk_ptr_t;\n\
         void *helper(mk_ptr_t *p) {{ (void)p; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         typedef struct mk_ptr {{ char *data; size_t len; }} mk_ptr_t;\n\
         void *helper(mk_ptr_t *p);\n\
         int caller(mk_ptr_t *p) {{\n\
             void *buf = helper(p);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let home_ty = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ty = read(&caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(&home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(&caller_src, &req, CCompilerDialect::C17).unwrap();
    agree(
        Ok(&caller_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .expect("matching tagged struct layout must agree");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert_eq!(
        caller.verdict,
        Verdict::Safe,
        "expected Safe, refusals={refusals:?}, diagnostics={:?}",
        caller.diagnostics
    );
    assert!(refusals.is_empty());
}

#[test]
fn tagged_record_with_matching_embedded_unnamed_struct_admits_safe() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct box_s {{ struct {{ int a; size_t n; }} sub; }};\n\
         void *helper(struct box_s *b) {{ (void)b; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct box_s {{ struct {{ int a; size_t n; }} sub; }};\n\
         void *helper(struct box_s *b);\n\
         int caller(struct box_s *b) {{\n\
             void *buf = helper(b);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );

    let home_ty = read(&home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ty = read(&caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(&home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(&caller_src, &req, CCompilerDialect::C17).unwrap();
    agree(
        Ok(&caller_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .expect("matching embedded unnamed struct layout must agree");

    let report = link_pair(&home_src, &caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert_eq!(
        caller.verdict,
        Verdict::Safe,
        "expected Safe, refusals={refusals:?}, diagnostics={:?}",
        caller.diagnostics
    );
    assert!(refusals.is_empty());
}

/// Every case above, replayed and pinned by
/// `locks/link_standing_unnamed_record_layout.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "link_standing_unnamed_record_layout",
        "per-case",
        "link_standing_unnamed_record_layout",
        &verdict_lock::canonical_contracts_sha256(&[(
            "link_standing_unnamed_record_layout.qv",
            LINK_CONTRACTS_QV,
        )]),
        &[
            (
                "untagged_typedef_struct_signature_refuses_fail_closed",
                untagged_typedef_struct_signature_refuses_fail_closed as fn(),
            ),
            (
                "untagged_typedef_union_signature_refuses_fail_closed",
                untagged_typedef_union_signature_refuses_fail_closed as fn(),
            ),
            (
                "untagged_inline_enum_signature_refuses_fail_closed",
                untagged_inline_enum_signature_refuses_fail_closed as fn(),
            ),
            (
                "tagged_record_with_unexpanded_unnamed_member_pointer_refuses_fail_closed",
                tagged_record_with_unexpanded_unnamed_member_pointer_refuses_fail_closed as fn(),
            ),
            (
                "tagged_record_with_unexpanded_unnamed_array_or_enum_member_refuses_fail_closed",
                tagged_record_with_unexpanded_unnamed_array_or_enum_member_refuses_fail_closed
                    as fn(),
            ),
            (
                "tagged_record_with_differing_embedded_unnamed_struct_refuses_fail_closed",
                tagged_record_with_differing_embedded_unnamed_struct_refuses_fail_closed as fn(),
            ),
            (
                "tagged_typedef_struct_with_matching_layout_admits_safe",
                tagged_typedef_struct_with_matching_layout_admits_safe as fn(),
            ),
            (
                "tagged_record_with_matching_embedded_unnamed_struct_admits_safe",
                tagged_record_with_matching_embedded_unnamed_struct_admits_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/link_standing_unnamed_record_layout.verdicts.lock"
    ));
}
