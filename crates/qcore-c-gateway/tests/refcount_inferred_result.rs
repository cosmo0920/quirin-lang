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

//! Card REFCOUNT-INFERRED-REFERENCE-RESULT (contract spec §C04.17, §C04.6
//! rule 7; Lean parity: `QCore.RefcountInferredResult`):
//!
//! No derived W4 summary publishes a reference-counted result
//! (`legacy_summary.rs::propose_result` rejects every non-heap `ResourceKind`,
//! and `result_matches` refuses reference sites against heap-kinded inferred
//! summaries).
//!
//! Negative fail-closed controls:
//! - A local helper `static void *wrap_keep(void *p) { return ref_keep(p); }`
//!   publishes NO summary, so callers
//!   `void subject(void *p) { void *q = wrap_keep(p); ref_drop(q); }` and
//!   `void subject(void *p) { (void)wrap_keep(p); }` both stay non-`Safe`
//!   (`Unknown`).
//! - A local helper wrapping a declared reference-returning lookup
//!   `static void *wrap_lookup(int k) { return ref_lookup(k); }` likewise
//!   publishes no summary and its callers stay non-`Safe` (`Unknown`).
//!
//! Positive controls:
//! - Direct contracted `void subject(void *p) { void *q = ref_keep(p); ref_drop(q); }`
//!   certifies `Safe` (with certificate recheck).
//! - Direct contracted `void subject(void *p) { (void)ref_keep(p); }` without
//!   a matching `ref_drop` is non-`Safe` (reports leak).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_SOURCE: &str = r#"
module contract;

extern fn ref_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ref_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn ref_lookup(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};
"#;

const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *ref_keep(void *p);
void ref_drop(void *p);
void *ref_lookup(int k);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "refcount_inferred_result.qcore".to_owned(),
        CONTRACTS_SOURCE.to_owned(),
    )]))
    .expect("refcount_inferred_result fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent REFCOUNT-INFERRED-REFERENCE-RESULT test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    kinds: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
    fn mentions(&self, key: &str) -> bool {
        self.kinds.iter().any(|kind| kind.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn analyze_row(source: &str, entry: &str) -> (Row, BTreeMap<String, Row>) {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts(),
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let mut rows: BTreeMap<String, Row> = summary
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                Row {
                    status: row.status,
                    kinds: row
                        .diagnostics
                        .iter()
                        .map(|d| match &d.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect(),
                },
            )
        })
        .collect();
    let target = rows
        .remove(entry)
        .unwrap_or_else(|| panic!("no row `{entry}` in {rows:?}"));
    (target, rows)
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: local reference-returning wrappers publish
// no W4 summary, so their callers stay non-Safe (`Unknown`).
// ---------------------------------------------------------------------------

#[test]
fn wrap_keep_caller_with_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let (subject, _others) = analyze_row(
        "\
static void *wrap_keep(void *p) { return ref_keep(p); }
void subject(void *p) { void *q = wrap_keep(p); ref_drop(q); }
",
        "subject",
    );
    assert!(
        !subject.safe() && subject.refused(),
        "caller of uncontracted wrap_keep must stay Unknown (never Safe): {subject:?}"
    );
}

#[test]
fn wrap_keep_caller_discarding_result_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let (subject, _others) = analyze_row(
        "\
static void *wrap_keep(void *p) { return ref_keep(p); }
void subject(void *p) { (void)wrap_keep(p); }
",
        "subject",
    );
    assert!(
        !subject.safe() && subject.refused(),
        "caller discarding wrap_keep result must stay Unknown (never Safe): {subject:?}"
    );
}

#[test]
fn wrap_lookup_caller_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let (subject, _others) = analyze_row(
        "\
static void *wrap_lookup(int k) { return ref_lookup(k); }
void subject(int k) { void *q = wrap_lookup(k); if (q) ref_drop(q); }
",
        "subject",
    );
    assert!(
        !subject.safe() && subject.refused(),
        "caller of uncontracted wrap_lookup must stay Unknown (never Safe): {subject:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: direct contracted ref_keep + ref_drop certifies Safe,
// and direct ref_keep without ref_drop reports a leak (non-Safe).
// ---------------------------------------------------------------------------

#[test]
fn direct_ref_keep_and_ref_drop_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (subject, _others) = analyze_row(
        "void subject(void *p) { void *q = ref_keep(p); ref_drop(q); }",
        "subject",
    );
    assert!(
        subject.safe(),
        "direct contracted ref_keep + ref_drop must certify Safe: {subject:?}"
    );
}

#[test]
fn direct_ref_keep_without_drop_is_not_safe() {
    if !clang_available() {
        return;
    }
    let (subject, _others) = analyze_row("void subject(void *p) { (void)ref_keep(p); }", "subject");
    assert!(
        !subject.safe() && subject.mentions("Leak"),
        "direct ref_keep without ref_drop must report Leak and never certify Safe: {subject:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/refcount_inferred_result.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_inferred_result",
        "per-case",
        "refcount_inferred_result",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_inferred_result.qcore",
            CONTRACTS_SOURCE,
        )]),
        &[
            (
                "wrap_keep_caller_with_drop_stays_non_safe",
                wrap_keep_caller_with_drop_stays_non_safe as fn(),
            ),
            (
                "wrap_keep_caller_discarding_result_stays_non_safe",
                wrap_keep_caller_discarding_result_stays_non_safe as fn(),
            ),
            (
                "wrap_lookup_caller_stays_non_safe",
                wrap_lookup_caller_stays_non_safe as fn(),
            ),
            (
                "direct_ref_keep_and_ref_drop_certifies_safe",
                direct_ref_keep_and_ref_drop_certifies_safe as fn(),
            ),
            (
                "direct_ref_keep_without_drop_is_not_safe",
                direct_ref_keep_without_drop_is_not_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/refcount_inferred_result.verdicts.lock"));
}
