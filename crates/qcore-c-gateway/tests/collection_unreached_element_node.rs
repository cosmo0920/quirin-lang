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

//! Card W43-COLLECTION-UNREACHED-ELEMENT-NODE — certificate firewall
//! containment for unreached element nodes carrying a fallback refusal.
//!
//! Element stores (`ElementStore`), element releases (`ElementRelease`), and
//! element null tests (`BranchOnElementNull`) wrap the classifier's
//! `LegacyInstruction::Unknown` refusal as `fallback`. When no abstract state
//! reaches such a node (because it sits on a pruned branch or in dead code
//! after `return`), it must be refused fail-closed (`Unknown`, never `Safe`),
//! while reachable resolved collection bodies stay `Safe` with a recheckable
//! certificate and reachable unresolved element nodes apply `fallback`.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` (never plain `long` or
//! `unsigned long` at contract positions) for LLP64 (Windows MSVC) parity.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// __SIZE_TYPE__ is used at usize contract positions for LLP64 (Windows) parity.
const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n); \
char *x_dup(const char *s); \
void x_free(void *p); \
void x_note(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "collection_unreached_element_node.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent unreached-element-node test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .expect("unrestricted C11 analysis completes")
}

fn assert_unknown_with_unsupported(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    match analyze(body) {
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            let summary = partial.expect("partial summary present on Unknown");
            let function = summary.functions.get("w").expect("function `w` present");
            assert!(
                function
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::Unsupported { .. })),
                "{label}: expected an Unsupported refusal diagnostic, got {:?}",
                function.diagnostics
            );
        }
        other => panic!("{label}: expected Unknown (fail-closed), got {other:?}"),
    }
}

// -- Unreached element nodes on pruned branches ------------------------------

#[test]
fn unreached_element_store_on_pruned_null_branch_is_unknown() {
    assert_unknown_with_unsupported(
        "unreached ElementStore behind pruned null-pointer guard",
        "void w(char **v) { char *p = 0; if (p) { v[0] = x_alloc(8); } }",
    );
}

#[test]
fn unreached_element_release_on_pruned_null_branch_is_unknown() {
    assert_unknown_with_unsupported(
        "unreached ElementRelease behind pruned null-pointer guard",
        "void w(char **v) { char *p = 0; if (p) { x_free(v[0]); } }",
    );
}

#[test]
fn unreached_element_null_test_on_pruned_null_branch_is_unknown() {
    assert_unknown_with_unsupported(
        "unreached BranchOnElementNull behind pruned null-pointer guard",
        "void w(char **v) { char *p = 0; if (p) { if (v[0]) { x_note(v); } } }",
    );
}

// -- Unreached element nodes in dead code after return -----------------------

#[test]
fn unreached_element_store_after_return_is_unknown() {
    assert_unknown_with_unsupported(
        "graph-unreachable ElementStore after return",
        "void w(char **v) { return; v[0] = x_alloc(8); }",
    );
}

#[test]
fn unreached_element_release_after_return_is_unknown() {
    assert_unknown_with_unsupported(
        "graph-unreachable ElementRelease after return",
        "void w(char **v) { return; x_free(v[0]); }",
    );
}

#[test]
fn unreached_element_null_test_after_return_is_unknown() {
    assert_unknown_with_unsupported(
        "graph-unreachable BranchOnElementNull after return",
        "void w(char **v) { return; if (v[0]) { x_note(v); } }",
    );
}

// -- Reachable resolved collection body stays Safe ---------------------------

#[test]
fn reachable_resolved_collection_body_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int w(const char *s, __SIZE_TYPE__ n) { \
    char **v; __SIZE_TYPE__ i; __SIZE_TYPE__ j; \
    v = x_alloc(64); if (!v) return 0; \
    for (i = 0; i < n; i++) { \
        v[i] = x_dup(s); \
        if (!v[i]) { \
            for (j = 0; j < i; j++) x_free(v[j]); \
            x_free(v); \
            return 0; \
        } \
    } \
    for (i = 0; i < n; i++) x_free(v[i]); \
    x_free(v); \
    return 1; \
}";
    match analyze(body) {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("reachable resolved collection certificate rechecks");
        }
        other => panic!("reachable resolved collection body must stay Safe, got {other:?}"),
    }
}

// -- Reachable unresolved element nodes apply fallback -----------------------

#[test]
fn reachable_unresolved_element_store_applies_fallback() {
    assert_unknown_with_unsupported(
        "reachable unresolved ElementStore on caller's array",
        "void w(char **v) { v[0] = x_alloc(8); }",
    );
}

#[test]
fn reachable_unresolved_element_release_applies_fallback() {
    assert_unknown_with_unsupported(
        "reachable unresolved ElementRelease on caller's array",
        "void w(char **v) { x_free(v[0]); }",
    );
}

#[test]
fn reachable_unresolved_element_null_test_applies_fallback() {
    assert_unknown_with_unsupported(
        "reachable unresolved BranchOnElementNull on caller's array",
        "void w(char **v) { if (v[0]) { x_note(v); } }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/collection_unreached_element_node.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "collection_unreached_element_node",
        "w",
        "collection_unreached_element_node",
        &verdict_lock::canonical_contracts_sha256(&[(
            "collection_unreached_element_node.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "unreached_element_store_on_pruned_null_branch_is_unknown",
                unreached_element_store_on_pruned_null_branch_is_unknown as fn(),
            ),
            (
                "unreached_element_release_on_pruned_null_branch_is_unknown",
                unreached_element_release_on_pruned_null_branch_is_unknown as fn(),
            ),
            (
                "unreached_element_null_test_on_pruned_null_branch_is_unknown",
                unreached_element_null_test_on_pruned_null_branch_is_unknown as fn(),
            ),
            (
                "unreached_element_store_after_return_is_unknown",
                unreached_element_store_after_return_is_unknown as fn(),
            ),
            (
                "unreached_element_release_after_return_is_unknown",
                unreached_element_release_after_return_is_unknown as fn(),
            ),
            (
                "unreached_element_null_test_after_return_is_unknown",
                unreached_element_null_test_after_return_is_unknown as fn(),
            ),
            (
                "reachable_resolved_collection_body_certifies_safe",
                reachable_resolved_collection_body_certifies_safe as fn(),
            ),
            (
                "reachable_unresolved_element_store_applies_fallback",
                reachable_unresolved_element_store_applies_fallback as fn(),
            ),
            (
                "reachable_unresolved_element_release_applies_fallback",
                reachable_unresolved_element_release_applies_fallback as fn(),
            ),
            (
                "reachable_unresolved_element_null_test_applies_fallback",
                reachable_unresolved_element_null_test_applies_fallback as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/collection_unreached_element_node.verdicts.lock"
    ));
}
