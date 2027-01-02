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

//! Card **W47-ALIAS-FLOW-RESIDUALS** — LLP64-safe conformance suite verifying
//! that missing or unproved alias-flow facts fail closed as `Unknown` (retaining
//! `UnknownAlias` and never promoting to `Safe`), while proved exact alias flow
//! certifies `Safe` with a recheckable safety certificate.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_free_nonnull(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_free_nullable(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_use_borrowed(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn h_free(h: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(h, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn h_read(h: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(h);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` matches Clang's target model on
// both LP64 Linux and LLP64 Windows MSVC; no plain `long` at contract
// positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct item_s { int value; void *ptr; };\n\
struct handle_s { int fd; };\n\
void *x_alloc(my_size_t n);\n\
void x_free_nonnull(void *p);\n\
void x_free_nullable(void *p);\n\
void x_use_borrowed(void *p);\n\
void *x_uncontracted(void);\n\
void x_out_write(void **out);\n\
void x_opaque_side_effect(void *p);\n\
void h_free(struct handle_s *h);\n\
int h_read(struct handle_s *h);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_alias_flow_residuals.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent w47_alias_flow_residuals test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> (&'static str, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let diagnostics = summary
        .and_then(|summary| summary.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.kind.clone())
                .collect()
        })
        .unwrap_or_default();
    (status, diagnostics)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(body);
    assert_eq!(
        status, "Safe",
        "{label}: expected Safe, got {status} with diagnostics {diagnostics:?}\n{body}"
    );
}

fn expect_unknown(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(body);
    assert_eq!(
        status, "Unknown",
        "{label}: expected Unknown, got {status} with diagnostics {diagnostics:?}\n{body}"
    );
}

fn expect_unknown_with_unknown_alias(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diagnostics) = analyze(body);
    assert_eq!(
        status, "Unknown",
        "{label}: expected Unknown, got {status} with diagnostics {diagnostics:?}\n{body}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "{label}: expected at least one UnknownAlias diagnostic, got {diagnostics:?}\n{body}"
    );
}

#[test]
fn positive_exact_alias_flow_certifies_safe() {
    expect_safe(
        "exact alias copy released through alias after null guard",
        "int w(void) {\n\
             void *p = x_alloc(16);\n\
             if (!p) { return -1; }\n\
             void *alias = p;\n\
             x_use_borrowed(alias);\n\
             x_free_nonnull(alias);\n\
             return 0;\n\
         }",
    );
    expect_safe(
        "exact alias copy borrowed and released through original name",
        "int w(void) {\n\
             void *p = x_alloc(32);\n\
             if (!p) { return -1; }\n\
             void *q = p;\n\
             x_use_borrowed(q);\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
    expect_safe(
        "two distinct live allocations released through exact aliases",
        "int w(void) {\n\
             void *p = x_alloc(16);\n\
             if (!p) { return -1; }\n\
             void *q = x_alloc(16);\n\
             if (!q) { x_free_nonnull(p); return -1; }\n\
             void *p_alias = p;\n\
             void *q_alias = q;\n\
             x_free_nonnull(p_alias);\n\
             x_free_nonnull(q_alias);\n\
             return 0;\n\
         }",
    );
    expect_safe(
        "nullable allocation released through nullable contract",
        "int w(void) {\n\
             void *p = x_alloc(16);\n\
             x_free_nullable(p);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_missing_projection_fact_fails_closed() {
    expect_unknown_with_unknown_alias(
        "releasing an untracked pointer loaded from a formal lacks a projection binding",
        "int w(void **pp) {\n\
             void *p = *pp;\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_ambiguous_multi_target_join_fails_closed() {
    expect_unknown_with_unknown_alias(
        "releasing a pointer joined across two distinct acquisitions stays UnknownAlias",
        "int w(int flag) {\n\
             void *a = x_alloc(16);\n\
             if (!a) { return -1; }\n\
             void *b = x_alloc(16);\n\
             if (!b) { x_free_nonnull(a); return -1; }\n\
             void *chosen = a;\n\
             if (flag) {\n\
                 chosen = b;\n\
             }\n\
             x_free_nonnull(chosen);\n\
             x_free_nonnull(a);\n\
             x_free_nonnull(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_unguarded_nullable_at_nonnull_contract_fails_closed() {
    expect_unknown_with_unknown_alias(
        "nullable allocation passed to nonnull release without null guard",
        "int w(void) {\n\
             void *p = x_alloc(16);\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_uncontracted_result_and_address_taken_fail_closed() {
    expect_unknown(
        "uncontracted callee result released without flow fact",
        "int w(void) {\n\
             void *p = x_uncontracted();\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "address-taken pointer written through out-parameter call",
        "int w(void) {\n\
             void *p = 0;\n\
             x_out_write(&p);\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_poisoned_by_refusal_and_borrowed_member_fail_closed() {
    expect_unknown(
        "uncontracted side-effecting call between null check and release",
        "int w(void) {\n\
             void *p = x_alloc(16);\n\
             if (!p) { return -1; }\n\
             x_opaque_side_effect(p);\n\
             x_free_nonnull(p);\n\
             return 0;\n\
         }",
    );
    expect_unknown(
        "borrowed access-path member pointer released without custody binding",
        "int w(struct item_s *item) {\n\
             x_free_nonnull(item->ptr);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn negative_may_alias_peer_release_without_guard_fails_closed() {
    expect_unknown_with_unknown_alias(
        "releasing peer handle without distinctness guard before reading sibling handle",
        "int w(struct handle_s *a, struct handle_s *b) {\n\
             h_free(a);\n\
             return h_read(b);\n\
         }",
    );
}
