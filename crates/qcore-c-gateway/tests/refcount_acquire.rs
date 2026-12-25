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

//! Card U4-Wire (§C04.17.2): end-to-end integration tests for
//! `resource_reference_acquired(p)` mirroring `QCore.IntrusiveRefcountAcquire`.
//!
//! Covers:
//! - valid acquire + matching drops (`Safe`), including multiple acquires,
//!   alias-returning acquire, and return handoff;
//! - missing drop after acquire (`Unsafe` `Leak`);
//! - acquire on a released acquired handle (`Unsafe` `UseAfterRelease`);
//! - acquire on unproved / unknown / NULL / heap targets (`Unknown` fail-closed);
//! - double-drop (`Unsafe` `DoubleRelease`);
//! - contract loader validation and withholding controls;
//! - control cases ensuring `resource_reference_kept(p)` and rule 13c body
//!   validation behave as specified.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::reference_count::{ReferenceClause, ReferenceOperation};

const CONTRACTS_QV: &str = r#"
module contract;

extern fn ra_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn ra_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn ra_lookup(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn ra_acquire(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_acquired(p);
    ensures normal resource_return_none();
};

extern fn ra_acquire_alias(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_acquired(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ra_acquire_fwd(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_acquired(p);
    ensures normal resource_return_none();
};

extern fn ra_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ra_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn ra_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;

const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *ra_alloc(size_t n);
void ra_free(void *p);
void *ra_lookup(int k);
void ra_acquire(void *p);
void *ra_acquire_alias(void *p);
void ra_acquire_fwd(void *p);
void *ra_keep(void *p);
void ra_drop(void *p);
void ra_use(void *p);
void ra_unknown_op(void *p);
struct ra_obj { int refcnt; };
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "refcount_acquire.qcore".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("refcount_acquire fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent refcount_acquire test: {reason}");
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
    fn unsafe_verdict(&self) -> bool {
        self.status == AnalysisStatus::Unsafe
    }
    fn unknown(&self) -> bool {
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

fn unit_rows(source: &str, entry: &str) -> BTreeMap<String, Row> {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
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
        .collect()
}

fn one(source: &str, name: &str) -> Row {
    let mut rows = unit_rows(source, name);
    let row = rows
        .remove(name)
        .unwrap_or_else(|| panic!("no row `{name}` in {rows:?}"));
    verdict_lock::record_running_case(
        &format!("{PRELUDE}\n{source}\n"),
        &format!("{:?}", row.status),
        row.kinds.clone(),
    );
    row
}

// ---------------------------------------------------------------------------
// Loader & schema controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn loader_withholds_acquired_declaration_and_records_clause() {
    let loaded = contracts();
    // Withheld from plain function map so unaware consumers never see Borrowed.
    assert!(loaded.contract("ra_acquire").is_none());
    assert!(loaded.contract("ra_acquire_alias").is_none());

    let void_decl = loaded
        .retaining_contract("ra_acquire")
        .expect("ra_acquire is in retaining table");
    assert_eq!(
        void_decl.references,
        vec![ReferenceClause {
            parameter: 0,
            operation: ReferenceOperation::Acquired,
            nullable: false,
        }]
    );

    let alias_decl = loaded
        .retaining_contract("ra_acquire_alias")
        .expect("ra_acquire_alias is in retaining table");
    assert_eq!(
        alias_decl.references,
        vec![ReferenceClause {
            parameter: 0,
            operation: ReferenceOperation::Acquired,
            nullable: false,
        }]
    );
}

#[test]
fn loader_rejects_invalid_resource_reference_acquired_clauses() {
    let cases = [
        // Extra qualifier (`nullable` is forbidden on acquire).
        r#"
module contract;
extern fn bad(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_acquired(p, nullable);
    ensures normal resource_return_none();
};
"#,
        // Non-borrowed parameter mode.
        r#"
module contract;
extern fn bad(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_reference_acquired(p);
    ensures normal resource_return_none();
};
"#,
        // Non-pointer parameter.
        r#"
module contract;
extern fn bad(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_reference_acquired(n);
    ensures normal resource_return_none();
};
"#,
        // Multi-indirection pointer parameter.
        r#"
module contract;
extern fn bad(pp: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pp);
    ensures normal resource_reference_acquired(pp);
    ensures normal resource_return_none();
};
"#,
        // Owned return mode is rejected.
        r#"
module contract;
extern fn bad(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_acquired(p);
    ensures normal resource_return_owned(nonnull);
};
"#,
    ];

    for (idx, src) in cases.iter().enumerate() {
        let res = load_resource_contract_sources(&BTreeMap::from([(
            format!("bad_{idx}.qcore"),
            (*src).to_owned(),
        )]));
        assert!(res.is_err(), "case {idx} should fail to load: {src}");
    }
}

// ---------------------------------------------------------------------------
// Valid acquire + drop (`Safe`)
// ---------------------------------------------------------------------------

#[test]
fn valid_acquire_and_matching_drops_is_safe() {
    if !clang_available() {
        return;
    }
    // Vector: initial 1, [Acquire, Drop, Drop] -> Safe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n  ra_use(p);\n  ra_drop(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(row.safe(), "{row:?}");

    // Alias-returning acquire: initial 1, [Acquire, Drop, Drop] -> Safe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  void *q = ra_acquire_alias(p);\n  ra_use(q);\n  ra_drop(q);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(row.safe(), "{row:?}");

    // Vector: initial 1, [Acquire, Acquire, Drop, Drop, Drop] -> Safe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n  ra_acquire(p);\n  ra_drop(p);\n  ra_drop(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(row.safe(), "{row:?}");

    // Handoff on return: initial 1, acquire -> 2, drop -> 1, return p -> Safe
    let row = one(
        "void *f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return 0;\n  ra_acquire(p);\n  ra_drop(p);\n  return p;\n}",
        "f",
    );
    assert!(row.safe(), "{row:?}");
}

// ---------------------------------------------------------------------------
// Missing drop (`Unsafe` leak)
// ---------------------------------------------------------------------------

#[test]
fn missing_drop_after_acquire_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    // Vector: initial 1, [Acquire, Drop] -> Leak(1), Unsafe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(row.unsafe_verdict() && row.mentions("Leak"), "{row:?}");

    // Vector: initial 1, [Acquire] -> Leak(2), Unsafe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n}",
        "f",
    );
    assert!(row.unsafe_verdict() && row.mentions("Leak"), "{row:?}");
}

// ---------------------------------------------------------------------------
// Acquire on released handle (`Unsafe`)
// ---------------------------------------------------------------------------

#[test]
fn acquire_on_released_handle_is_unsafe() {
    if !clang_available() {
        return;
    }
    // Vector: initial 1, [Drop, Acquire] -> AcquireAfterRelease, Unsafe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_drop(p);\n  ra_acquire(p);\n}",
        "f",
    );
    assert!(
        row.unsafe_verdict() && row.mentions("UseAfterRelease"),
        "{row:?}"
    );

    // Vector: initial 1, [Drop, Acquire, Drop] -> Unsafe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_drop(p);\n  ra_acquire(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(
        row.unsafe_verdict() && row.mentions("UseAfterRelease"),
        "{row:?}"
    );
}

// ---------------------------------------------------------------------------
// Acquire on unknown / unproved target (`Unknown` fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn acquire_on_unknown_or_unproved_target_is_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    // Unannotated formal parameter: NOT a proven live refcounted handle -> Unknown.
    let row = one("void f(void *p) {\n  ra_acquire(p);\n  ra_drop(p);\n}", "f");
    assert!(
        row.unknown() && row.mentions("reference-undecided"),
        "{row:?}"
    );

    // NULL pointer -> Unknown.
    let row = one("void f(void) {\n  void *p = 0;\n  ra_acquire(p);\n}", "f");
    assert!(
        row.unknown() && row.mentions("reference-undecided"),
        "{row:?}"
    );

    // Untested nullable lookup -> Unknown.
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  ra_acquire(p);\n}",
        "f",
    );
    assert!(
        row.unknown() && row.mentions("reference-undecided"),
        "{row:?}"
    );

    // Plain heap pointer (not a reference family) -> Unknown.
    let row = one(
        "void f(void) {\n  void *p = ra_alloc(16);\n  ra_acquire(p);\n  ra_free(p);\n}",
        "f",
    );
    assert!(
        row.unknown() && row.mentions("reference-undecided"),
        "{row:?}"
    );

    // Vector: initial 1, [Acquire, UnknownOp, Drop, Drop] -> Unknown (sticky).
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n  ra_unknown_op(p);\n  ra_drop(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(row.unknown(), "{row:?}");
}

// ---------------------------------------------------------------------------
// Double-drop (`Unsafe`)
// ---------------------------------------------------------------------------

#[test]
fn double_drop_after_acquire_is_unsafe() {
    if !clang_available() {
        return;
    }
    // Vector: initial 1, [Acquire, Drop, Drop, Drop] -> DoubleDrop, Unsafe
    let row = one(
        "void f(int k) {\n  void *p = ra_lookup(k);\n  if (!p) return;\n  ra_acquire(p);\n  ra_drop(p);\n  ra_drop(p);\n  ra_drop(p);\n}",
        "f",
    );
    assert!(
        row.unsafe_verdict() && row.mentions("DoubleRelease"),
        "{row:?}"
    );
}

// ---------------------------------------------------------------------------
// Control cases: `resource_reference_kept` vs `resource_reference_acquired`
// and rule 13c in-unit body validation
// ---------------------------------------------------------------------------

#[test]
fn control_kept_still_mints_from_formal_and_body_validation_applies_to_acquire() {
    if !clang_available() {
        return;
    }
    // Control: `resource_reference_kept` on an unannotated formal still mints and balances.
    let row = one(
        "void f(void *p) {\n  void *q = ra_keep(p);\n  ra_drop(q);\n}",
        "f",
    );
    assert!(row.safe(), "{row:?}");

    // Rule 13c: a valid forwarding body for `ra_acquire_fwd` stands, so callers remain Safe.
    let valid_body = "\
void ra_acquire_fwd(void *p) { ra_acquire(p); }\n\
void caller(int k) { void *p = ra_lookup(k); if (!p) return; ra_acquire_fwd(p); ra_drop(p); ra_drop(p); }\n";
    let row = one(valid_body, "caller");
    assert!(row.safe(), "{row:?}");

    // Rule 13c: an invalid body that does not touch the object is withdrawn (`Unknown`).
    let bad_body = "\
void ra_acquire(void *p) { (void)p; }\n\
void caller(int k) { void *p = ra_lookup(k); if (!p) return; ra_acquire(p); ra_drop(p); ra_drop(p); }\n";
    let row = one(bad_body, "caller");
    assert!(
        row.unknown() && row.mentions("reference-withdrawn"),
        "{row:?}"
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/refcount_acquire.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("refcount_acquire.qcore", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "refcount_acquire",
        "unit",
        "refcount_acquire",
        &contracts_sha,
        &[
            (
                "valid_acquire_and_matching_drops_is_safe",
                valid_acquire_and_matching_drops_is_safe as fn(),
            ),
            (
                "missing_drop_after_acquire_is_unsafe_leak",
                missing_drop_after_acquire_is_unsafe_leak as fn(),
            ),
            (
                "acquire_on_released_handle_is_unsafe",
                acquire_on_released_handle_is_unsafe as fn(),
            ),
            (
                "acquire_on_unknown_or_unproved_target_is_fail_closed_unknown",
                acquire_on_unknown_or_unproved_target_is_fail_closed_unknown as fn(),
            ),
            (
                "double_drop_after_acquire_is_unsafe",
                double_drop_after_acquire_is_unsafe as fn(),
            ),
            (
                "control_kept_still_mints_from_formal_and_body_validation_applies_to_acquire",
                control_kept_still_mints_from_formal_and_body_validation_applies_to_acquire
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/refcount_acquire.verdicts.lock"));
}
