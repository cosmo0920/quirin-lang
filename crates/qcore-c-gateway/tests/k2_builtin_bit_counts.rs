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

//! Card `K2-BUILTIN-BIT-COUNTS` (Batch 88, gateway rule 94; Lean companion
//! `QCore.K2BuiltinBitCounts` beside `QCore.BitCountBuiltins`,
//! `QCore.BitCountEntryPremise`, and `QCore.BitCountPaths`):
//!
//! GCC and Clang define `__builtin_clz`, `__builtin_ctz`, `__builtin_clzll`,
//! and `__builtin_ctzll` with **undefined behavior when their operand is 0**.
//! Under rule 94 (obligation-bearing user decision, option (a)), calls to
//! these builtins MUST stay fail-closed (`AnalysisStatus::Unknown`, never
//! silently admitted `Safe`) unless a rule-94 guard or discharged closed-unit
//! entry premise proves the operand nonzero:
//!
//! * **Fail-closed controls (`Unknown`, never `Safe`):**
//!   1. Unguarded `__builtin_clz`, `__builtin_ctz`, `__builtin_clzll`, and
//!      `__builtin_ctzll` stay `Unknown` and name the refused builtin.
//!   2. Zero-literal `__builtin_clz(0u)` / `__builtin_ctz(0u)` /
//!      `__builtin_clzll(0ull)` / `__builtin_ctzll(0ull)` and `NDEBUG`-erased
//!      `((void)0)` assertions (`LZ4_NbCommonBytes` `assert(val != 0)` shape)
//!      stay `Unknown`.
//!   3. Wrong-edge guards (`if (x == 0u)`), mutated operands after a guard,
//!      narrowing casts (`(unsigned int)val` on 64-bit `val`), and `x == K`
//!      (`K != 0`) guards outside rule 94 stay `Unknown`.
//!   4. Mixed bodies combining a guarded bit-count call with an unguarded
//!      bit-count call stay refused as a whole (`Unknown`).
//!   5. Closed-unit entry-premise helpers called without a caller guard stay
//!      `Unknown` naming the unmet premise, and external-linkage unguarded
//!      helpers stay `Unknown`.
//! * **Positive controls (`Safe`, certificate independently rechecks):**
//!   6. Rule-94 guarded `log2_floor`-style ternary (`n == 0u ? -1 : 31 ^
//!      __builtin_clz(n)`) and guarded 64-bit `__builtin_clzll`/`__builtin_ctzll`
//!      certify `Safe`.
//!   7. Pure C loop/bitwise bit-counting (total, defined at `x == 0u`, calling
//!      no bit-count builtin) certifies `Safe` with clean custody, while
//!      omitting `free_buf` still reports `Unsafe` (`Leak`).
//!
//! All fixtures are strictly LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` /
//! `unsigned int` / `unsigned long long` (never plain `long`/`unsigned long`
//! at contract positions), no `typedef enum`, `-> unit` and `ptr<mut, u8>` in
//! `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Strictly LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both
// LP64 Linux and LLP64 Windows; no plain `long` at contract positions.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *alloc_buf(size_t size);
void free_buf(void *p);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn alloc_buf(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn free_buf(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "k2/builtin_bit_counts_test.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("K2-BUILTIN-BIT-COUNTS test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent K2-BUILTIN-BIT-COUNTS test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str, loaded: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        loaded,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate must independently recheck");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

fn has_refusal(summary: &LegacyFunctionSummary, needle: &str) -> bool {
    summary.diagnostics.iter().any(|diagnostic| {
        matches!(
            &diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { description } if description.contains(needle)
        )
    })
}

// ---------------------------------------------------------------------------
// Fail-closed controls: __builtin_clz / __builtin_ctz / clzll / ctzll
// ---------------------------------------------------------------------------

#[test]
fn unguarded_builtin_clz_ctz_clzll_ctzll_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    for (builtin, param_ty) in [
        ("__builtin_clz", "unsigned int"),
        ("__builtin_ctz", "unsigned int"),
        ("__builtin_clzll", "unsigned long long"),
        ("__builtin_ctzll", "unsigned long long"),
    ] {
        let body = format!(
            "int subject({param_ty} x) {{\n\
                 void *p = alloc_buf(32);\n\
                 if (!p) {{ return -1; }}\n\
                 int r = {builtin}(x);\n\
                 free_buf(p);\n\
                 return r;\n\
             }}"
        );
        let summary = analyze(&body, "subject", &loaded);
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "unguarded `{builtin}` must fail closed as Unknown: {:?}",
            summary.diagnostics
        );
        assert!(
            has_refusal(&summary, builtin),
            "expected refusal mentioning `{builtin}`, got: {:?}",
            summary.diagnostics
        );
    }
}

#[test]
fn zero_literal_and_ndebug_assert_builtin_bit_counts_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    for (builtin, zero_lit) in [
        ("__builtin_clz", "0u"),
        ("__builtin_ctz", "0u"),
        ("__builtin_clzll", "0ull"),
        ("__builtin_ctzll", "0ull"),
    ] {
        let body = format!(
            "int subject(void) {{\n\
                 void *p = alloc_buf(32);\n\
                 if (!p) {{ return -1; }}\n\
                 int r = {builtin}({zero_lit});\n\
                 free_buf(p);\n\
                 return r;\n\
             }}"
        );
        let summary = analyze(&body, "subject", &loaded);
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "`{builtin}({zero_lit})` must stay Unknown: {:?}",
            summary.diagnostics
        );
        assert!(
            has_refusal(&summary, builtin),
            "expected refusal mentioning `{builtin}`, got: {:?}",
            summary.diagnostics
        );
    }

    // `assert(val != 0)` under NDEBUG expands to `((void)0)`, which proves nothing.
    let ndebug_assert = r#"
int subject(unsigned long long val)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    ((void)0);
    int r = __builtin_ctzll(val);
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(ndebug_assert, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "NDEBUG ((void)0) assert must not discharge __builtin_ctzll: {:?}",
        summary.diagnostics
    );
}

#[test]
fn wrong_edge_mutated_narrowed_and_const_eq_guards_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let wrong_edge = r#"
int subject(unsigned int x)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = 0;
    if (x == 0u) {
        r = __builtin_clz(x);
    }
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(wrong_edge, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "wrong-edge guard `if (x == 0u)` must stay Unknown: {:?}",
        summary.diagnostics
    );

    let mutated = r#"
int subject(unsigned int x)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = 0;
    if (x != 0u) {
        x = x >> 1u;
        r = __builtin_clz(x);
    }
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(mutated, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "mutated operand after nonzero guard must stay Unknown: {:?}",
        summary.diagnostics
    );

    let narrowed = r#"
int subject(unsigned long long val)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = 0;
    if (val != 0ull) {
        r = __builtin_ctz((unsigned int)val);
    }
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(narrowed, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "narrowing cast `(unsigned int)val` must stay Unknown: {:?}",
        summary.diagnostics
    );

    let const_eq = r#"
int subject(unsigned int x)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = 0;
    if (x == 8u) {
        r = __builtin_clz(x);
    }
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(const_eq, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "guard `x == 8u` outside rule 94 must stay Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn mixed_guarded_and_unguarded_body_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int subject(unsigned int x, unsigned int y)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int a = x == 0u ? -1 : (31 ^ __builtin_clz(x));
    int b = __builtin_ctz(y);
    free_buf(p);
    return a + b;
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "mixed guarded + unguarded body must be refused as a whole: {:?}",
        summary.diagnostics
    );
}

#[test]
fn entry_premise_unguarded_caller_and_external_helper_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let closed_unguarded_caller = r#"
static int helper_ctz(unsigned int x)
{
    return __builtin_ctz(x);
}

int subject(unsigned int n)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = helper_ctz(n);
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(closed_unguarded_caller, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "unguarded caller of closed entry-premise helper must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        has_refusal(&summary, "bit-count-entry-nonzero:helper_ctz:0"),
        "expected unmet entry-premise refusal, got: {:?}",
        summary.diagnostics
    );

    let open_helper = r#"
int subject(unsigned int x)
{
    return __builtin_clz(x);
}
"#;
    let summary = analyze(open_helper, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "external-linkage unguarded __builtin_clz helper must stay Unknown: {:?}",
        summary.diagnostics
    );
}

// ---------------------------------------------------------------------------
// Positive controls: rule-94 guarded builtins and pure C bitwise loop
// ---------------------------------------------------------------------------

#[test]
fn guarded_log2_floor_and_64bit_nonzero_guards_certify_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let log2_floor = r#"
int subject(unsigned int n)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int r = n == 0u ? -1 : (31 ^ __builtin_clz(n));
    free_buf(p);
    return r;
}
"#;
    let summary = analyze(log2_floor, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "rule-94 guarded log2_floor ternary must certify Safe: {:?}",
        summary.diagnostics
    );

    for builtin in ["__builtin_clzll", "__builtin_ctzll"] {
        let body = format!(
            "int subject(unsigned long long x) {{\n\
                 void *p = alloc_buf(32);\n\
                 if (!p) {{ return -1; }}\n\
                 int r = 0;\n\
                 if (x != 0ull) {{\n\
                     r = {builtin}(x);\n\
                 }}\n\
                 free_buf(p);\n\
                 return r;\n\
             }}"
        );
        let summary = analyze(&body, "subject", &loaded);
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "guarded `{builtin}` must certify Safe: {:?}",
            summary.diagnostics
        );
    }
}

#[test]
fn pure_c_bitwise_positive_control_certifies_safe_and_preserves_leak_detection() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    let body = r#"
int subject_pure_safe(unsigned int n)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int bits = -1;
    unsigned int v = n;
    while (v != 0u) {
        v = v >> 1u;
        bits = bits + 1;
    }
    free_buf(p);
    return bits;
}

int subject_pure_leak(unsigned int n)
{
    void *p = alloc_buf(32);
    if (!p) {
        return -1;
    }
    int bits = -1;
    unsigned int v = n;
    while (v != 0u) {
        v = v >> 1u;
        bits = bits + 1;
    }
    return bits;
}
"#;
    let safe_summary = analyze(body, "subject_pure_safe", &loaded);
    assert_eq!(
        safe_summary.status,
        AnalysisStatus::Safe,
        "pure C bitwise loop with clean custody must certify Safe: {:?}",
        safe_summary.diagnostics
    );

    let leak_summary = analyze(body, "subject_pure_leak", &loaded);
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "pure C bitwise loop omitting free_buf must report Unsafe leak: {:?}",
        leak_summary.diagnostics
    );
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on subject_pure_leak, got: {:?}",
        leak_summary.diagnostics
    );
}
