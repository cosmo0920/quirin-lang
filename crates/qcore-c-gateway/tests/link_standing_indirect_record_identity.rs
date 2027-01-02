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

//! Card `LINK-STANDING-INDIRECT-RECORD-IDENTITY` conformance tests.
//!
//! Verifies fail-closed transitive record-layout agreement across translation
//! units when a tagged record named in a function signature reaches other
//! tagged records through member pointers, function-pointer members, or
//! recursive pointer chains:
//!
//! - Negative controls (must refuse fail-closed; never admit cross-unit link):
//!   1. Member-pointer target `struct inner` with differing layout across TUs
//!      refuses in `link_call_type::agree` (`TYPE_DIFFERS`) and in cross-unit
//!      `link_audit_with_context` (`RefusedRecordLayout`, caller `Unknown`).
//!   2. Member-pointer target `union payload` with differing layout across TUs
//!      refuses in `link_call_type::agree` (`TYPE_DIFFERS`) and in cross-unit
//!      `link_audit_with_context` (`RefusedRecordLayout`, caller `Unknown`).
//!   3. Two-hop nested member-pointer chain `struct outer -> struct mid ->
//!      struct leaf` where `struct leaf` differs across TUs refuses in both
//!      `link_call_type::agree` and `link_audit_with_context`.
//!   4. Member-pointer target `struct inner` opaque/incomplete in one TU while
//!      `struct outer` is complete in both refuses fail-closed in both
//!      `link_call_type::agree` and `link_audit_with_context`.
//!   5. Function-pointer member `int (*cb)(struct ctx *)` whose parameter
//!      record `struct ctx` differs across TUs refuses in both
//!      `link_call_type::agree` and `link_audit_with_context`.
//!   6. Mutually recursive cycle `struct a <-> struct b` where `struct b`
//!      differs across TUs terminates and refuses fail-closed.
//! - Positive controls (must admit and certify `Safe`):
//!   7. Matching member-pointer target `struct inner` across TUs agrees in
//!   `link_call_type::agree` and admits `link_audit_with_context`
//!   (`Verdict::Safe`).
//!   8. Matching two-hop chain and self-referential cycle (`struct node *next`)
//!   across TUs agree in `link_call_type::agree` and admit
//!   `link_audit_with_context` (`Verdict::Safe`).
//!   9. Direct (depth-0) opaque handle (`struct handle;` in caller vs complete
//!   `struct handle { int fd; };` in home, with no member pointers) still
//!   agrees and admits (`Verdict::Safe`).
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
use qcore_c_gateway::link_call_type::{Layouts, TYPE_DIFFERS, agree, read, record_layouts};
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
            "qcore-link-indirect-record-identity-{}-{}",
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
        "link_standing_indirect_record_identity.qv".to_owned(),
        LINK_CONTRACTS_QV.to_owned(),
    )]))
    .expect("link_standing_indirect_record_identity.qv loads")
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
        premise: "link_standing_indirect_record_identity fixture".into(),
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

fn assert_refused_record_layout(home_src: &str, caller_src: &str, expected_record: &str) {
    let req = default_request();
    let home_ct = read(home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ct = read(caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(caller_src, &req, CCompilerDialect::C17).unwrap();

    let err = agree(
        Ok(&caller_ct),
        &layout_lookup(&caller_layouts),
        Ok(&home_ct),
        &layout_lookup(&home_layouts),
    )
    .unwrap_err();
    assert!(
        err.starts_with(TYPE_DIFFERS) && err.contains(expected_record),
        "expected TYPE_DIFFERS mentioning `{expected_record}`, got: {err}"
    );

    let report = link_pair(home_src, caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(caller.verdict, Verdict::Unknown);
    let refusals = report
        .cross_unit_link_refusals
        .get("caller.c::caller")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        refusals.iter().any(|v| matches!(
            v,
            LinkStandingVerdict::RefusedRecordLayout { record, .. } if record == expected_record
        )),
        "expected RefusedRecordLayout for `{expected_record}`, got {refusals:?}"
    );
}

fn assert_admitted_safe(home_src: &str, caller_src: &str) {
    let req = default_request();
    let home_ct = read(home_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let caller_ct = read(caller_src, &req, CCompilerDialect::C17, "helper").unwrap();
    let home_layouts = record_layouts(home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(caller_src, &req, CCompilerDialect::C17).unwrap();

    agree(
        Ok(&caller_ct),
        &layout_lookup(&caller_layouts),
        Ok(&home_ct),
        &layout_lookup(&home_layouts),
    )
    .expect("matching indirect records must agree");

    let report = link_pair(home_src, caller_src, "helper");
    let caller = &report.functions["caller.c::caller"];
    assert_eq!(
        caller.verdict,
        Verdict::Safe,
        "refusals={:?}",
        report.cross_unit_link_refusals
    );
    assert!(
        report
            .cross_unit_link_refusals
            .get("caller.c::caller")
            .is_none_or(Vec::is_empty),
        "unexpected refusals: {:?}",
        report.cross_unit_link_refusals
    );
}

#[test]
fn differing_member_pointer_target_struct_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner {{ int a; }};\n\
         struct outer {{ struct inner *p; size_t len; }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner {{ int a; int b; }};\n\
         struct outer {{ struct inner *p; size_t len; }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "struct inner");
}

#[test]
fn differing_member_pointer_target_union_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         union payload {{ int a; }};\n\
         struct outer {{ union payload *u; }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         union payload {{ int a; double d; }};\n\
         struct outer {{ union payload *u; }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "union payload");
}

#[test]
fn differing_two_hop_nested_member_pointer_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct leaf {{ int x; }};\n\
         struct mid {{ struct leaf *l; }};\n\
         struct outer {{ struct mid *m; }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct leaf {{ int x; int y; }};\n\
         struct mid {{ struct leaf *l; }};\n\
         struct outer {{ struct mid *m; }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "struct leaf");
}

#[test]
fn opaque_member_pointer_target_in_one_tu_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner {{ int a; }};\n\
         struct outer {{ struct inner *p; }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner;\n\
         struct outer {{ struct inner *p; }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "struct inner");
}

#[test]
fn differing_function_pointer_member_record_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct ctx {{ int a; }};\n\
         struct outer {{ int (*cb)(struct ctx *); }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct ctx {{ int a; int b; }};\n\
         struct outer {{ int (*cb)(struct ctx *); }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "struct ctx");
}

#[test]
fn differing_mutual_cycle_member_pointer_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct b;\n\
         struct a {{ struct b *b; }};\n\
         struct b {{ struct a *a; int tag; }};\n\
         void *helper(struct a *p) {{ (void)p; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct b;\n\
         struct a {{ struct b *b; }};\n\
         struct b {{ struct a *a; int tag; int extra; }};\n\
         void *helper(struct a *p);\n\
         int caller(struct a *p) {{\n\
             void *buf = helper(p);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_refused_record_layout(&home_src, &caller_src, "struct b");
}

#[test]
fn matching_member_pointer_record_admits_safe() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner {{ int a; size_t len; }};\n\
         struct outer {{ struct inner *p; int flags; }};\n\
         void *helper(struct outer *o) {{ (void)o; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct inner {{ int a; size_t len; }};\n\
         struct outer {{ struct inner *p; int flags; }};\n\
         void *helper(struct outer *o);\n\
         int caller(struct outer *o) {{\n\
             void *buf = helper(o);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_admitted_safe(&home_src, &caller_src);
}

#[test]
fn matching_deep_chain_and_self_referential_records_admit_safe() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct leaf {{ int v; }};\n\
         struct mid {{ struct leaf *leaf; }};\n\
         struct node {{ struct node *next; struct mid *mid; }};\n\
         void *helper(struct node *n) {{ (void)n; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct leaf {{ int v; }};\n\
         struct mid {{ struct leaf *leaf; }};\n\
         struct node {{ struct node *next; struct mid *mid; }};\n\
         void *helper(struct node *n);\n\
         int caller(struct node *n) {{\n\
             void *buf = helper(n);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_admitted_safe(&home_src, &caller_src);
}

#[test]
fn direct_opaque_handle_still_admits_safe() {
    if !clang_available() {
        return;
    }
    let home_src = format!(
        "{ALLOC_DECLS}\n\
         struct handle {{ int fd; }};\n\
         void *helper(struct handle *h) {{ (void)h; return q_alloc(16); }}\n"
    );
    let caller_src = format!(
        "{ALLOC_DECLS}\n\
         struct handle;\n\
         void *helper(struct handle *h);\n\
         int caller(struct handle *h) {{\n\
             void *buf = helper(h);\n\
             if (!buf) {{ return -1; }}\n\
             q_free(buf);\n\
             return 0;\n\
         }}\n"
    );
    assert_admitted_safe(&home_src, &caller_src);
}

/// Every case above, replayed and pinned by
/// `locks/link_standing_indirect_record_identity.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "link_standing_indirect_record_identity",
        "per-case",
        "link_standing_indirect_record_identity",
        &verdict_lock::canonical_contracts_sha256(&[(
            "link_standing_indirect_record_identity.qv",
            LINK_CONTRACTS_QV,
        )]),
        &[
            (
                "differing_member_pointer_target_struct_refuses_fail_closed",
                differing_member_pointer_target_struct_refuses_fail_closed as fn(),
            ),
            (
                "differing_member_pointer_target_union_refuses_fail_closed",
                differing_member_pointer_target_union_refuses_fail_closed as fn(),
            ),
            (
                "differing_two_hop_nested_member_pointer_refuses_fail_closed",
                differing_two_hop_nested_member_pointer_refuses_fail_closed as fn(),
            ),
            (
                "opaque_member_pointer_target_in_one_tu_refuses_fail_closed",
                opaque_member_pointer_target_in_one_tu_refuses_fail_closed as fn(),
            ),
            (
                "differing_function_pointer_member_record_refuses_fail_closed",
                differing_function_pointer_member_record_refuses_fail_closed as fn(),
            ),
            (
                "differing_mutual_cycle_member_pointer_refuses_fail_closed",
                differing_mutual_cycle_member_pointer_refuses_fail_closed as fn(),
            ),
            (
                "matching_member_pointer_record_admits_safe",
                matching_member_pointer_record_admits_safe as fn(),
            ),
            (
                "matching_deep_chain_and_self_referential_records_admit_safe",
                matching_deep_chain_and_self_referential_records_admit_safe as fn(),
            ),
            (
                "direct_opaque_handle_still_admits_safe",
                direct_opaque_handle_still_admits_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/link_standing_indirect_record_identity.verdicts.lock"
    ));
}
