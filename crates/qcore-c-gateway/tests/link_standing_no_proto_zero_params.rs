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

//! Card `LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS` conformance tests.
//!
//! Verifies C11 6.7.6.3p14 & 6.5.2.2p6 narrow zero-parameter no-prototype
//! agreement (`link_call_type::{read_home, read_caller, agree}`) and
//! fail-closed refusal of every out-of-scope case:
//!
//! - Positive controls:
//!   1. Both units use `FunctionNoProtoType` with equal return types (`int`
//!      and `__SIZE_TYPE__`), home defines 0 parameters, and every caller use
//!      is a direct 0-argument call (including nested calls and `(f)()`).
//!   2. Typedef return types desugar identically across caller and home.
//!   3. Tagged struct return type with equal complete layouts agrees.
//!   4. Local variable shadowing the callee name does not falsely refuse.
//!   5. Existing prototype-only `read` still refuses `FunctionNoProtoType`,
//!      and prototyped `read_home` / `read_caller` remain compatible.
//! - Negative fail-closed controls:
//!   6. Caller calls unprototyped callee with 1+ arguments (`f(1)`, `f(1, 2)`,
//!   `f(f())`).
//!   7. Caller takes address or uses callee outside a direct 0-arg call
//!   (`&f`, `p = f`, `take(f)`, `return f`, file-scope initializer,
//!   `(&f)()`, `(*f)()`, `(c ? f : g)()`).
//!   8. Home unit defines a K&R function with 1+ parameters (`int f(a) int a;`).
//!   9. Home unit has only a declaration without a defining body.
//!  10. Mismatched return types (`int` vs `unsigned int` / `__SIZE_TYPE__`).
//!  11. Mixed prototype / no-prototype (caller no-proto vs home proto, and
//!      caller proto vs home no-proto) refuse with a message mentioning
//!      `no prototype`.
//!  12. Tagged struct return type with differing layouts refuses.
//!  13. Block-scope declaration refuses.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of `size_t` / plain `long`, no `typedef enum`, and no hosted
//! `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeSet;

use qcore_c_gateway::legacy_c::{CCompilerDialect, CSourceInput, LegacyCertificateRequest};
use qcore_c_gateway::link_call_type::{
    Layouts, NO_PROTO_ZERO_PARAMS_PREFIX, TYPE_DIFFERS, TYPE_UNAVAILABLE, agree, read, read_caller,
    read_home, record_layouts,
};

fn empty_request() -> LegacyCertificateRequest {
    LegacyCertificateRequest {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        preprocessor_options: Vec::new(),
        input: CSourceInput::default(),
    }
}

fn check_pair(caller_src: &str, home_src: &str, name: &str) -> Result<(), String> {
    let request = empty_request();
    let caller = read_caller(caller_src, &request, CCompilerDialect::Gnu17, name);
    let home = read_home(home_src, &request, CCompilerDialect::Gnu17, name);
    let caller_layouts = if caller.as_ref().is_ok_and(|c| !c.records.is_empty()) {
        record_layouts(caller_src, &request, CCompilerDialect::Gnu17).unwrap_or_default()
    } else {
        Layouts::new()
    };
    let home_layouts = if home.as_ref().is_ok_and(|h| !h.records.is_empty()) {
        record_layouts(home_src, &request, CCompilerDialect::Gnu17).unwrap_or_default()
    } else {
        Layouts::new()
    };
    let get_caller = |rec: &str| caller_layouts.get(rec).cloned();
    let get_home = |rec: &str| home_layouts.get(rec).cloned();
    let outcome = agree(
        caller.as_ref().map_err(String::as_str),
        &get_caller,
        home.as_ref().map_err(String::as_str),
        &get_home,
    );
    verdict_lock::record_admission(
        &format!("// callee: {name}\n// caller unit\n{caller_src}\n// home unit\n{home_src}"),
        &outcome,
    );
    outcome
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn both_no_proto_zero_params_equal_return_and_zero_arg_calls_agree() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // Use __SIZE_TYPE__ for LLP64 safety (Linux LP64 and Windows LLP64).
    let home = "\
int mk_net_init();\n\
int mk_net_init() { return 0; }\n\
__SIZE_TYPE__ cio_getpagesize() { return 4096; }\n";
    let caller = "\
int mk_net_init();\n\
__SIZE_TYPE__ cio_getpagesize();\n\
int sink(int x) { return x; }\n\
int run(void) { return sink(mk_net_init()) + (mk_net_init)(); }\n\
__SIZE_TYPE__ page(void) { return cio_getpagesize(); }\n";

    let request = empty_request();
    let home_init = read_home(home, &request, CCompilerDialect::Gnu17, "mk_net_init").unwrap();
    let caller_init =
        read_caller(caller, &request, CCompilerDialect::Gnu17, "mk_net_init").unwrap();
    assert!(
        home_init.signature.starts_with(NO_PROTO_ZERO_PARAMS_PREFIX),
        "{home_init:?}"
    );
    assert_eq!(caller_init, home_init);

    check_pair(caller, home, "mk_net_init").unwrap();
    check_pair(caller, home, "cio_getpagesize").unwrap();
}

#[test]
fn typedef_return_types_desugar_for_no_proto_zero_params() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // Use __SIZE_TYPE__ for LLP64 safety.
    let home = "__SIZE_TYPE__ get_size() { return 64; }\n";
    let caller = "\
typedef __SIZE_TYPE__ my_sz_t;\n\
my_sz_t get_size();\n\
my_sz_t use_size(void) { return get_size(); }\n";

    check_pair(caller, home, "get_size").unwrap();
}

#[test]
fn tagged_struct_return_with_matching_layout_agrees() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // Use __SIZE_TYPE__ for LLP64 safety.
    let home = "\
struct cfg { __SIZE_TYPE__ n; int ok; };\n\
struct cfg load_cfg() { struct cfg c = { 1, 1 }; return c; }\n";
    let caller = "\
struct cfg { __SIZE_TYPE__ n; int ok; };\n\
struct cfg load_cfg();\n\
int check_cfg(void) { struct cfg c = load_cfg(); return c.ok; }\n";

    let request = empty_request();
    let read_h = read_home(home, &request, CCompilerDialect::Gnu17, "load_cfg").unwrap();
    assert_eq!(read_h.records, BTreeSet::from(["struct cfg".to_owned()]));
    check_pair(caller, home, "load_cfg").unwrap();
}

#[test]
fn local_variable_shadowing_callee_name_does_not_falsely_refuse() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "int f() { return 7; }\n";
    let caller = "\
int f();\n\
int use_local(void) { int f = 3; return f; }\n\
int use_call(void) { return f(); }\n";

    check_pair(caller, home, "f").unwrap();
}

#[test]
fn prototype_only_read_still_refuses_no_proto_and_prototyped_pairs_still_agree() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let request = empty_request();
    let err = read("int f();\n", &request, CCompilerDialect::Gnu17, "f").unwrap_err();
    assert!(err.starts_with(TYPE_UNAVAILABLE), "{err}");
    assert!(err.contains("no prototype"), "{err}");

    let proto_home = "int f(void) { return 1; }\n";
    let proto_caller = "int f(void);\nint g(void) { return f(); }\n";
    check_pair(proto_caller, proto_home, "f").unwrap();
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn caller_nonzero_argument_calls_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "int f() { return 0; }\n";
    let cases = [
        ("one arg", "int f();\nint g(void) { return f(1); }\n"),
        ("two args", "int f();\nint g(void) { return f(1, 2); }\n"),
        ("nested arg", "int f();\nint g(void) { return f(f()); }\n"),
        (
            "mixed zero and nonzero",
            "int f();\nint g(void) { return f() + f(9); }\n",
        ),
    ];
    for (label, caller) in cases {
        let err = check_pair(caller, home, "f").unwrap_err();
        assert!(
            err.contains(TYPE_UNAVAILABLE),
            "{label}: expected unavailable refusal, got `{err}`"
        );
    }
}

#[test]
fn caller_address_taken_or_indirect_use_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "int f() { return 0; }\n";
    let cases = [
        (
            "address-of local",
            "int f();\nvoid g(void) { int (*p)() = &f; (void)p; }\n",
        ),
        (
            "decay to pointer local",
            "int f();\nvoid g(void) { int (*p)() = f; (void)p; }\n",
        ),
        (
            "passed as callback",
            "int f();\nvoid take(int (*)());\nvoid g(void) { take(f); }\n",
        ),
        (
            "returned as pointer",
            "int f();\nint (*g(void))() { return f; }\n",
        ),
        (
            "file-scope initializer",
            "int f();\nint (*global_fp)() = f;\n",
        ),
        (
            "call through &f",
            "int f();\nint g(void) { return (&f)(); }\n",
        ),
        (
            "call through *f",
            "int f();\nint g(void) { return (*f)(); }\n",
        ),
        (
            "conditional callee",
            "int f();\nint h();\nint g(int c) { return (c ? f : h)(); }\n",
        ),
    ];
    for (label, caller) in cases {
        let err = check_pair(caller, home, "f").unwrap_err();
        assert!(
            err.contains(TYPE_UNAVAILABLE),
            "{label}: expected unavailable refusal, got `{err}`"
        );
    }
}

#[test]
fn home_kr_definition_with_parameters_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let caller = "int f();\nint g(void) { return f(); }\n";
    let one_param = "int f(a) int a; { return a; }\n";
    let two_params = "int f(a, b) int a; int b; { return a + b; }\n";

    for (label, home) in [("one param", one_param), ("two params", two_params)] {
        let err = check_pair(caller, home, "f").unwrap_err();
        assert!(
            err.contains(TYPE_UNAVAILABLE),
            "{label}: expected unavailable refusal, got `{err}`"
        );
    }
}

#[test]
fn home_without_defining_body_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "int f();\n";
    let caller = "int f();\nint g(void) { return f(); }\n";
    let err = check_pair(caller, home, "f").unwrap_err();
    assert!(err.contains(TYPE_UNAVAILABLE), "{err}");
}

#[test]
fn mismatched_return_types_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // Use unsigned int and __SIZE_TYPE__ for LLP64 safety.
    let home = "unsigned int f() { return 0u; }\n";
    let caller = "int f();\nint g(void) { return f(); }\n";
    let err = check_pair(caller, home, "f").unwrap_err();
    assert!(err.starts_with(TYPE_DIFFERS), "{err}");

    let home_sz = "__SIZE_TYPE__ f() { return 0; }\n";
    let err_sz = check_pair(caller, home_sz, "f").unwrap_err();
    assert!(err_sz.starts_with(TYPE_DIFFERS), "{err_sz}");
}

#[test]
fn mixed_prototype_and_no_prototype_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let proto_home = "int f(void) { return 0; }\n";
    let no_proto_caller = "int f();\nint g(void) { return f(); }\n";
    let err1 = check_pair(no_proto_caller, proto_home, "f").unwrap_err();
    assert!(err1.starts_with(TYPE_DIFFERS), "{err1}");
    assert!(err1.contains("no prototype"), "{err1}");

    let no_proto_home = "int f() { return 0; }\n";
    let proto_caller = "int f(void);\nint g(void) { return f(); }\n";
    let err2 = check_pair(proto_caller, no_proto_home, "f").unwrap_err();
    assert!(err2.starts_with(TYPE_DIFFERS), "{err2}");
    assert!(err2.contains("no prototype"), "{err2}");
}

#[test]
fn differing_return_struct_layouts_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "\
struct cfg { int a; int b; };\n\
struct cfg load_cfg() { struct cfg c = { 1, 2 }; return c; }\n";
    let caller = "\
struct cfg { int a; };\n\
struct cfg load_cfg();\n\
int check_cfg(void) { struct cfg c = load_cfg(); return c.a; }\n";
    let err = check_pair(caller, home, "load_cfg").unwrap_err();
    assert!(err.starts_with(TYPE_DIFFERS), "{err}");
}

#[test]
fn block_scope_no_proto_declaration_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = "int f() { return 0; }\n";
    let caller = "int g(void) { extern int f(); return f(); }\n";
    let err = check_pair(caller, home, "f").unwrap_err();
    assert!(err.contains(TYPE_UNAVAILABLE), "{err}");
    assert!(
        err.contains("undeclared identifier") || err.contains("block-scope"),
        "{err}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/link_standing_no_proto_zero_params.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "link_standing_no_proto_zero_params",
        "per-case",
        "link_standing_no_proto_zero_params",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "both_no_proto_zero_params_equal_return_and_zero_arg_calls_agree",
                both_no_proto_zero_params_equal_return_and_zero_arg_calls_agree as fn(),
            ),
            (
                "typedef_return_types_desugar_for_no_proto_zero_params",
                typedef_return_types_desugar_for_no_proto_zero_params as fn(),
            ),
            (
                "tagged_struct_return_with_matching_layout_agrees",
                tagged_struct_return_with_matching_layout_agrees as fn(),
            ),
            (
                "local_variable_shadowing_callee_name_does_not_falsely_refuse",
                local_variable_shadowing_callee_name_does_not_falsely_refuse as fn(),
            ),
            (
                "prototype_only_read_still_refuses_no_proto_and_prototyped_pairs_still_agree",
                prototype_only_read_still_refuses_no_proto_and_prototyped_pairs_still_agree
                    as fn(),
            ),
            (
                "caller_nonzero_argument_calls_fail_closed",
                caller_nonzero_argument_calls_fail_closed as fn(),
            ),
            (
                "caller_address_taken_or_indirect_use_fails_closed",
                caller_address_taken_or_indirect_use_fails_closed as fn(),
            ),
            (
                "home_kr_definition_with_parameters_fails_closed",
                home_kr_definition_with_parameters_fails_closed as fn(),
            ),
            (
                "home_without_defining_body_fails_closed",
                home_without_defining_body_fails_closed as fn(),
            ),
            (
                "mismatched_return_types_fail_closed",
                mismatched_return_types_fail_closed as fn(),
            ),
            (
                "mixed_prototype_and_no_prototype_fail_closed",
                mixed_prototype_and_no_prototype_fail_closed as fn(),
            ),
            (
                "differing_return_struct_layouts_fail_closed",
                differing_return_struct_layouts_fail_closed as fn(),
            ),
            (
                "block_scope_no_proto_declaration_fails_closed",
                block_scope_no_proto_declaration_fails_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/link_standing_no_proto_zero_params.verdicts.lock"
    ));
}
