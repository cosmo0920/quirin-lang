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

//! Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP** (gateway rule 41
//! amended): sound derived-pointer cursor stepping for `*pp` over a non-owned
//! `T **` cursor slot formal (`(*pp)++`, `++(*pp)`, `*pp += n`, etc.), in
//! both statement and `for`-clause positions.
//!
//! Positive controls prove `Safe` when `pp` is a non-owned `T **` formal whose
//! pointee is only stepped/read. Negative fail-closed controls prove `Unknown`
//! or `Unsafe` for releasing `*pp` or `pp`, reassigning `*pp = other`,
//! aliasing `*pp` or `pp`, stepping an owned/out-slot handle, stepping a local
//! `T **` pointing to an owned local, `void **` / `T ***` / `volatile`,
//! non-discarded steps, and unrelated leaks/double-frees/use-after-releases.
//!
//! All synthetic C types use Windows-LLP64-safe spellings (`__SIZE_TYPE__`,
//! `int`, `unsigned int`, `char`, `unsigned char`).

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
           ensures normal resource_return_none(); };\n\
extern fn w_releasing(pp: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(pp, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn w_out(pp: ptr<mut, ptr<mut, u8>>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_out(pp, nonnull);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` for `usize`, no plain `long` at contract positions.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
char *x_fresh(x_size n); void x_free(void *p); \
struct x_rec { int count; unsigned int flags; struct x_rec *next; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_to_pointer_cursor_step.qv".to_owned(),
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

fn outcome_entry(entry: &str, body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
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
    let summary: &LegacyProgramSummary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    };
    let mut keys = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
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
    (status, keys)
}

fn expect_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome_entry("w", body);
    assert_eq!(
        (status, keys.as_slice()),
        ("Safe", &[] as &[String]),
        "{label}\n{body}"
    );
}

fn expect_status(label: &str, entry: &str, body: &str, expected: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome_entry(entry, body);
    assert_eq!(status, expected, "{label} (diagnostics: {keys:?})\n{body}");
}

fn expect_unsafe_with(label: &str, body: &str, required_diag: &str) {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome_entry("w", body);
    assert_eq!(status, "Unsafe", "{label} (diagnostics: {keys:?})\n{body}");
    assert!(
        keys.iter().any(|k| k == required_diag),
        "{label}: expected diagnostic `{required_diag}`, got {keys:?}\n{body}"
    );
}

// ---------------------------------------------------------------------------
// Positive Safe controls
// ---------------------------------------------------------------------------

#[test]
fn cursor_step_statements_are_safe() {
    expect_safe(
        "`(*pp)++` statement over `const char **`",
        "int w(const char **pp) { (*pp)++; return 0; }",
    );
    expect_safe(
        "`++(*pp)` statement over `const char **`",
        "int w(const char **pp) { ++(*pp); return 0; }",
    );
    expect_safe(
        "`++*pp` statement over `unsigned char **`",
        "int w(unsigned char **pp) { ++*pp; return 0; }",
    );
    expect_safe(
        "`(*pp)--` and `--(*pp)` statements over `int **`",
        "int w(int **pp) { (*pp)--; --(*pp); return 0; }",
    );
    expect_safe(
        "`*pp += n` statement over `const char **`",
        "int w(const char **pp, int n) { *pp += n; return 0; }",
    );
    expect_safe(
        "`(*pp) += n` and `*pp -= n` statements over `int **`",
        "int w(int **pp, int n) { (*pp) += n; *pp -= n; return 0; }",
    );
    expect_safe(
        "`(*pp)++` over `struct x_rec **`",
        "int w(struct x_rec **pp) { (*pp)++; return 0; }",
    );
    expect_safe(
        "macro expanding to `(*pp)++`",
        "#define ADV(x) (*(x))++\nint w(const char **pp) { ADV(pp); return 0; }",
    );
}

#[test]
fn cursor_step_for_clauses_and_commas_are_safe() {
    expect_safe(
        "`for` increment `(*pp)++`",
        "int w(const char **pp, int k) { for (; k < 3; (*pp)++) { k = 4; } return k; }",
    );
    expect_safe(
        "`for` increment `++(*pp)`",
        "int w(const char **pp, int k) { for (; k < 3; ++(*pp)) { k = 4; } return k; }",
    );
    expect_safe(
        "`for` increment `*pp += n`",
        "int w(const char **pp, int n, int k) { for (; k < 3; *pp += n) { k = 4; } return k; }",
    );
    expect_safe(
        "`for` comma `k++, (*pp)++`",
        "int w(const char **pp, int k) { for (; k < 3; k++, (*pp)++) { } return k; }",
    );
    expect_safe(
        "`for` init `(*pp)++`",
        "int w(int **pp, int k) { for ((*pp)++; k < 3; k++) { } return k; }",
    );
}

#[test]
fn cursor_step_alongside_unrelated_owned_resource_is_safe() {
    expect_safe(
        "live local allocation freed around `(*pp)++`",
        "int w(const char **pp, int n) { char *buf = x_fresh(8); (*pp)++; *pp += n; x_free(buf); return 0; }",
    );
    expect_safe(
        "`*pp += p->count` with live record freed after",
        "int w(const char **pp) { struct x_rec *p = x_record(); *pp += p->count; x_record_free(p); return 0; }",
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed Unknown controls
// ---------------------------------------------------------------------------

#[test]
fn release_of_pointee_or_slot_stays_refused() {
    expect_status(
        "release `*pp` after `(*pp)++`",
        "w",
        "int w(char **pp) { (*pp)++; x_free(*pp); return 0; }",
        "Unknown",
    );
    expect_status(
        "release `*pp` before `(*pp)++`",
        "w",
        "int w(char **pp) { x_free(*pp); (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "release `struct x_rec *` `*pp` after `(*pp)++`",
        "w",
        "int w(struct x_rec **pp) { (*pp)++; x_record_free(*pp); return 0; }",
        "Unknown",
    );
    expect_status(
        "release `pp` itself after `(*pp)++`",
        "w",
        "int w(char **pp) { (*pp)++; x_free(pp); return 0; }",
        "Unknown",
    );
    expect_status(
        "release `*pp` in loop with `(*pp)++`",
        "w",
        "int w(char **pp, int k) { for (; k < 3; (*pp)++) { x_free(*pp); k = 4; } return k; }",
        "Unknown",
    );
}

#[test]
fn reassignment_and_aliasing_of_pointee_stay_refused() {
    expect_status(
        "reassignment `*pp = other` alongside `(*pp)++`",
        "w",
        "int w(char **pp, char *other) { *pp = other; (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "reassignment `*pp = x_fresh(8)` alongside `(*pp)++`",
        "w",
        "int w(char **pp) { *pp = x_fresh(8); (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "reassignment `*pp = other` alone",
        "w",
        "int w(char **pp, char *other) { *pp = other; return 0; }",
        "Unknown",
    );
    expect_status(
        "aliasing `char *q = *pp` alongside `(*pp)++`",
        "w",
        "int w(char **pp) { char *q = *pp; (*pp)++; x_free(q); return 0; }",
        "Unknown",
    );
    expect_status(
        "aliasing `char **qq = pp` alongside `(*pp)++`",
        "w",
        "int w(char **pp) { char **qq = pp; (*pp)++; x_free(*qq); return 0; }",
        "Unknown",
    );
    expect_status(
        "stepping `pp` itself (`pp++`) alongside `(*pp)++`",
        "w",
        "int w(char **pp) { pp++; (*pp)++; return 0; }",
        "Unknown",
    );
}

#[test]
fn owned_out_local_and_invalid_types_stay_refused() {
    expect_status(
        "contracted releasing formal `w_releasing`",
        "w_releasing",
        "void w_releasing(char **pp) { (*pp)++; }",
        "Unknown",
    );
    expect_status(
        "contracted out-slot formal `w_out`",
        "w_out",
        "void w_out(char **pp) { (*pp)++; }",
        "Unknown",
    );
    expect_status(
        "local `char **pp = &p` over owned local `p`",
        "w",
        "int w(void) { char *p = x_fresh(8); char **pp = &p; (*pp)++; x_free(p); return 0; }",
        "Unknown",
    );
    expect_status(
        "`void **` cursor step",
        "w",
        "int w(void **pp) { (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "`int ***` triple-pointer step",
        "w",
        "int w(int ***pp) { (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "`volatile int **` step",
        "w",
        "int w(volatile int **pp) { (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "`int * volatile *` step",
        "w",
        "int w(int * volatile *pp) { (*pp)++; return 0; }",
        "Unknown",
    );
    expect_status(
        "non-discarded `return (*pp)++`",
        "w",
        "int *w(int **pp) { return (*pp)++; }",
        "Unknown",
    );
    expect_status(
        "side-effecting RHS `*pp += k++`",
        "w",
        "int w(int **pp, int k) { *pp += k++; return k; }",
        "Unknown",
    );
    expect_status(
        "shadowed formal `pp`",
        "w",
        "int w(int **pp, int *q) { { int **pp = &q; (*pp)++; } return 0; }",
        "Unknown",
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed Unsafe controls (leak, double-free, use-after-release)
// ---------------------------------------------------------------------------

#[test]
fn unrelated_leak_double_free_and_uar_remain_unsafe() {
    expect_unsafe_with(
        "unrelated leak alongside `(*pp)++`",
        "int w(const char **pp) { char *buf = x_fresh(8); (*pp)++; return 0; }",
        "Leak",
    );
    expect_unsafe_with(
        "unrelated double-free alongside `(*pp)++`",
        "int w(const char **pp) { char *buf = x_fresh(8); x_free(buf); (*pp)++; x_free(buf); return 0; }",
        "DoubleRelease",
    );
    expect_unsafe_with(
        "use-after-release in offset `*pp += p->count`",
        "int w(const char **pp) { struct x_rec *p = x_record(); x_record_free(p); *pp += p->count; return 0; }",
        "UseAfterRelease",
    );
}
