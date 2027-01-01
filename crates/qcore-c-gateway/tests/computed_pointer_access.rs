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

//! Card **W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS**: scalar reads and
//! stores through a computed pointer offset `*(P ± E)` and stores of a
//! custody-free contracted scalar call (`*(p++) = f(x)`, `*(p + i) = f(x)`).
//!
//! Fixtures use `__SIZE_TYPE__` (never plain `long`/`unsigned long` at contract
//! positions) so every declaration reads identically under LP64 and LLP64.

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
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_scalar_fn(c: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_peek(s: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, no plain `long`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); char *x_fresh(__SIZE_TYPE__ n); void x_free(void *p); \
int x_scalar_fn(int c); int x_peek(const char *s); \
int uncontracted_fn(int c); \
struct x_idx { int offset; }; \
union x_uni { int a; char b; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "computed_pointer_access.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent computed-pointer-access test: {reason}");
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

fn outcome(body: &str) -> (&'static str, Vec<String>) {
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
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    if !clang_available() {
        return;
    }
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

// -- Admitted computed-pointer scalar reads and stores ------------------------

#[test]
fn computed_pointer_store_and_read_on_live_allocation_certify() {
    expect(
        "`*(p + i) = c` on live allocation",
        "void w(__SIZE_TYPE__ i, char c) { char *p = x_fresh(16); *(p + i) = c; x_free(p); }",
        "Safe",
        &[],
    );
    expect(
        "`c = *(p + i)` on live allocation",
        "char w(__SIZE_TYPE__ i) { char *p = x_fresh(16); char c = *(p + i); x_free(p); return c; }",
        "Safe",
        &[],
    );
    expect(
        "`*(p - 1) = c` on live allocation",
        "void w(char c) { char *p = x_fresh(16); char *q = p + 4; *(q - 1) = c; x_free(p); }",
        "Safe",
        &[],
    );
    expect(
        "`*(p + i + 1) = c` and nested parens `*((p + i) + 1) = c`",
        "void w(__SIZE_TYPE__ i, char c) { char *p = x_fresh(16); *(p + i + 1) = c; *((p + i) + 1) = c; x_free(p); }",
        "Safe",
        &[],
    );
    expect(
        "commutative `*(i + p) = c` and condition read `if (*(p + i) == c)`",
        "int w(__SIZE_TYPE__ i, char c) { char *p = x_fresh(16); *(i + p) = c; \
         int r = 0; if (*(p + i) == c) { r = 1; } x_free(p); return r; }",
        "Safe",
        &[],
    );
}

#[test]
fn computed_pointer_combined_with_stepped_access_certifies() {
    expect(
        "`*(p++) = *(q + i)` and `*(p + i) = *q++`",
        "void w(char *out, const char *in_buf, __SIZE_TYPE__ i) { \
         char *p = out; const char *q = in_buf; \
         *(p++) = *(q + i); *(p + i) = *q++; }",
        "Safe",
        &[],
    );
}

#[test]
fn stepped_and_computed_store_of_custody_free_contracted_call_certifies() {
    expect(
        "`*(p++) = x_scalar_fn(x)` on a walker of a live allocation",
        "void w(int x) { char *base = x_fresh(16); char *p = base; \
         *(p++) = (char) x_scalar_fn(x); x_free(base); }",
        "Safe",
        &[],
    );
    expect(
        "`*(p++) = x_scalar_fn(x)` without cast",
        "void w(int x) { char *base = x_fresh(16); char *p = base; \
         *(p++) = x_scalar_fn(x); x_free(base); }",
        "Safe",
        &[],
    );
    expect(
        "`*(p + i) = x_scalar_fn(x)` on live allocation",
        "void w(__SIZE_TYPE__ i, int x) { char *p = x_fresh(16); \
         *(p + i) = x_scalar_fn(x); x_free(p); }",
        "Safe",
        &[],
    );
    expect(
        "`*(p++) = x_peek(q)` preserves borrowed argument check on `q`",
        "void w(void) { char *base = x_fresh(16); char *q = x_fresh(8); char *p = base; \
         *(p++) = x_peek(q); x_free(q); x_free(base); }",
        "Safe",
        &[],
    );
}

#[test]
fn offset_expression_read_obligations_are_enforced() {
    expect(
        "`*(p + s->offset) = c` accuses use-after-release on `p`",
        "void w(struct x_idx *s, char c) { char *p = x_fresh(16); x_free(p); *(p + s->offset) = c; }",
        "Unsafe",
        &["unknown_alias:p", "use_after_release"],
    );
}

// -- Negative controls: released, unchecked-NULL, pointer store, qualifiers, uncontracted call --

#[test]
fn released_base_is_accused_unsafe() {
    expect(
        "store through released `*(p + i) = c` is Unsafe",
        "void w(__SIZE_TYPE__ i, char c) { char *p = x_fresh(16); x_free(p); *(p + i) = c; }",
        "Unsafe",
        &["unknown_alias:p", "use_after_release"],
    );
    expect(
        "read through released `c = *(p + i)` is Unsafe",
        "char w(__SIZE_TYPE__ i) { char *p = x_fresh(16); x_free(p); char c = *(p + i); return c; }",
        "Unsafe",
        &["unknown_alias:p", "use_after_release"],
    );
    expect(
        "store through released `*(p - 1) = c` is Unsafe",
        "void w(char c) { char *p = x_fresh(16); char *q = p + 4; x_free(p); *(q - 1) = c; }",
        "Unsafe",
        &["unknown_alias:q", "unknown_alias:q/p", "use_after_release"],
    );
    expect(
        "`*(p++) = x_peek(released)` refuses released call argument",
        "void w(void) { char *base = x_fresh(16); char *q = x_fresh(8); char *p = base; \
         x_free(q); *(p++) = x_peek(q); x_free(base); }",
        "Unknown",
        &["unknown_alias:q"],
    );
}

#[test]
fn unchecked_null_base_is_refused_unknown() {
    expect(
        "store through unchecked-NULL `*(p + i) = c` is Unknown",
        "void w(__SIZE_TYPE__ i, char c) { char *p = x_alloc(16); *(p + i) = c; x_free(p); }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "read through unchecked-NULL `c = *(p + i)` is Unknown",
        "char w(__SIZE_TYPE__ i) { char *p = x_alloc(16); char c = *(p + i); x_free(p); return c; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "store through unchecked-NULL `*(p + i) = x_scalar_fn(x)` is Unknown",
        "void w(__SIZE_TYPE__ i, int x) { char *p = x_alloc(16); *(p + i) = x_scalar_fn(x); x_free(p); }",
        "Unknown",
        &["unknown_alias:p"],
    );
}

#[test]
fn pointer_valued_computed_store_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, _) = outcome("void w(char **pp, __SIZE_TYPE__ i, char *ptr) { *(pp + i) = ptr; }");
    assert_eq!(
        status, "Unknown",
        "pointer-valued store *(pp + i) = ptr must be refused"
    );
}

#[test]
fn volatile_and_atomic_pointees_are_refused() {
    if !clang_available() {
        return;
    }
    let (vol_status, _) =
        outcome("void w(volatile char *vp, __SIZE_TYPE__ i, char c) { *(vp + i) = c; }");
    assert_eq!(
        vol_status, "Unknown",
        "volatile pointee *(vp + i) = c must be refused"
    );

    let (atomic_status, _) =
        outcome("void w(_Atomic int *ap, __SIZE_TYPE__ i, int v) { *(ap + i) = v; }");
    assert_eq!(
        atomic_status, "Unknown",
        "_Atomic pointee *(ap + i) = v must be refused"
    );
}

#[test]
fn union_pointee_is_refused() {
    if !clang_available() {
        return;
    }
    let (status, _) =
        outcome("void w(union x_uni *up, __SIZE_TYPE__ i, union x_uni v) { *(up + i) = v; }");
    assert_eq!(
        status, "Unknown",
        "union pointee *(up + i) = v must be refused"
    );
}

#[test]
fn uncontracted_and_unsequenced_call_rhs_are_refused() {
    if !clang_available() {
        return;
    }
    let (unc_step, _) = outcome(
        "void w(int x) { char *base = x_fresh(16); char *p = base; \
         *(p++) = uncontracted_fn(x); x_free(base); }",
    );
    assert_eq!(
        unc_step, "Unknown",
        "uncontracted call in *(p++) = f(x) must be refused"
    );

    let (unc_offset, _) = outcome(
        "void w(__SIZE_TYPE__ i, int x) { char *p = x_fresh(16); \
         *(p + i) = uncontracted_fn(x); x_free(p); }",
    );
    assert_eq!(
        unc_offset, "Unknown",
        "uncontracted call in *(p + i) = f(x) must be refused"
    );

    let (unseq, _) = outcome(
        "void w(void) { char *base = x_fresh(16); char *p = base; \
         *(p++) = x_peek(p); x_free(base); }",
    );
    assert_eq!(
        unseq, "Unknown",
        "unsequenced *(p++) = x_peek(p) must be refused"
    );
}

/// Every case above, replayed and pinned by
/// `locks/computed_pointer_access.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "computed_pointer_access",
        "w",
        "computed_pointer_access",
        &verdict_lock::canonical_contracts_sha256(&[("computed_pointer_access.qcore", CONTRACTS)]),
        &[
            (
                "computed_pointer_store_and_read_on_live_allocation_certify",
                computed_pointer_store_and_read_on_live_allocation_certify as fn(),
            ),
            (
                "computed_pointer_combined_with_stepped_access_certifies",
                computed_pointer_combined_with_stepped_access_certifies as fn(),
            ),
            (
                "stepped_and_computed_store_of_custody_free_contracted_call_certifies",
                stepped_and_computed_store_of_custody_free_contracted_call_certifies as fn(),
            ),
            (
                "offset_expression_read_obligations_are_enforced",
                offset_expression_read_obligations_are_enforced as fn(),
            ),
            (
                "released_base_is_accused_unsafe",
                released_base_is_accused_unsafe as fn(),
            ),
            (
                "unchecked_null_base_is_refused_unknown",
                unchecked_null_base_is_refused_unknown as fn(),
            ),
            (
                "pointer_valued_computed_store_is_refused",
                pointer_valued_computed_store_is_refused as fn(),
            ),
            (
                "volatile_and_atomic_pointees_are_refused",
                volatile_and_atomic_pointees_are_refused as fn(),
            ),
            ("union_pointee_is_refused", union_pointee_is_refused as fn()),
            (
                "uncontracted_and_unsequenced_call_rhs_are_refused",
                uncontracted_and_unsequenced_call_rhs_are_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/computed_pointer_access.verdicts.lock"));
}
