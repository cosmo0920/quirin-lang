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

//! Card `LINK-STANDING-MEMBER-CALL-TYPE` conformance tests.
//!
//! Verifies that rule 40 types member-delivered callback candidates by the
//! delivering member's function-pointer pointee type (`link_call_type::read_member`)
//! and refuses fail-closed on signature mismatch, record-layout mismatch, or
//! missing/unreadable member type:
//!
//! - Positive controls:
//!   1. Matching function-pointer member (`struct T { void *(*cb)(struct item *, size_t); };`)
//!      with typedef desugaring, `const` parameter qualifier dropping, and
//!      `const`-qualified member pointer agrees with the home definition.
//!   2. Nested struct member (`outer.ops.cb`) agrees with the home definition.
//!   3. `RunMemberFacts::members_delivering` discovers direct stores,
//!      member-to-member forwarding (`Flow::Member`), and transitive setter
//!      formal chains (`Flow::Formal` / `Flow::ErasedFormal`).
//! - Negative controls (must refuse fail-closed):
//!   4. Mismatched member function-pointer type refuses (`TYPE_DIFFERS`) even
//!   when the caller's declaration of the callback's name matches the home
//!   definition.
//!   5. Differing tagged record layout in the member's function-pointer
//!   parameter refuses (`TYPE_DIFFERS`).
//!   6. Missing or incomplete (forward-declared) record refuses
//!   (`TYPE_UNAVAILABLE`).
//!   7. Missing field refuses (`TYPE_UNAVAILABLE`).
//!   8. Non-function-pointer member (`void *cb;`, `int cb;`) refuses
//!   (`TYPE_UNAVAILABLE`).
//!   9. Unprototyped function-pointer member (`void (*cb)();`) refuses
//!   (`TYPE_UNAVAILABLE`).
//!   10. Member function-pointer naming an untagged record refuses
//!   (`TYPE_UNAVAILABLE`).
//!   11. Invalid or union-wildcard member key (`T.u.*@arm.cb`, `T`, `""`)
//!   refuses (`TYPE_UNAVAILABLE`).
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, no `typedef enum`, and no hosted
//! `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::callback_member_closure::{Flow, MemberFacts};
use qcore_c_gateway::legacy_c::{CCompilerDialect, CSourceInput, LegacyCertificateRequest};
use qcore_c_gateway::link_call_type::{self, CallType};
use qcore_c_gateway::link_call_type::{
    Layouts, TYPE_DIFFERS, TYPE_UNAVAILABLE, read_caller, read_home, record_layouts,
};
use qcore_c_gateway::member_run_facts::RunMemberFacts;
use qcore_contract::contract_loader::load_resource_contract_sources;

/// Reads a member's call type, and reports the admission to the lock replay.
fn read_member(
    source: &str,
    request: &LegacyCertificateRequest,
    dialect: CCompilerDialect,
    member: &str,
) -> Result<CallType, String> {
    let outcome = link_call_type::read_member(source, request, dialect, member);
    verdict_lock::record_admission(&format!("// member: {member}\n{source}"), &outcome);
    outcome
}

/// One side of a comparison as text: its type and the layouts it resolves.
fn side(one: Result<&CallType, &str>, layouts: &dyn Fn(&str) -> Option<Option<String>>) -> String {
    match one {
        Ok(ty) => {
            let records = ty.records.iter().map(|name| (name, layouts(name)));
            format!("{ty:?} {:?}", records.collect::<Vec<_>>())
        }
        Err(reason) => reason.to_owned(),
    }
}

/// Compares two call types, and reports the admission to the lock replay.
fn agree(
    caller: Result<&CallType, &str>,
    caller_layouts: &dyn Fn(&str) -> Option<Option<String>>,
    home: Result<&CallType, &str>,
    home_layouts: &dyn Fn(&str) -> Option<Option<String>>,
) -> Result<(), String> {
    let outcome = link_call_type::agree(caller, caller_layouts, home, home_layouts);
    verdict_lock::record_admission(
        &format!(
            "// caller: {}\n// home: {}",
            side(caller, caller_layouts),
            side(home, home_layouts)
        ),
        &outcome,
    );
    outcome
}

// LLP64-safe contract fixture using `.qv` extension and `usize` matching `__SIZE_TYPE__`.
const MEMBER_CONTRACTS_QV: &str = r#"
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

// LLP64-safe C prelude: `__SIZE_TYPE__` matches `usize` on both Linux LP64
// and Windows LLP64 without hosted headers.
const SIZE_T_PRELUDE: &str = "typedef __SIZE_TYPE__ size_t;\n";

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

#[test]
fn matching_member_function_pointer_agrees_with_home_definition() {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "link_standing_member_call_type.qv".to_owned(),
        MEMBER_CONTRACTS_QV.to_owned(),
    )]))
    .expect("link_standing_member_call_type.qv loads");
    assert!(contracts.functions().contains_key("q_alloc"));

    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{SIZE_T_PRELUDE}\
         struct item {{ int tag; size_t len; }};\n\
         typedef struct item item_t;\n\
         void *cb_home(item_t *p, size_t n) {{ (void)p; (void)n; return 0; }}\n"
    );
    let caller_src = format!(
        "{SIZE_T_PRELUDE}\
         struct item {{ int tag; size_t len; }};\n\
         typedef void *(*cb_fn)(struct item *p, const size_t n);\n\
         struct T {{ cb_fn const cb; }};\n\
         void *caller(struct T *t, struct item *p, size_t n) {{ return t->cb(p, n); }}\n"
    );

    let home_ty = read_home(&home_src, &req, CCompilerDialect::C17, "cb_home").unwrap();
    let member_ty = read_member(&caller_src, &req, CCompilerDialect::C17, "T.cb").unwrap();
    assert_eq!(member_ty.signature, home_ty.signature);
    assert_eq!(
        member_ty.records,
        BTreeSet::from(["struct item".to_owned()])
    );

    let home_layouts = record_layouts(&home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(&caller_src, &req, CCompilerDialect::C17).unwrap();
    agree(
        Ok(&member_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .expect("matching member function-pointer type must agree with home");
}

#[test]
fn nested_struct_member_function_pointer_agrees_with_home() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{SIZE_T_PRELUDE}\
         int nested_cb(size_t n) {{ return n == 0 ? 0 : 1; }}\n"
    );
    let caller_src = format!(
        "{SIZE_T_PRELUDE}\
         struct inner {{ int (*cb)(size_t n); }};\n\
         struct outer {{ struct inner ops; }};\n\
         int caller(struct outer *o, size_t n) {{ return o->ops.cb(n); }}\n"
    );

    let home_ty = read_home(&home_src, &req, CCompilerDialect::C17, "nested_cb").unwrap();
    let member_ty = read_member(&caller_src, &req, CCompilerDialect::C17, "outer.ops.cb").unwrap();
    let empty = Layouts::new();
    agree(
        Ok(&member_ty),
        &layout_lookup(&empty),
        Ok(&home_ty),
        &layout_lookup(&empty),
    )
    .expect("matching nested member function-pointer type must agree with home");
}

#[test]
fn mismatched_member_type_refuses_even_when_caller_name_decl_matches() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = format!(
        "{SIZE_T_PRELUDE}\
         void *cb_home(size_t n) {{ (void)n; return 0; }}\n"
    );
    // Caller declares `cb_home` with the exact home signature, but `T.cb` has
    // a mismatched function-pointer type (`int (*)(int, int)`).
    let caller_src = format!(
        "{SIZE_T_PRELUDE}\
         void *cb_home(size_t n);\n\
         struct T {{ int (*cb)(int a, int b); }};\n\
         int caller(struct T *t) {{ return t->cb(1, 2); }}\n"
    );

    let home_ty = read_home(&home_src, &req, CCompilerDialect::C17, "cb_home").unwrap();
    let decl_ty = read_caller(&caller_src, &req, CCompilerDialect::C17, "cb_home").unwrap();
    let empty = Layouts::new();
    // Name declaration alone would agree...
    agree(
        Ok(&decl_ty),
        &layout_lookup(&empty),
        Ok(&home_ty),
        &layout_lookup(&empty),
    )
    .expect("caller's name declaration matches home");

    // ...but the delivering member's function-pointer type disagrees and MUST refuse.
    let member_ty = read_member(&caller_src, &req, CCompilerDialect::C17, "T.cb").unwrap();
    let err = agree(
        Ok(&member_ty),
        &layout_lookup(&empty),
        Ok(&home_ty),
        &layout_lookup(&empty),
    )
    .unwrap_err();
    assert!(
        err.starts_with(TYPE_DIFFERS),
        "mismatched member type must fail with TYPE_DIFFERS, got: {err}"
    );
}

#[test]
fn differing_record_layout_in_member_signature_refuses() {
    if !clang_available() {
        return;
    }
    let req = default_request();
    let home_src = "\
        struct item { int a; };\n\
        void cb_home(struct item *p) { (void)p; }\n";
    let caller_src = "\
        struct item { long long a; long long b; };\n\
        struct T { void (*cb)(struct item *p); };\n\
        void caller(struct T *t, struct item *p) { t->cb(p); }\n";

    let home_ty = read_home(home_src, &req, CCompilerDialect::C17, "cb_home").unwrap();
    let member_ty = read_member(caller_src, &req, CCompilerDialect::C17, "T.cb").unwrap();
    let home_layouts = record_layouts(home_src, &req, CCompilerDialect::C17).unwrap();
    let caller_layouts = record_layouts(caller_src, &req, CCompilerDialect::C17).unwrap();

    let err = agree(
        Ok(&member_ty),
        &layout_lookup(&caller_layouts),
        Ok(&home_ty),
        &layout_lookup(&home_layouts),
    )
    .unwrap_err();
    assert!(
        err.starts_with(TYPE_DIFFERS) && err.contains("different layouts"),
        "expected differing record layout refusal, got: {err}"
    );
}

#[test]
fn missing_non_fn_ptr_no_proto_and_untagged_members_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    let req = default_request();

    // Missing / incomplete record.
    let incomplete_src = "struct T;\nvoid caller(struct T *t) { (void)t; }\n";
    let err = read_member(incomplete_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    // Missing field.
    let missing_field_src = "struct T { int x; };\nvoid caller(struct T *t) { (void)t; }\n";
    let err = read_member(missing_field_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    // Non-function-pointer field (`void *` and scalar `int`).
    let void_ptr_src = "struct T { void *cb; };\nvoid caller(struct T *t) { (void)t; }\n";
    let err = read_member(void_ptr_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    let scalar_src = "struct T { int cb; };\nvoid caller(struct T *t) { (void)t; }\n";
    let err = read_member(scalar_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    // Unprototyped function-pointer member `void (*cb)()`.
    let no_proto_src = "struct T { void (*cb)(); };\nvoid caller(struct T *t) { t->cb(); }\n";
    let err = read_member(no_proto_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    // Untagged record in member's function-pointer signature.
    let untagged_src = "\
        typedef struct { int a; } anon_t;\n\
        struct T { void (*cb)(anon_t *p); };\n\
        void caller(struct T *t, anon_t *p) { t->cb(p); }\n";
    let err = read_member(untagged_src, &req, CCompilerDialect::C17, "T.cb").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");

    // Invalid / union-wildcard member keys.
    for bad_key in ["", "T", "T.", ".cb", "T.u.*@arm.cb", "T.cb; int x"] {
        let err = read_member(missing_field_src, &req, CCompilerDialect::C17, bad_key).unwrap_err();
        assert!(
            err.starts_with(TYPE_UNAVAILABLE),
            "bad key `{bad_key}` must refuse fail-closed, got: {err}"
        );
    }
}

#[test]
fn run_member_facts_members_delivering_tracks_direct_forwarded_and_setter_flows() {
    let mut unit1 = MemberFacts::default();
    unit1.stores.insert(
        "Direct.cb".into(),
        BTreeSet::from([Flow::Function {
            name: "cb_home".into(),
        }]),
    );
    unit1.stores.insert(
        "Forwarded.cb".into(),
        BTreeSet::from([Flow::Member {
            member: "Direct.cb".into(),
        }]),
    );
    unit1.stores.insert(
        "SetterTarget.cb".into(),
        BTreeSet::from([Flow::Formal {
            function: "register_cb".into(),
            index: 1,
        }]),
    );
    unit1.stores.insert(
        "Unrelated.cb".into(),
        BTreeSet::from([Flow::Function {
            name: "other_cb".into(),
        }]),
    );

    let mut unit2 = MemberFacts::default();
    unit2.calls.insert(
        "register_cb".into(),
        BTreeMap::from([(
            1,
            BTreeSet::from([Flow::Function {
                name: "cb_home".into(),
            }]),
        )]),
    );

    let run = RunMemberFacts::new(vec![unit1, unit2], BTreeMap::new());
    assert_eq!(
        run.members_delivering("cb_home"),
        BTreeSet::from([
            "Direct.cb".to_owned(),
            "Forwarded.cb".to_owned(),
            "SetterTarget.cb".to_owned(),
        ])
    );
    assert_eq!(
        run.members_delivering("other_cb"),
        BTreeSet::from(["Unrelated.cb".to_owned()])
    );
    assert!(run.members_delivering("never_stored").is_empty());
}

/// Every case above, replayed and pinned by
/// `locks/link_standing_member_call_type.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "link_standing_member_call_type",
        "per-case",
        "link_standing_member_call_type",
        &verdict_lock::canonical_contracts_sha256(&[(
            "link_standing_member_call_type.qv",
            MEMBER_CONTRACTS_QV,
        )]),
        &[
            (
                "matching_member_function_pointer_agrees_with_home_definition",
                matching_member_function_pointer_agrees_with_home_definition as fn(),
            ),
            (
                "nested_struct_member_function_pointer_agrees_with_home",
                nested_struct_member_function_pointer_agrees_with_home as fn(),
            ),
            (
                "mismatched_member_type_refuses_even_when_caller_name_decl_matches",
                mismatched_member_type_refuses_even_when_caller_name_decl_matches as fn(),
            ),
            (
                "differing_record_layout_in_member_signature_refuses",
                differing_record_layout_in_member_signature_refuses as fn(),
            ),
            (
                "missing_non_fn_ptr_no_proto_and_untagged_members_refuse_fail_closed",
                missing_non_fn_ptr_no_proto_and_untagged_members_refuse_fail_closed as fn(),
            ),
            (
                "run_member_facts_members_delivering_tracks_direct_forwarded_and_setter_flows",
                run_member_facts_members_delivering_tracks_direct_forwarded_and_setter_flows
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/link_standing_member_call_type.verdicts.lock"
    ));
}
