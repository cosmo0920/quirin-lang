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

//! Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP** (gateway rule 41 amended):
//! sound derived-pointer cursor stepping on non-owned `T **` slots (`(*pp)++`,
//! `++(*pp)`, `(*pp)--`, `--(*pp)`, `*pp += n`, `*pp -= n`) in statement and
//! `for`-clause positions.
//!
//! Positive cases cover non-owned cursor formals (`const unsigned char **`,
//! `const char **`, `int **`, `struct x_rec **`, typedefs, comma clauses, and
//! scalar reads through `*pp`). Negative cases pin fail-closed refusal for
//! owned/freed slots, caller summary suppression when passing `&owned`,
//! reassignments, aliases, address-taken formals, `volatile`/`_Atomic`,
//! `T ***`, stepping `pp` itself, local `T **` variables, non-discarded steps,
//! and side-effecting offsets.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
typedef const unsigned char *x_cursor; \
char *x_fresh(x_size n); void x_free(void *p); \
struct x_rec { int count; unsigned int flags; struct x_rec *next; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_to_pointer_cursor_step.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent pointer-to-pointer cursor step test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn status_and_diagnostics(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diags) = status_and_diagnostics(body);
    assert_eq!(
        (status, diags),
        ("Safe", Vec::<String>::new()),
        "expected Safe for {label}\n{body}"
    );
}

fn assert_not_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, diags) = status_and_diagnostics(body);
    assert_ne!(
        status, "Safe",
        "expected non-Safe (fail-closed) for {label}, got Safe (diags: {diags:?})\n{body}"
    );
}

#[test]
fn cursor_steps_in_statements_are_safe() {
    assert_safe(
        "const unsigned char ** post-increment and pre-increment",
        "int w(const unsigned char **pp) { (*pp)++; ++(*pp); return 0; }",
    );
    assert_safe(
        "const unsigned char ** post-decrement and pre-decrement",
        "int w(const unsigned char **pp) { (*pp)--; --(*pp); return 0; }",
    );
    assert_safe(
        "const char ** parser cursor in a loop",
        "int w(const char **input, int n) { int i = 0; while (i < n) { ++(*input); i++; } return i; }",
    );
    assert_safe(
        "unsigned char ** compound step += and -=",
        "int w(unsigned char **pp, int n) { *pp += n; (*pp) -= 1; return 0; }",
    );
    assert_safe(
        "typedef cursor pointer-to-pointer",
        "int w(x_cursor *pp) { (*pp)++; return 0; }",
    );
    assert_safe(
        "const outer pointer-to-pointer",
        "int w(const char **const pp) { (*pp)++; return 0; }",
    );
    assert_safe(
        "struct cursor step",
        "int w(struct x_rec **pp) { (*pp)++; return 0; }",
    );
    assert_safe(
        "const unsigned char ** compound step += constant",
        "int w(const unsigned char **pp) { *pp += 2; (*pp)++; return 0; }",
    );
}

#[test]
fn cursor_steps_in_for_clauses_are_safe() {
    assert_safe(
        "for-increment (*pp)++",
        "int w(const unsigned char **pp, int k) { for (; k < 3; (*pp)++) { k = 4; } return k; }",
    );
    assert_safe(
        "for-increment ++(*input)",
        "int w(const char **input, int k) { for (; k < 3; ++(*input)) { k = 4; } return k; }",
    );
    assert_safe(
        "for-increment (*pp)-- and --(*pp)",
        "int w(const unsigned char **pp, int k) { for (; k < 3; (*pp)--) { k = 4; } for (; k < 5; --(*pp)) { k = 6; } return k; }",
    );
    assert_safe(
        "for-increment *pp += n",
        "int w(const unsigned char **pp, int k, int n) { for (; k < 3; *pp += n) { k = 4; } return k; }",
    );
    assert_safe(
        "for-init (*pp)++",
        "int w(const unsigned char **pp, int k) { for ((*pp)++; k < 3; k++) { } return k; }",
    );
    assert_safe(
        "for comma with scalar step and cursor step",
        "int w(const unsigned char **pp, int k) { for (; k < 3; k++, (*pp)++) { k = 4; } return k; }",
    );
    assert_safe(
        "for comma with scalar pointee step and cursor step",
        "int w(const unsigned char **pp, int *n, int k) { for (; k < 3; (*pp)++, (*n)++) { k = 4; } return k; }",
    );
}

#[test]
fn owned_or_released_pointer_slot_stays_refused() {
    assert_not_safe(
        "step then free *pp (UB: freeing interior pointer)",
        "int w(char **pp) { (*pp)++; x_free(*pp); return 0; }",
    );
    assert_not_safe(
        "free *pp then step",
        "int w(char **pp) { x_free(*pp); (*pp)++; return 0; }",
    );
    assert_not_safe(
        "acquire into *pp then step",
        "int w(char **pp) { *pp = x_fresh(8); (*pp)++; return 0; }",
    );
    assert_not_safe(
        "free pp itself then step *pp",
        "int w(char **pp) { x_free(pp); (*pp)++; return 0; }",
    );
    assert_not_safe(
        "caller passing &owned_ptr to cursor-stepping helper must not get Borrowed summary",
        "void step_cursor(char **pp) { (*pp)++; }\n\
         int w(void) { char *p = x_fresh(8); step_cursor(&p); x_free(p); return 0; }",
    );
}

#[test]
fn volatile_atomic_aliased_and_other_unsafe_shapes_stay_refused() {
    assert_not_safe(
        "volatile element type",
        "int w(volatile char **pp) { (*pp)++; return 0; }",
    );
    assert_not_safe(
        "volatile cursor pointer",
        "int w(char *volatile *pp) { (*pp)++; return 0; }",
    );
    assert_not_safe(
        "volatile outer pointer",
        "int w(char **volatile pp) { (*pp)++; return 0; }",
    );
    assert_not_safe(
        "_Atomic cursor pointer",
        "int w(_Atomic(char *) *pp) { (*pp)++; return 0; }",
    );
    assert_not_safe(
        "triple pointer T ***",
        "int w(int ***ppp) { (*ppp)++; return 0; }",
    );
    assert_not_safe(
        "aliased pp",
        "int w(const char **pp) { const char **q = pp; (*pp)++; return q != 0; }",
    );
    assert_not_safe(
        "aliased *pp",
        "int w(const char **pp) { const char *q = *pp; (*pp)++; return q != 0; }",
    );
    assert_not_safe(
        "address-taken &pp",
        "int w(const char **pp) { const char ***r = &pp; (*pp)++; return r != 0; }",
    );
    assert_not_safe(
        "reassigned *pp = other",
        "int w(const char **pp, const char *other) { *pp = other; (*pp)++; return 0; }",
    );
    assert_not_safe(
        "stepping pp itself",
        "int w(const char **pp) { pp++; return 0; }",
    );
    assert_not_safe(
        "stepping *pp++ (precedence steps pp)",
        "int w(const char **pp) { *pp++; return 0; }",
    );
    assert_not_safe(
        "non-discarded return (*pp)++",
        "const char *w(const char **pp) { return (*pp)++; }",
    );
    assert_not_safe(
        "side-effecting offset *pp += (k++)",
        "int w(const char **pp, int k) { *pp += (k++); return k; }",
    );
    assert_not_safe(
        "local T ** variable (not a formal)",
        "int w(const char *p) { const char **pp = &p; (*pp)++; return 0; }",
    );
}

#[test]
fn unrelated_resource_defects_still_detected_alongside_cursor_step() {
    if !clang_available() {
        return;
    }
    let (status, diags) = status_and_diagnostics(
        "int w(const unsigned char **pp) { char *buf = x_fresh(8); (*pp)++; return buf != 0; }",
    );
    assert_eq!(status, "Unsafe");
    assert!(
        diags.iter().any(|d| d == "Leak"),
        "expected Leak diagnostic, got {diags:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/pointer_to_pointer_cursor_step.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "pointer_to_pointer_cursor_step",
        "w",
        "pointer_to_pointer_cursor_step",
        &verdict_lock::canonical_contracts_sha256(&[(
            "pointer_to_pointer_cursor_step.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "cursor_steps_in_statements_are_safe",
                cursor_steps_in_statements_are_safe as fn(),
            ),
            (
                "cursor_steps_in_for_clauses_are_safe",
                cursor_steps_in_for_clauses_are_safe as fn(),
            ),
            (
                "owned_or_released_pointer_slot_stays_refused",
                owned_or_released_pointer_slot_stays_refused as fn(),
            ),
            (
                "volatile_atomic_aliased_and_other_unsafe_shapes_stay_refused",
                volatile_atomic_aliased_and_other_unsafe_shapes_stay_refused as fn(),
            ),
            (
                "unrelated_resource_defects_still_detected_alongside_cursor_step",
                unrelated_resource_defects_still_detected_alongside_cursor_step as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/pointer_to_pointer_cursor_step.verdicts.lock"
    ));
}
