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

//! Card **CG22-DESIGNATOR-ACTUAL-ELABORATION** — end-to-end LLP64-safe
//! conformance suite verifying that:
//!
//! 1. A function designator passed as an actual (`register_cb(helper)`) inside
//!    an elaborated expression is refused fail-closed (non-`Safe`), distinct
//!    from a genuine indirect call (`"indirect call (CG22)"`).
//! 2. An unmodeled compiler builtin (`__builtin_clz`) inside an elaborated
//!    expression is refused fail-closed (non-`Safe`), distinct from a genuine
//!    indirect call.
//! 3. Genuine indirect calls (`fp(p)`, `(*fp)(p)`, `s->cb(p)`) remain refused
//!    fail-closed (`Unknown`).
//! 4. Direct contracted calls remain `Safe` with certificate recheck.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`), one
//! function definition per `source` string, so every contract position reads
//! identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn s_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn s_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
struct S { int a; void (*cb)(struct S *); };\n\
struct S *s_alloc(__SIZE_TYPE__ n);\n\
void s_free(struct S *p);\n\
void helper(struct S *p);\n\
int register_cb(void (*cb)(struct S *));";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "designator_actual_elaboration.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent CG22 designator actual test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            let recheck = check_legacy_safety_certificate(&certificate);
            assert!(
                recheck.is_ok(),
                "certificate recheck failed for `{label}`: {recheck:?}\n{body}"
            );
        }
        other => panic!("expected Safe for `{label}`, got {other:?}\n{body}"),
    }
}

fn assert_unknown(label: &str, body: &str) -> String {
    let result = analyze(body);
    match result {
        UnrestrictedLegacyResult::Unknown { reason, .. } => reason,
        other => panic!("expected Unknown for `{label}`, got {other:?}\n{body}"),
    }
}

#[test]
fn function_designator_passed_as_actual_refuses_fail_closed_without_indirect_call_label() {
    if !clang_available() {
        return;
    }
    let reason = assert_unknown(
        "register_cb(helper) inside elaborated comma assignment",
        "void w(void) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             int x = 0;\n\
             x = (register_cb(helper), 1);\n\
             (void)x;\n\
             s_free(p);\n\
         }",
    );
    assert!(
        !reason.contains("indirect call (CG22)"),
        "function designator actual must not be mislabeled as `indirect call (CG22)`: {reason}"
    );
}

#[test]
fn unmodeled_builtin_inside_elaborated_expr_refuses_fail_closed_without_indirect_call_label() {
    if !clang_available() {
        return;
    }
    let reason = assert_unknown(
        "__builtin_clz inside elaborated comma assignment",
        "void w(unsigned int n) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             int x = 0;\n\
             x = (__builtin_clz(n), 1);\n\
             (void)x;\n\
             s_free(p);\n\
         }",
    );
    assert!(
        !reason.contains("indirect call (CG22)"),
        "unmodeled builtin must not be mislabeled as `indirect call (CG22)`: {reason}"
    );
}

#[test]
fn genuine_indirect_call_through_formal_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let _reason = assert_unknown(
        "genuine indirect call fp(p)",
        "void w(void (*fp)(struct S *)) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             fp(p);\n\
             s_free(p);\n\
         }",
    );
}

#[test]
fn genuine_indirect_call_through_deref_in_elaborated_expr_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let _reason = assert_unknown(
        "genuine indirect call (*fp)(p) in elaborated comma assignment",
        "void w(void (*fp)(struct S *)) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             int x = 0;\n\
             x = ((*fp)(p), 1);\n\
             (void)x;\n\
             s_free(p);\n\
         }",
    );
}

#[test]
fn genuine_indirect_call_through_struct_member_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let _reason = assert_unknown(
        "genuine indirect call s->cb(p)",
        "void w(struct S *s) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             s->cb(p);\n\
             s_free(p);\n\
         }",
    );
}

#[test]
fn direct_contracted_call_remains_safe_with_certificate_recheck() {
    assert_safe(
        "direct contracted s_alloc and s_free",
        "void w(void) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             s_free(p);\n\
         }",
    );
}

#[test]
fn direct_contracted_call_with_elaborated_scalar_expr_is_safe() {
    assert_safe(
        "direct contracted calls alongside elaborated scalar increment",
        "void w(int n) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             int x = 0;\n\
             x = (n++, 1);\n\
             (void)x;\n\
             s_free(p);\n\
         }",
    );
}

#[test]
fn leak_alongside_designator_actual_never_safe() {
    if !clang_available() {
        return;
    }
    let result = analyze(
        "void w(void) {\n\
             struct S *p = s_alloc(sizeof(struct S));\n\
             int x = 0;\n\
             x = (register_cb(helper), 1);\n\
             (void)x;\n\
             (void)p;\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "leaked allocation alongside designator actual must stay non-Safe, got {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/designator_actual_elaboration.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("designator_actual_elaboration","w","designator_actual_elaboration",&verdict_lock::canonical_contracts_sha256(&[("designator_actual_elaboration.qcore", CONTRACTS)]),&[("function_designator_passed_as_actual_refuses_fail_closed_without_indirect_call_label", function_designator_passed_as_actual_refuses_fail_closed_without_indirect_call_label as fn()),("unmodeled_builtin_inside_elaborated_expr_refuses_fail_closed_without_indirect_call_label", unmodeled_builtin_inside_elaborated_expr_refuses_fail_closed_without_indirect_call_label as fn()),("genuine_indirect_call_through_formal_refuses_fail_closed", genuine_indirect_call_through_formal_refuses_fail_closed as fn()),("genuine_indirect_call_through_deref_in_elaborated_expr_refuses_fail_closed", genuine_indirect_call_through_deref_in_elaborated_expr_refuses_fail_closed as fn()),("genuine_indirect_call_through_struct_member_refuses_fail_closed", genuine_indirect_call_through_struct_member_refuses_fail_closed as fn()),("direct_contracted_call_remains_safe_with_certificate_recheck", direct_contracted_call_remains_safe_with_certificate_recheck as fn()),("direct_contracted_call_with_elaborated_scalar_expr_is_safe", direct_contracted_call_with_elaborated_scalar_expr_is_safe as fn()),("leak_alongside_designator_actual_never_safe", leak_alongside_designator_actual_never_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/designator_actual_elaboration.verdicts.lock"
    ));
}
