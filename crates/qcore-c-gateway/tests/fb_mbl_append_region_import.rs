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

//! Card `FB-MBL-APPEND-REGION-IMPORT` (Batch 88):
//! verifies fail-closed enforcement for route T's region import, path/node
//! budgets, expression-form lifts, and out-parameter reads modeled on Fluent
//! Bit's `input_chunk_append_raw`:
//!
//! * **Bounded append positive control (`Safe`):** a bounded append routine
//!   that acquires a chunk buffer, invokes a contracted bounded append helper,
//!   and releases the chunk through `resource_released(p, nonnull)` certifies
//!   `Safe` (and its safety certificate independently rechecks).
//! * **Custody leak detection preserved (`Unsafe`):** omitting the release on
//!   the same bounded append routine is reported `Unsafe` (`Leak`).
//! * **Unmodeled / uncontracted out-parameter append callee (`Unknown`):**
//!   calling an uncontracted out-parameter writer (mirroring
//!   `cio_chunk_get_content` with `&c_data` / `&c_size`) fails closed to
//!   `Unknown`, never `Safe`.
//! * **Route T region import positive vs. negative controls:**
//!   * `PathBudget::new` rejects out-of-range budgets (`< 64` or `> 1024`).
//!   * A bounded append body using `LEDGER_REGION_ADMISSION` forms (`>=`,
//!     floating/character literals, `IntegralToFloating`) and a proved
//!     single-definition out-parameter writer imports cleanly via
//!     `import_ledger_regions`.
//!   * Reading an uninitialized address-taken out-parameter after an opaque
//!     callee (mirroring verbatim `c_data` / `c_size`) fails closed to
//!     `RegionResult::Unknown`, never returning a `Summary`.
//!   * Exceeding the region cut node budget (`PathBudget::new(64)`) fails
//!     closed to `RegionResult::Unknown` (`region node limit exceeded`), never
//!     truncating or returning a `Summary`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::ledger_transition::import_ledger_regions;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::typed_source::SourceImportProfile;
use qcore_c_gateway::typed_source::budget::{MAX_CONSUMER_PATHS, PathBudget};
use qcore_c_gateway::typed_source::region::RegionResult;
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *alloc_chunk(size_t size);
void release_chunk(void *p);
int append_raw_bounded(void *chunk, int flags, size_t bytes);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn alloc_chunk(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn release_chunk(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn append_raw_bounded(chunk: ptr<mut, u8>, flags: i32, bytes: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(chunk);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fluent_bit/mbl_append_region_import_test.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent FB-MBL-APPEND-REGION-IMPORT test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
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

#[test]
fn path_budget_rejects_out_of_range_values_and_admits_bounds() {
    assert!(PathBudget::new(0).is_err());
    assert!(PathBudget::new(63).is_err());
    assert_eq!(PathBudget::new(64).expect("default 64 admitted").paths(), 64);
    assert_eq!(
        PathBudget::new(MAX_CONSUMER_PATHS)
            .expect("ceiling 1024 admitted")
            .paths(),
        1024
    );
    assert!(PathBudget::new(MAX_CONSUMER_PATHS + 1).is_err());
}

#[test]
fn bounded_append_certifies_safe_and_preserves_leak_detection() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int append_positive_safe(int flags, size_t nbytes)
{
    void *chunk = alloc_chunk(nbytes);
    if (!chunk) {
        return -1;
    }
    int rc = append_raw_bounded(chunk, flags, nbytes);
    release_chunk(chunk);
    return rc;
}

int append_leak_unsafe(int flags, size_t nbytes)
{
    void *chunk = alloc_chunk(nbytes);
    if (!chunk) {
        return -1;
    }
    int rc = append_raw_bounded(chunk, flags, nbytes);
    return rc;
}
"#;
    let safe_summary = analyze(body, "append_positive_safe", &loaded);
    assert_eq!(
        safe_summary.status,
        AnalysisStatus::Safe,
        "bounded contracted append with release_chunk must certify Safe: {:?}",
        safe_summary.diagnostics
    );

    let leak_summary = analyze(body, "append_leak_unsafe", &loaded);
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "bounded append leaking chunk must report Unsafe: {:?}",
        leak_summary.diagnostics
    );
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on append_leak_unsafe, got: {:?}",
        leak_summary.diagnostics
    );
}

#[test]
fn unmodeled_out_parameter_callee_in_append_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    // Mirrors `input_chunk_append_raw` calling an uncontracted out-parameter
    // writer (`cio_chunk_get_content`-like) with `&c_size` and ignoring status.
    let body = r#"
int uncontracted_chunk_get_content(void *chunk, size_t *out_size);

int append_unmodeled_out_param(int flags, size_t nbytes)
{
    void *chunk = alloc_chunk(nbytes);
    if (!chunk) {
        return -1;
    }
    size_t c_size = 0;
    uncontracted_chunk_get_content(chunk, &c_size);
    int rc = append_raw_bounded(chunk, flags, c_size);
    release_chunk(chunk);
    return rc;
}
"#;
    let summary = analyze(body, "append_unmodeled_out_param", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "unmodeled out-parameter append callee must fail closed to Unknown, never Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn region_import_admits_proved_out_writer_and_refuses_indeterminate_out_param() {
    if !clang_available() {
        return;
    }
    // Pure `int` / `double` signatures: identical on LP64 Linux and LLP64 Windows.
    let source = r#"
void proved_fill_size(int *out)
{
    *out = 16;
}

int opaque_get_content(int *out);
void record_metric(double val, int ch);

int append_region_proved_out(int real_size)
{
    int filtered_size;
    proved_fill_size(&filtered_size);
    if (real_size >= 0) {
        record_metric((double) real_size * 0.01, '\n');
    }
    return filtered_size;
}

int append_region_indeterminate_out(int real_size)
{
    int c_size;
    opaque_get_content(&c_size);
    if (real_size >= 0) {
        return c_size;
    }
    return 0;
}
"#;
    const SIG_TYPES: [&str; 1] = ["int"];
    const SIGNATURES: [(&str, &str, &[&str]); 2] = [
        ("append_region_proved_out", "int", &SIG_TYPES),
        ("append_region_indeterminate_out", "int", &SIG_TYPES),
    ];
    const CALLS: &[&str] = &["proved_fill_size", "opaque_get_content", "record_metric"];
    let profile = SourceImportProfile {
        records: &[],
        sizeof_types: &[],
        signature_constraints: &SIGNATURES,
        restricted_calls: CALLS,
    };
    let unit = C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let results = import_ledger_regions(
        &unit,
        "fb-mbl-append-region-import-test",
        &["append_region_proved_out", "append_region_indeterminate_out"],
        &profile,
        &[],
        PathBudget::new(64).expect("64 is valid"),
    )
    .expect("region import invocation succeeds");
    assert_eq!(results.len(), 2);

    match &results[0] {
        RegionResult::Summary(summary) => {
            assert_eq!(summary.function(), "append_region_proved_out");
            assert!(
                summary.path_count() >= 2,
                "expected at least 2 paths, got {}",
                summary.path_count()
            );
            assert!(
                summary.widths().into_iter().all(|w| w <= 64),
                "cut widths must stay within budget 64: {:?}",
                summary.widths()
            );
        }
        RegionResult::Unknown { function, reason } => {
            panic!("proved out-parameter append `{function}` unexpectedly refused: {reason}");
        }
    }

    match &results[1] {
        RegionResult::Unknown { function, reason } => {
            assert_eq!(function, "append_region_indeterminate_out");
            assert!(
                reason.contains("uninitialized") || reason.contains("local read"),
                "expected indeterminate out-parameter refusal, got: {reason}"
            );
        }
        RegionResult::Summary(summary) => {
            panic!(
                "indeterminate out-parameter append `{}` must fail closed Unknown, never Summary",
                summary.function()
            );
        }
    }
}

#[test]
fn region_import_exceeding_cut_node_budget_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    // 7 independent branches each setting a distinct live local `b0..b6` that
    // is read in the return expression produce 2^7 = 128 distinct canonical
    // states at the cut before `return`, exceeding PathBudget::new(64).
    let source = r#"
int append_exceeds_node_budget(int x)
{
    int b0 = 0;
    int b1 = 0;
    int b2 = 0;
    int b3 = 0;
    int b4 = 0;
    int b5 = 0;
    int b6 = 0;
    if (x == 0) { b0 = 1; } else { b0 = 2; }
    if (x == 1) { b1 = 1; } else { b1 = 2; }
    if (x == 2) { b2 = 1; } else { b2 = 2; }
    if (x == 3) { b3 = 1; } else { b3 = 2; }
    if (x == 4) { b4 = 1; } else { b4 = 2; }
    if (x == 5) { b5 = 1; } else { b5 = 2; }
    if (x == 6) { b6 = 1; } else { b6 = 2; }
    return b0 + b1 + b2 + b3 + b4 + b5 + b6;
}
"#;
    const SIG_TYPES: [&str; 1] = ["int"];
    const SIGNATURES: [(&str, &str, &[&str]); 1] =
        [("append_exceeds_node_budget", "int", &SIG_TYPES)];
    let profile = SourceImportProfile {
        records: &[],
        sizeof_types: &[],
        signature_constraints: &SIGNATURES,
        restricted_calls: &[],
    };
    let unit = C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let results = import_ledger_regions(
        &unit,
        "fb-mbl-append-region-import-test",
        &["append_exceeds_node_budget"],
        &profile,
        &[],
        PathBudget::new(64).expect("64 is valid"),
    )
    .expect("region import invocation succeeds");
    assert_eq!(results.len(), 1);
    match &results[0] {
        RegionResult::Unknown { function, reason } => {
            assert_eq!(function, "append_exceeds_node_budget");
            assert!(
                reason.contains("region node limit exceeded")
                    || reason.contains("path limit exceeded"),
                "expected node/path budget refusal, got: {reason}"
            );
        }
        RegionResult::Summary(summary) => {
            panic!(
                "append exceeding cut node budget 64 (`{}`) must fail closed Unknown, got widths {:?}",
                summary.function(),
                summary.widths()
            );
        }
    }
}
